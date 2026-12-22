//! Hosting on this PC (D-022, D-138–D-143). "Host…" puts a release snapshot of the bot in
//! its folder of the app's data and installs a `systemd --user` service, which runs the
//! launcher below at every login. The bot's `data.json` stays in that folder, shared with
//! Run, which pauses the service while it tests.

use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use gpui_kit::{App, AppContext as _, AsyncWindowContext, Context, Entity, Window};
use rustbot_runner::LogLine;
use rustbot_runner::service::{self, Service, State};

use crate::i18n::{t, t_with};
use crate::install::ask;
use crate::publish::CloudCopy;
use crate::run::{self, Run};
use crate::state::{AppState, Line, Source};

/// The hosted program's folder, inside the bot's folder.
const HOSTED: &str = "hosted";

/// How often the journal's new lines are moved into the Logs panel, and how many of
/// those ticks pass between looks at the service.
const TICK: Duration = Duration::from_millis(200);
const TICKS_PER_CHECK: u32 = 25;

/// The hosted bot, as last seen.
#[derive(Default)]
pub(crate) struct Hosted {
    /// `None` until the service is first checked.
    pub(crate) state: Option<State>,
    /// Run stopped it and starts it again when it ends (D-141).
    pub(crate) paused: bool,
    /// The graphs have changed since the snapshot (D-140).
    pub(crate) out_of_date: bool,
    journal: Option<service::Journal>,
}

impl Hosted {
    pub(crate) fn is_hosted(&self) -> bool {
        self.state.is_some_and(|state| state != State::Missing)
    }

    /// The status bar's text, e.g. "Hosted: running · out of date".
    pub(crate) fn label(&self) -> Option<String> {
        let key = match self.state? {
            State::Missing => return None,
            _ if self.paused => "host-state-paused",
            State::Running => "host-state-running",
            State::Starting => "host-state-starting",
            State::Stopped => "host-state-stopped",
            State::Failed => "host-state-failed",
        };
        let label = t(key);
        Some(if self.out_of_date {
            format!("{label} · {}", t("host-out-of-date"))
        } else {
            label
        })
    }
}

/// Whether hosting works on this system: `systemd --user` on Linux, Task Scheduler on
/// Windows (D-022).
pub(crate) const AVAILABLE: bool = cfg!(any(target_os = "linux", windows));

/// The hosted log file's size at which the launcher starts a new one, keeping one old.
#[cfg(not(unix))]
const LOG_LIMIT: u64 = 1024 * 1024;

/// What one try of the launcher leads to.
#[derive(Debug, PartialEq)]
enum Next {
    /// Stop with this exit code.
    Exit(ExitCode),
    /// Try again in 10 s: the keyring was not open yet, or the bot crashed. On Linux,
    /// systemd does that; on Windows, the launcher itself.
    Retry,
}

/// `rustbot-creator --host <project id> <package>`, which the service runs (D-138): starts
/// the hosted program with the token from the keyring.
pub(crate) fn launch(id: &str, package: &str) -> ExitCode {
    let refuse = |message: &str| {
        eprintln!("{message}");
        ExitCode::from(service::CANNOT_START)
    };
    let Ok(project) = uuid::Uuid::parse_str(id) else {
        return refuse(&format!("{id:?} is not a project ID"));
    };
    if Service::new(id).is_none() || !service::is_package(package) {
        return refuse(&format!("{id} {package:?} is not a hosted bot"));
    }
    let Ok(toolchain) = rustbot_toolchain::Toolchain::locate() else {
        return refuse("The home folder is unknown.");
    };
    let dir = toolchain.bot_dir_by_id(id);
    let program = dir
        .join(HOSTED)
        .join(rustbot_toolchain::program_name(package));
    #[cfg(unix)]
    {
        match start_bot(project, &dir, &program, &mut |line| eprintln!("{line}")) {
            Next::Exit(code) => code,
            Next::Retry => ExitCode::FAILURE,
        }
    }
    #[cfg(not(unix))]
    {
        let log_file = dir.join(HOSTED).join(service::LOG_FILE);
        // Ending the task ends only this launcher, and the bot must not outlive it (D-206).
        #[cfg(windows)]
        if let Err(e) = rustbot_runner::job::end_children_with_this_process() {
            append_log(
                &log_file,
                &format!("The bot may keep running after its task ends: {e}"),
            );
        }
        loop {
            let mut note = |line: &str| append_log(&log_file, line);
            match start_bot(project, &dir, &program, &mut note) {
                Next::Exit(code) => return code,
                Next::Retry => {
                    note("Starting the bot again in 10 s.");
                    std::thread::sleep(Duration::from_secs(10));
                }
            }
        }
    }
}

/// Reads the token and runs the bot once. On Linux the bot takes this process's place
/// (`exec`), so systemd watches and signals the bot itself. On Windows it runs as a child
/// without a console, its output going to the log file.
fn start_bot(
    project: uuid::Uuid,
    dir: &std::path::Path,
    program: &std::path::Path,
    note: &mut dyn FnMut(&str),
) -> Next {
    let token = match rustbot_secrets::bot_token(project) {
        Ok(Some(token)) if !token.trim().is_empty() => token,
        Ok(_) => {
            note(
                "The bot has no token. Paste it in the bot settings of RustBot Creator, then \
                 start the hosted bot again.",
            );
            return Next::Exit(ExitCode::from(service::CANNOT_START));
        }
        Err(e) => {
            note(&format!("The keyring cannot be read: {e}"));
            return without_keyring(&e, cfg!(windows));
        }
    };
    // Its commands are global (D-055), and its data.json is the one Run uses (D-143).
    let mut command = std::process::Command::new(program);
    command
        .current_dir(dir)
        .env("DISCORD_TOKEN", token.trim())
        .env("NO_COLOR", "1")
        .env_remove("DISCORD_TEST_GUILD_ID");
    #[cfg(unix)]
    let error = {
        use std::os::unix::process::CommandExt as _;
        command.exec()
    };
    #[cfg(not(unix))]
    let error = {
        let log_file = dir.join(HOSTED).join(service::LOG_FILE);
        match run_logged(&mut command, &log_file) {
            Ok(status) if status.success() => return Next::Exit(ExitCode::SUCCESS),
            Ok(status) if status.code() == Some(i32::from(service::CANNOT_START)) => {
                return Next::Exit(ExitCode::from(service::CANNOT_START));
            }
            Ok(status) => {
                note(&format!("The bot stopped: {status}."));
                return Next::Retry;
            }
            Err(error) => error,
        }
    };
    note(&format!("{}: {error}", program.display()));
    Next::Exit(ExitCode::from(service::CANNOT_START))
}

/// What a keyring that cannot be read leads to. Right after login it may not be open yet,
/// so the launcher tries again. But when the user refused to unlock it, every try would ask
/// them again, except on `windows`, whose keyring never asks.
fn without_keyring(error: &rustbot_secrets::Error, windows: bool) -> Next {
    if matches!(error, rustbot_secrets::Error::Locked(_)) && !windows {
        Next::Exit(ExitCode::from(service::CANNOT_START))
    } else {
        Next::Retry
    }
}

/// Runs the bot, and writes what it prints to the hosted log file, which can so be started
/// anew while the bot runs.
#[cfg(not(unix))]
fn run_logged(
    command: &mut std::process::Command,
    log_file: &std::path::Path,
) -> std::io::Result<std::process::ExitStatus> {
    use std::io::{BufRead as _, BufReader, Read};
    use std::process::Stdio;
    let mut bot = rustbot_runner::hide_console(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let outputs: [Option<Box<dyn Read + Send>>; 2] = [
        bot.stdout.take().map(|out| Box::new(out) as _),
        bot.stderr.take().map(|err| Box::new(err) as _),
    ];
    let log = std::sync::Mutex::new(HostedLog::new(log_file));
    std::thread::scope(|scope| {
        for output in outputs.into_iter().flatten() {
            scope.spawn(|| {
                let mut output = BufReader::new(output);
                let mut line = Vec::new();
                while output.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    if let Ok(mut log) = log.lock() {
                        log.write(&line);
                    }
                    line.clear();
                }
            });
        }
    });
    bot.wait()
}

/// The hosted log file. It is started anew when it grows too big, keeping one old one.
#[cfg(not(unix))]
struct HostedLog<'a> {
    path: &'a std::path::Path,
    /// The open file and its size.
    file: Option<(fs::File, u64)>,
}

#[cfg(not(unix))]
impl<'a> HostedLog<'a> {
    fn new(path: &'a std::path::Path) -> Self {
        Self { path, file: None }
    }

    /// Adds `lines`. What cannot be written is lost, and the bot runs on.
    fn write(&mut self, lines: &[u8]) {
        use std::io::Write as _;
        if self.file.as_ref().is_none_or(|(_, size)| *size > LOG_LIMIT) {
            self.file = None;
            if fs::metadata(self.path).is_ok_and(|m| m.len() > LOG_LIMIT) {
                let _ = fs::rename(self.path, self.path.with_extension("log.old"));
            }
            let file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.path);
            self.file = file.ok().map(|file| {
                let size = file.metadata().map_or(0, |m| m.len());
                (file, size)
            });
        }
        if let Some((file, size)) = &mut self.file
            && file.write_all(lines).is_ok()
        {
            *size += lines.len() as u64;
        }
    }
}

/// Adds a line to the hosted log file.
#[cfg(not(unix))]
fn append_log(path: &std::path::Path, line: &str) {
    HostedLog::new(path).write(format!("{line}\n").as_bytes());
}

/// Stops the service and waits until its bot has ended, so that what comes next never runs
/// beside it, and may replace its files in `hosted`.
fn stop(service: &Service, hosted: &std::path::Path) -> Result<(), rustbot_runner::Error> {
    service.stop()?;
    // systemd stops a service before it answers. Task Scheduler answers about a second
    // before the launcher and the bot are gone, and Windows lets nobody write to a program
    // that runs.
    #[cfg(windows)]
    {
        let in_use = || {
            fs::read_dir(hosted).is_ok_and(|files| {
                files.flatten().any(|file| {
                    let file = fs::OpenOptions::new().write(true).open(file.path());
                    file.is_err()
                })
            })
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while in_use() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    #[cfg(not(windows))]
    let _ = hosted;
    Ok(())
}

fn service_of(state: &AppState) -> Option<Service> {
    Service::new(&state.project.manifest.id.to_string())
}

/// The snapshot's folder, or `None` without a home folder.
fn hosted_dir(state: &AppState) -> Option<PathBuf> {
    let toolchain = state.toolchain.as_ref()?;
    Some(toolchain.bot_dir(&state.project).join(HOSTED))
}

/// A fingerprint of the generated code and the user's own code in `src/`, to tell an
/// out-of-date snapshot (D-140, D-175).
// The std hasher may change with Rust; a new app then calls the snapshot out of date
// once, which its new code generator may well make true.
pub(crate) fn fingerprint(
    project: &rustbot_core::Project,
    output: &rustbot_codegen::Output,
) -> String {
    let mut hasher = DefaultHasher::new();
    output.files.hash(&mut hasher);
    crate::export::user_code(&project.root.join("src")).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Watches the hosted bot while the project is open: its state every 5 s, and its
/// journal in the Logs panel (D-143).
pub(crate) fn watch(cx: &mut Context<'_, AppState>) {
    if !AVAILABLE {
        return;
    }
    let (logs, lines) = mpsc::channel::<LogLine>();
    cx.spawn(async move |this, cx| {
        let mut ticks = 0;
        loop {
            if ticks % TICKS_PER_CHECK == 0 {
                let Ok(Some((service, dir))) = this.read_with(cx, |state, _| {
                    Some((service_of(state)?, hosted_dir(state)?))
                }) else {
                    return;
                };
                let seen = cx
                    .background_spawn(async move {
                        let version = fs::read_to_string(dir.join("version")).ok();
                        (service.state(), version)
                    })
                    .await;
                if this
                    .update(cx, |state, cx| saw(state, seen, &logs, cx))
                    .is_err()
                {
                    return;
                }
            }
            ticks += 1;
            cx.background_executor().timer(TICK).await;
            let batch: Vec<LogLine> = lines.try_iter().collect();
            if !batch.is_empty() {
                let pushed = this.update(cx, |state, cx| {
                    for line in batch {
                        let mut line = Line::output(Source::Bot, line.text, false);
                        line.text = format!("[{}] {}", t("log-hosted"), line.text);
                        state.push(line);
                    }
                    cx.notify();
                });
                if pushed.is_err() {
                    return;
                }
            }
        }
    })
    .detach();
}

fn saw(
    state: &mut AppState,
    (seen, version): (State, Option<String>),
    logs: &Sender<LogLine>,
    cx: &mut Context<'_, AppState>,
) {
    if seen == State::Missing {
        state.hosted.journal = None;
        state.hosted.out_of_date = false;
    } else {
        if state.hosted.journal.is_none() {
            let log_file = hosted_dir(state).map(|dir| dir.join(service::LOG_FILE));
            state.hosted.journal = service_of(state)
                .zip(log_file)
                .and_then(|(s, file)| s.journal(&file, 30, logs).ok());
        }
        // Graphs with problems generate nothing; the last answer stands then.
        // `generated`: made again only when the graphs changed, not every 5 s (D-038).
        if let Some(output) = state.generated() {
            state.hosted.out_of_date =
                version.is_none_or(|v| v.trim() != fingerprint(&state.project, &output));
        }
    }
    state.hosted.state = Some(seen);
    cx.notify();
}

/// "Host…" and "Update" (D-140): a release snapshot, then the service. The first time asks
/// first.
pub(crate) fn host(state: Entity<AppState>, window: &mut Window, cx: &mut App) {
    if !matches!(state.read(cx).run, Run::Stopped) {
        return;
    }
    let first = !state.read(cx).hosted.is_hosted();
    // A bot runs in one place at a time (D-173).
    let copy = first.then(|| CloudCopy::of(state.read(cx))).flatten();
    window
        .spawn(cx, async move |cx| {
            if copy.is_some() && !CloudCopy::ask(cx).await {
                return;
            }
            let detail = t("host-confirm-detail");
            if first && !ask(cx, &t("host-confirm-title"), &detail, &t("host-confirm")).await {
                return;
            }
            if !run::begin(&state, cx, &t("host-busy")) {
                return;
            }
            let result = snapshot(&state, copy, cx).await;
            if result.is_ok() {
                state.update(cx, |state, _| {
                    state.hosted.state = Some(State::Starting);
                    state.hosted.out_of_date = false;
                });
            }
            run::finish(&state, cx, result.map(|()| t("host-done")));
        })
        .detach();
}

/// Builds the bot and hosts it. Its `copy` in Cloud stops only once the build is there, and
/// is deleted only once the bot is hosted.
async fn snapshot(
    state: &Entity<AppState>,
    copy: Option<CloudCopy>,
    cx: &mut AsyncWindowContext,
) -> Result<(), String> {
    let (project, version, program) = crate::export::release(state, cx).await?;
    let failed = |e: String| t_with("error-host", &[("error", &e)]);
    let (service, dir) = state
        .read_with(cx, |state, _| {
            Some((service_of(state)?, hosted_dir(state)?))
        })
        .ok_or_else(|| t("error-no-home"))?;
    let launcher = launcher(std::env::current_exe().map_err(|e| failed(e.to_string()))?);
    let (package, name) = (project.manifest.bot.package, project.manifest.bot.name);
    if let Some(copy) = &copy {
        copy.switch(false, cx).await?;
    }
    let placed = cx
        .background_spawn(async move {
            let ran = matches!(service.state(), State::Running | State::Starting);
            replace(
                &dir,
                &program,
                &package,
                &version,
                // It has not started yet the first time, and the error then means nothing.
                || drop(stop(&service, &dir)),
                || {
                    let installed = service.install(&launcher, &package, &name);
                    installed.map_err(|e| e.to_string())
                },
                || {
                    if ran {
                        let _ = service.start();
                    }
                },
            )
        })
        .await;
    match copy {
        Some(copy) if placed.is_ok() => copy.delete(state, cx).await,
        Some(copy) => {
            if let Err(e) = copy.switch(true, cx).await {
                state.update(cx, |state, _| state.log_error(e));
            }
        }
        None => {}
    }
    placed.map_err(failed)
}

/// Puts the built `program` in the place of the hosted one in `dir`, and hosts it. Windows
/// cannot replace a running program, so the old one stops first, but only once the new one
/// is beside it. When a later step fails, what is in place starts again.
fn replace(
    dir: &std::path::Path,
    program: &std::path::Path,
    package: &str,
    version: &str,
    stop: impl FnOnce(),
    install: impl FnOnce() -> Result<(), String>,
    start_again: impl FnOnce(),
) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let tmp = dir.join(format!(".{package}.tmp"));
    fs::create_dir_all(dir)
        .and_then(|()| fs::copy(program, &tmp))
        .map_err(io)?;
    stop();
    let placed = fs::rename(&tmp, dir.join(rustbot_toolchain::program_name(package)))
        .and_then(|()| fs::write(dir.join("version"), version))
        .map_err(io)
        .and_then(|()| install());
    if placed.is_err() {
        let _ = fs::remove_file(&tmp);
        start_again();
    }
    placed
}

/// Stop or Start in the bot settings.
pub(crate) fn switch(state: &Entity<AppState>, on: bool, cx: &mut App) {
    // One token answers once: not while Run tests the bot (D-141), even if the hosted
    // copy was already stopped when Run began.
    if on && !matches!(state.read(cx).run, Run::Stopped) {
        state.update(cx, |state, cx| {
            state.log_error(t("host-wait-run"));
            cx.notify();
        });
        return;
    }
    let Some((service, dir)) = service_of(state.read(cx)).zip(hosted_dir(state.read(cx))) else {
        return;
    };
    let state = state.clone();
    cx.spawn(async move |cx| {
        let (result, seen) = cx
            .background_spawn(async move {
                let result = if on {
                    service.start()
                } else {
                    stop(&service, &dir)
                };
                (result, service.state())
            })
            .await;
        state.update(cx, |state, cx| {
            if let Err(e) = result {
                state.log_error(t_with("error-host", &[("error", &e.to_string())]));
            }
            state.hosted.state = Some(seen);
            cx.notify();
        });
    })
    .detach();
}

/// "Remove…": the service and the snapshot go, and the memory stays.
pub(crate) fn remove(state: Entity<AppState>, window: &mut Window, cx: &mut App) {
    if service_of(state.read(cx)).is_none() {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            let (title, detail) = (t("host-remove-title"), t("host-remove-detail"));
            if !ask(cx, &title, &detail, &t("host-remove")).await {
                return;
            }
            let result = unhost(&state, cx).await;
            state.update(cx, |state, cx| {
                match result {
                    Ok(()) => state.log(t("host-removed")),
                    Err(e) => state.log_error(e),
                }
                cx.notify();
            });
        })
        .detach();
}

/// Removes hosting on this PC without asking: the service and the snapshot go, and the
/// memory stays. Also before publishing to Cloud (D-173).
pub(crate) async fn unhost(
    state: &Entity<AppState>,
    cx: &mut AsyncWindowContext,
) -> Result<(), String> {
    let Some((service, dir)) = state.read_with(cx, |state, _| {
        Some((service_of(state)?, hosted_dir(state)?))
    }) else {
        return Ok(());
    };
    let result = cx
        .background_spawn(async move {
            // `remove` stops it too, but does not wait, and the files could be in use still.
            let _ = stop(&service, &dir);
            service.remove().map_err(|e| e.to_string())?;
            match fs::remove_dir_all(&dir) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            }
        })
        .await;
    state.update(cx, |state, cx| {
        state.hosted = Hosted {
            state: Some(State::Missing),
            ..Hosted::default()
        };
        cx.notify();
    });
    result.map_err(|e| t_with("error-host", &[("error", &e)]))
}

/// Stops the hosted bot while Run tests this one (D-141).
pub(crate) async fn pause(state: &Entity<AppState>, cx: &mut AsyncWindowContext) {
    let Some((service, dir)) = state.read_with(cx, |state, _| {
        Some((service_of(state)?, hosted_dir(state)?))
    }) else {
        return;
    };
    // Asked now, not from the last look: the service may have just started at login.
    let stopped = cx
        .background_spawn(async move {
            match service.state() {
                State::Running | State::Starting => stop(&service, &dir).map(|()| true),
                _ => Ok(false),
            }
        })
        .await;
    state.update(cx, |state, cx| {
        match stopped {
            Ok(true) => {
                state.hosted.paused = true;
                state.hosted.state = Some(State::Stopped);
                state.log(t("host-paused-log"));
            }
            Ok(false) => {}
            Err(e) => state.log_error(t_with("error-host", &[("error", &e.to_string())])),
        }
        cx.notify();
    });
}

/// Starts the hosted bot again after Run, if Run paused it.
pub(crate) async fn resume(state: &Entity<AppState>, cx: &mut AsyncWindowContext) {
    let Some(service) = state.read_with(cx, |state, _| {
        state.hosted.paused.then(|| service_of(state)).flatten()
    }) else {
        return;
    };
    let started = cx.background_spawn(async move { service.start() }).await;
    state.update(cx, |state, cx| {
        state.hosted.paused = false;
        match started {
            Ok(()) => {
                state.hosted.state = Some(State::Starting);
                state.log(t("host-resumed-log"));
            }
            Err(e) => state.log_error(t_with("error-host", &[("error", &e.to_string())])),
        }
        cx.notify();
    });
}

/// The program the service runs. After a package upgrade replaced it while the app was
/// open, Linux names the running one `<path> (deleted)`, and the new one is at `<path>`.
fn launcher(exe: PathBuf) -> PathBuf {
    if exe.exists() {
        return exe;
    }
    exe.to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"))
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .unwrap_or(exe)
}

/// When the app quits during Run: the test bot stops first, then the hosted one starts
/// again, so the bot is not left offline until the next login.
pub(crate) fn resume_on_quit(state: &mut AppState) {
    if !state.hosted.paused {
        return;
    }
    // shortcut: a Stop still in progress owns the bot, which may not have exited, so the
    // hosted copy is left to start at the next login rather than run beside it.
    if matches!(state.run, Run::Busy(_)) {
        return;
    }
    // Dropping the running bot stops it.
    state.run = Run::Stopped;
    if let Some(service) = service_of(state) {
        let _ = service.start();
    }
    state.hosted.paused = false;
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use gpui_kit::{AppContext as _, TestAppContext};
    use rustbot_runner::service::State;

    use super::{Hosted, Next};
    use crate::i18n::t;
    use crate::state::AppState;

    /// The hosted bot stops only once the new program is beside the old one, and it runs
    /// again when a later step fails.
    #[test]
    fn a_failed_update_leaves_the_hosted_bot_running() {
        let dir = tempfile::tempdir().unwrap();
        let hosted = dir.path().join("hosted");
        let program = dir.path().join("built");
        let replace = |install: Result<(), String>| {
            let steps = std::cell::RefCell::new(Vec::new());
            let step = |name| steps.borrow_mut().push(name);
            let result = super::replace(
                &hosted,
                &program,
                "my-bot",
                "v1",
                || step("stop"),
                || {
                    step("install");
                    install
                },
                || step("start again"),
            );
            (result.is_ok(), steps.into_inner())
        };
        // Nothing was built.
        assert_eq!(replace(Ok(())), (false, vec![]));
        std::fs::write(&program, "new").unwrap();
        assert_eq!(replace(Ok(())), (true, vec!["stop", "install"]));
        let placed = hosted.join(rustbot_toolchain::program_name("my-bot"));
        assert_eq!(std::fs::read(&placed).unwrap(), b"new");
        assert_eq!(std::fs::read(hosted.join("version")).unwrap(), b"v1");
        assert_eq!(
            replace(Err("refused".to_owned())),
            (false, vec!["stop", "install", "start again"])
        );
        // The program cannot be replaced.
        std::fs::remove_file(&placed).unwrap();
        std::fs::create_dir_all(placed.join("in the way")).unwrap();
        assert_eq!(replace(Ok(())), (false, vec!["stop", "start again"]));
        assert_eq!(std::fs::read_dir(&hosted).unwrap().count(), 2);
    }

    /// Hosting a published bot asks twice, then checks and builds it. Cloud is asked for
    /// nothing until that worked.
    #[gpui_kit::test]
    fn a_bot_with_problems_stays_in_cloud(cx: &mut TestAppContext) {
        let _texts = crate::i18n::TEXT_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let cloud = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        cloud.set_nonblocking(true).unwrap();
        let address = format!("http://{}", cloud.local_addr().unwrap());
        let state = cx.new(|cx| {
            let mut state = AppState::new(project, cx);
            state.edit(false, cx, |file, _| {
                for node in file.graph.nodes.values_mut() {
                    node.props.clear();
                }
            });
            state.published = crate::publish::Published::signed_in_for_test(&address, "Alice");
            state.published.bot = Some(crate::publish::bot_for_test("running"));
            state.hosted.state = Some(State::Missing);
            state
        });
        let cx = cx.add_empty_window();
        cx.update(|window, cx| super::host(state.clone(), window, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer(&t("cloud-leave"));
        cx.run_until_parked();
        cx.simulate_prompt_answer(&t("host-confirm"));
        cx.run_until_parked();
        state.read_with(cx, |state, _| {
            assert!(matches!(state.run, crate::run::Run::Stopped));
            let last = &state.logs.last().unwrap().text;
            assert!(last.contains(&t("run-has-problems")), "{last}");
            assert!(state.published.bot.is_some());
        });
        let asked = cloud.accept().map(|(_, from)| from);
        assert_eq!(asked.unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }

    /// The launcher tries again while the keyring is not there yet, but does not ask a user
    /// who refused to unlock it over and over.
    #[test]
    fn a_refused_keyring_is_not_asked_again() {
        use rustbot_secrets::Error;
        let refused = Error::Locked("prompt dismissed".to_owned());
        let cannot = Next::Exit(ExitCode::from(rustbot_runner::service::CANNOT_START));
        assert_eq!(super::without_keyring(&refused, false), cannot);
        assert_eq!(super::without_keyring(&refused, true), Next::Retry);
        let missing = Error::Missing("no answer".to_owned());
        assert_eq!(super::without_keyring(&missing, false), Next::Retry);
    }

    /// The log file is started anew while the bot prints, not only when it starts.
    #[cfg(windows)]
    #[test]
    fn the_hosted_log_stays_small() {
        let dir = tempfile::tempdir().unwrap();
        let printed = dir.path().join("printed.txt");
        let mut text = "a line the bot printed, about a hundred bytes long\r\n".repeat(60_000);
        text.push_str("the last line");
        std::fs::write(&printed, text).unwrap();
        let log = dir.path().join("bot.log");
        let mut bot = std::process::Command::new("cmd");
        bot.args(["/C", "type"]).arg(&printed);
        assert!(super::run_logged(&mut bot, &log).unwrap().success());
        let size = std::fs::metadata(&log).unwrap().len();
        assert!(size < super::LOG_LIMIT + 1000, "{size}");
        assert!(log.with_extension("log.old").exists());
        let end = std::fs::read_to_string(&log).unwrap();
        assert!(end.ends_with("the last line"), "{end}");
    }

    #[test]
    fn an_upgraded_program_is_found_at_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("rustbot-creator");
        std::fs::write(&program, "").unwrap();
        let deleted = dir.path().join("rustbot-creator (deleted)");
        assert_eq!(super::launcher(deleted), program);
        assert_eq!(super::launcher(program.clone()), program);
    }

    #[test]
    fn the_label_tells_the_state_and_an_old_snapshot() {
        assert_eq!(Hosted::default().label(), None);
        let missing = Hosted {
            state: Some(State::Missing),
            ..Hosted::default()
        };
        assert_eq!(missing.label(), None);
        let paused = Hosted {
            state: Some(State::Stopped),
            paused: true,
            out_of_date: true,
            ..Hosted::default()
        };
        let label = paused.label().unwrap();
        assert!(label.starts_with(&crate::i18n::t("host-state-paused")));
        assert!(label.contains(&crate::i18n::t("host-state-paused")));
        assert!(label.contains(&crate::i18n::t("host-out-of-date")));
    }

    /// The launcher refuses what is not a hosted bot, without a retry, and never runs a
    /// path out of a package name.
    #[test]
    fn the_launcher_refuses_what_is_not_a_hosted_bot() {
        let cannot = std::process::ExitCode::from(rustbot_runner::service::CANNOT_START);
        assert_eq!(super::launch("not-a-uuid", "bot"), cannot);
        let id = "0b8f1c2e-5d6a-4b7c-8e9f-0a1b2c3d4e5f";
        assert_eq!(super::launch(id, "../../bin/sh"), cannot);
    }
}
