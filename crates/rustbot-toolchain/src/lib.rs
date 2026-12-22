//! The private Rust toolchain RustBot Creator installs and builds bots with (D-017, D-039,
//! D-061–D-063).
//!
//! rustup and Rust [`RUST_VERSION`] live in the app's data folder and never touch the
//! user's `~/.cargo` or `~/.rustup`. Every bot builds into one shared target folder, and
//! the binary is then copied into a folder of its own.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rustbot_core::{Project, RUST_VERSION};
use sha2::{Digest, Sha256};

/// Why installing or building failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file or folder could not be used.
    #[error("{}: {source}", .path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The cause.
        #[source]
        source: io::Error,
    },
    /// The home folder is unknown, so there is nowhere to install.
    #[error("the home folder is unknown")]
    NoHome,
    /// This computer's platform has no rustup build.
    #[error("no Rust toolchain for {0}")]
    UnsupportedPlatform(String),
    /// A download failed.
    #[error("downloading {url}: {message}")]
    Download {
        /// What was downloaded.
        url: String,
        /// Why it failed.
        message: String,
    },
    /// A download does not match its published checksum.
    #[error("{url} does not match its checksum")]
    Checksum {
        /// What was downloaded.
        url: String,
    },
    /// A program exited with an error.
    #[error("{program} failed ({status})")]
    Failed {
        /// What ran.
        program: String,
        /// How it exited.
        status: std::process::ExitStatus,
    },
    /// The toolchain is not installed yet.
    #[error("the Rust toolchain is not installed")]
    NotInstalled,
    /// A build or code help is using the build cache.
    #[error("the build cache is in use")]
    CacheInUse,
    /// The project could not be written or read.
    #[error(transparent)]
    Project(#[from] rustbot_core::Error),
}

/// The files cargo locks in a profile's folder while it builds.
const CARGO_LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

/// Whether another process holds the lock file `path`. One that does not exist, or a disk
/// without locks, is free.
fn locked(path: &Path) -> bool {
    let Ok(file) = fs::File::options().read(true).write(true).open(path) else {
        return false;
    };
    matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock))
}

/// Whether the program at `path` runs. The system opens a running one for no writing.
fn runs(path: &Path) -> bool {
    /// Windows' `ERROR_SHARING_VIOLATION`.
    const IN_USE: i32 = 32;
    match fs::File::options().write(true).open(path) {
        Ok(_) => false,
        Err(e) => {
            e.kind() == io::ErrorKind::ExecutableFileBusy
                || (cfg!(windows) && e.raw_os_error() == Some(IN_USE))
        }
    }
}

fn io_error(path: &Path, source: io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

/// The folder in `RUSTBOT_FOLDERS`, which holds everything the app keeps in place of the
/// user's own folders, to try the app without touching them. Only for debug builds.
#[must_use]
pub fn debug_folders() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os("RUSTBOT_FOLDERS").map(PathBuf::from)
    } else {
        None
    }
}

/// The app's folders (D-061): data in `~/.local/share/rustbot-creator`, caches in
/// `~/.cache/rustbot-creator`. On Windows both are in `%LOCALAPPDATA%\rustbot-creator`,
/// never in the roaming profile, with the caches in its `cache` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toolchain {
    data: PathBuf,
    cache: PathBuf,
}

impl Toolchain {
    /// The toolchain in the user's XDG folders. In a debug build, `RUSTBOT_FOLDERS` names
    /// a folder to use instead ([`debug_folders`]).
    ///
    /// # Errors
    /// [`Error::NoHome`] when the home folder is unknown.
    pub fn locate() -> Result<Self, Error> {
        if let Some(folders) = debug_folders() {
            return Ok(Self::in_folders(
                folders.join("data"),
                folders.join("cache"),
            ));
        }
        let dirs = directories::BaseDirs::new().ok_or(Error::NoHome)?;
        let data = dirs.data_local_dir().join("rustbot-creator");
        let mut cache = dirs.cache_dir().join("rustbot-creator");
        // Windows has one local folder for both.
        if cache == data {
            cache = data.join("cache");
        }
        Ok(Self::in_folders(data, cache))
    }

    /// A toolchain in the given data and cache folders, e.g. for tests.
    #[must_use]
    pub fn in_folders(data: PathBuf, cache: PathBuf) -> Self {
        Self { data, cache }
    }

    fn rustup_home(&self) -> PathBuf {
        self.data.join("rustup")
    }

    fn cargo_home(&self) -> PathBuf {
        self.data.join("cargo")
    }

    fn bin(&self, program: &str) -> PathBuf {
        self.cargo_home()
            .join("bin")
            .join(format!("{program}{}", std::env::consts::EXE_SUFFIX))
    }

    /// The app's data folder.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    /// The shared target folder of every bot (D-063).
    #[must_use]
    pub fn target_dir(&self) -> PathBuf {
        self.cache.join("target")
    }

    /// The project's folder in the app's data: the built bot and the user's own settings
    /// for it, such as the test server (D-065).
    #[must_use]
    pub fn bot_dir(&self, project: &Project) -> PathBuf {
        self.bot_dir_by_id(&project.manifest.id.to_string())
    }

    /// [`Toolchain::bot_dir`] by the project's id alone, for the hosted bot's launcher
    /// (D-138). The caller checks that `id` is a UUID.
    #[must_use]
    pub fn bot_dir_by_id(&self, id: &str) -> PathBuf {
        self.data.join("bots").join(id)
    }

    /// Whether Rust [`RUST_VERSION`] is installed, all of it: rustup writes the manifest
    /// last, so an installation that was cut off does not count.
    #[must_use]
    pub fn is_installed(&self) -> bool {
        self.bin("cargo").exists()
            && self
                .toolchain_dir()
                .join("lib/rustlib/multirust-channel-manifest.toml")
                .exists()
    }

    /// The folder of Rust [`RUST_VERSION`].
    fn toolchain_dir(&self) -> PathBuf {
        self.rustup_home()
            .join("toolchains")
            .join(format!("{RUST_VERSION}-{}", host()))
    }

    /// The folder of rust-analyzer's own `cargo check`, apart from the bots' target folder,
    /// so the two never wait for each other's lock (D-178).
    #[must_use]
    pub fn analyzer_target_dir(&self) -> PathBuf {
        self.cache.join("analyzer-target")
    }

    /// The folders that only save time, which [`Toolchain::clear_cache`] empties: what
    /// building every bot and rust-analyzer's checks leave for the next time. The built
    /// bots are elsewhere, in [`Toolchain::bot_dir`].
    #[must_use]
    pub fn cache_dirs(&self) -> [PathBuf; 2] {
        [self.target_dir(), self.analyzer_target_dir()]
    }

    /// Empties [`Toolchain::cache_dirs`]. The next build of each bot starts from the
    /// beginning.
    ///
    /// # Errors
    /// [`Error::CacheInUse`] while a build or a check runs, with nothing removed, or a file
    /// that cannot be removed.
    pub fn clear_cache(&self) -> Result<(), Error> {
        let dirs = self.cache_dirs();
        for dir in &dirs {
            for profile in ["debug", "release"] {
                if CARGO_LOCKS
                    .iter()
                    .any(|lock| locked(&dir.join(profile).join(lock)))
                {
                    return Err(Error::CacheInUse);
                }
            }
        }
        for dir in &dirs {
            // What is in the folder and not the folder, which may be a link to another disk.
            let entries = match fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(io_error(dir, e)),
            };
            for entry in entries {
                let entry = entry.map_err(|e| io_error(dir, e))?;
                let path = entry.path();
                let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
                let removed = if is_dir {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                removed.map_err(|e| io_error(&path, e))?;
            }
        }
        Ok(())
    }

    /// Whether the private Rust has rust-analyzer (D-030, D-178).
    #[must_use]
    pub fn has_rust_analyzer(&self) -> bool {
        self.toolchain_bin("rust-analyzer").exists()
    }

    /// Adds rust-analyzer to the private Rust, as a rustup component, so it always
    /// matches the Rust version (D-030). Needs the network (D-060).
    ///
    /// # Errors
    /// [`Error::NotInstalled`] without the private Rust, or a failed rustup.
    pub fn install_rust_analyzer(&self, log: &mut dyn FnMut(&str)) -> Result<(), Error> {
        if !self.is_installed() {
            return Err(Error::NotInstalled);
        }
        if self.has_rust_analyzer() {
            return Ok(());
        }
        log("Installing rust-analyzer…");
        let mut rustup = self.command("rustup");
        rustup.args([
            "component",
            "add",
            "rust-analyzer",
            "--toolchain",
            RUST_VERSION,
        ]);
        run(rustup, log)
    }

    /// rust-analyzer of the private Rust, with this toolchain's homes and version, and
    /// `CARGO` and `RUSTC` set, so the cargo it runs is never another one on `PATH`
    /// (D-178).
    #[must_use]
    pub fn rust_analyzer(&self) -> Command {
        let mut command = Command::new(self.toolchain_bin("rust-analyzer"));
        command
            .env("RUSTUP_HOME", self.rustup_home())
            .env("CARGO_HOME", self.cargo_home())
            .env("RUSTUP_TOOLCHAIN", RUST_VERSION)
            .env("CARGO", self.bin("cargo"))
            .env("RUSTC", self.bin("rustc"))
            .env("CARGO_TARGET_DIR", self.analyzer_target_dir());
        without_build_settings(&mut command);
        // The cargo it runs reads the user's `~/.cargo/config.toml`, since the copy it works
        // on is in their home folder, and only the environment outranks that file.
        command
            .env("CARGO_BUILD_TARGET", host())
            .env("CARGO_ENCODED_RUSTFLAGS", "")
            .env("RUSTC_WRAPPER", "")
            .env("RUSTC_WORKSPACE_WRAPPER", "");
        hide_console(&mut command);
        command
    }

    /// The copy of `project` that rust-analyzer works on (D-178).
    #[must_use]
    pub fn analyzer_dir(&self, project: &Project) -> PathBuf {
        self.cache
            .join("analyzer")
            .join(project.manifest.id.to_string())
    }

    fn toolchain_bin(&self, program: &str) -> PathBuf {
        self.toolchain_dir()
            .join("bin")
            .join(format!("{program}{}", std::env::consts::EXE_SUFFIX))
    }

    /// Installs rustup if needed, then Rust [`RUST_VERSION`] with the minimal profile.
    /// Needs the network (D-060). `log` receives progress lines. While another
    /// installation runs, it waits for that one instead.
    ///
    /// # Errors
    /// A failed download or checksum, a failed rustup, or an I/O error.
    pub fn install(&self, log: &mut dyn FnMut(&str)) -> Result<(), Error> {
        if self.is_installed() {
            return Ok(());
        }
        let _lock = self.wait_for_others(log)?;
        if self.is_installed() {
            return Ok(());
        }
        // What an installation that was cut off left, so that rustup starts afresh.
        let partial = self.toolchain_dir();
        if partial.exists() {
            fs::remove_dir_all(&partial).map_err(|e| io_error(&partial, e))?;
        }
        if self.bin("rustup").exists() {
            log(&format!("Installing Rust {RUST_VERSION}…"));
            let mut rustup = self.command("rustup");
            rustup.args(["toolchain", "install", RUST_VERSION, "--profile", "minimal"]);
            return run(rustup, log);
        }

        let url = format!(
            "https://static.rust-lang.org/rustup/dist/{}/rustup-init{}",
            host(),
            std::env::consts::EXE_SUFFIX
        );
        log(&format!("Downloading {url}…"));
        let installer = download(&url, 64 * 1024 * 1024)?;
        let checksum = download(&format!("{url}.sha256"), 1024)?;
        if !matches_checksum(&installer, &checksum) {
            return Err(Error::Checksum { url });
        }

        let path = self.rustup_init();
        fs::write(&path, &installer).map_err(|e| io_error(&path, e))?;
        make_executable(&path)?;
        log(&format!("Installing rustup and Rust {RUST_VERSION}…"));
        let mut init = Command::new(&path);
        init.args([
            "-y",
            "--no-modify-path",
            "--profile",
            "minimal",
            "--default-toolchain",
            RUST_VERSION,
        ])
        .env("RUSTUP_HOME", self.rustup_home())
        .env("CARGO_HOME", self.cargo_home())
        // A Rust from the system package manager is fine; it is not ours.
        .env("RUSTUP_INIT_SKIP_PATH_CHECK", "yes");
        let result = run(init, log);
        let _ = fs::remove_file(&path);
        result
    }

    /// Waits until no installation runs: one started by this app, or a rustup that went on
    /// after its app was closed. Others then wait until the returned file is closed.
    fn wait_for_others(&self, log: &mut dyn FnMut(&str)) -> Result<fs::File, Error> {
        const AGAIN: Duration = Duration::from_millis(500);
        fs::create_dir_all(&self.data).map_err(|e| io_error(&self.data, e))?;
        let path = self.data.join("install.lock");
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| io_error(&path, e))?;
        let programs = [self.rustup_init(), self.bin("rustup")];
        let mut told = false;
        let mut wait = || {
            if !told {
                log("Another installation of Rust is running. Waiting for it to finish…");
                told = true;
            }
            std::thread::sleep(AGAIN);
        };
        // A disk without locks holds nobody back.
        while matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)) {
            wait();
        }
        while programs.iter().any(|program| runs(program)) {
            wait();
        }
        Ok(lock)
    }

    /// Where rustup's installer is kept while it runs.
    fn rustup_init(&self) -> PathBuf {
        self.data
            .join(format!("rustup-init{}", std::env::consts::EXE_SUFFIX))
    }

    /// Builds the project's `generated/` bot (written by `rustbot-codegen`) in debug, then
    /// copies the binary to `bots/<project id>/` in the data folder and returns its path.
    /// `log` receives cargo's output line by line. The first build needs the network to
    /// download crates (D-060).
    ///
    /// # Errors
    /// [`Error::NotInstalled`], a failed build, or an I/O error.
    pub fn build(&self, project: &Project, log: &mut dyn FnMut(&str)) -> Result<PathBuf, Error> {
        let built = self.cargo_build(project, false, log)?;
        let package = &project.manifest.bot.package;
        let dir = self.bot_dir(project);
        fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
        let bot = dir.join(program_name(package));
        // Copy, then rename: a bot that is running keeps its old file.
        let tmp = dir.join(format!(".{package}.tmp"));
        fs::copy(&built, &tmp).map_err(|e| io_error(&built, e))?;
        fs::rename(&tmp, &bot).map_err(|e| io_error(&bot, e))?;
        Ok(bot)
    }

    /// Builds the project's `generated/` bot in release mode, for an export (D-135), and
    /// returns the binary's path in the shared target folder.
    ///
    /// # Errors
    /// As [`Toolchain::build`].
    pub fn build_release(
        &self,
        project: &Project,
        log: &mut dyn FnMut(&str),
    ) -> Result<PathBuf, Error> {
        self.cargo_build(project, true, log)
    }

    fn cargo_build(
        &self,
        project: &Project,
        release: bool,
        log: &mut dyn FnMut(&str),
    ) -> Result<PathBuf, Error> {
        if !self.is_installed() {
            return Err(Error::NotInstalled);
        }

        // Cargo reads `.cargo/config.toml` from its working folder and every folder above it,
        // so it runs in the disk's root folder: neither a project (or the repository around
        // it) nor the user's settings for their own projects, in their home folder, slip in a
        // target, a `rustc-wrapper`, a linker or another registry that way.
        fs::create_dir_all(&self.cache).map_err(|e| io_error(&self.cache, e))?;
        let cache = std::path::absolute(&self.cache).map_err(|e| io_error(&self.cache, e))?;
        let root = cache.ancestors().last().unwrap_or(&cache);
        let manifest = project.root.join("generated").join("Cargo.toml");
        let manifest = std::path::absolute(&manifest).map_err(|e| io_error(&manifest, e))?;
        let mut cargo = self.command("cargo");
        cargo.args(["build", "--color", "never"]);
        if release {
            cargo.arg("--release");
        }
        cargo
            .arg("--manifest-path")
            .arg(&manifest)
            .current_dir(root)
            .env("CARGO_TARGET_DIR", self.target_dir());
        run(cargo, log)?;
        let profile = if release { "release" } else { "debug" };
        Ok(self
            .target_dir()
            .join(profile)
            .join(program_name(&project.manifest.bot.package)))
    }

    /// A rustup or cargo command of this toolchain. `RUSTUP_TOOLCHAIN` outranks every
    /// `rust-toolchain` file, so no folder can swap in another compiler.
    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(self.bin(program));
        command
            .env("RUSTUP_HOME", self.rustup_home())
            .env("CARGO_HOME", self.cargo_home())
            .env("RUSTUP_TOOLCHAIN", RUST_VERSION);
        without_build_settings(&mut command);
        command
    }
}

/// Leaves out the user's own settings for their Rust projects, such as another target or
/// a compiler wrapper: with them a bot builds elsewhere or not at all.
fn without_build_settings(command: &mut Command) {
    for name in [
        "CARGO_BUILD_TARGET",
        "CARGO_BUILD_RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTC",
        "CARGO_BUILD_RUSTC_WRAPPER",
        "RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
    ] {
        command.env_remove(name);
    }
}

/// The file name of a bot's program: `<package>`, or `<package>.exe` on Windows.
#[must_use]
pub fn program_name(package: &str) -> String {
    format!("{package}{}", std::env::consts::EXE_SUFFIX)
}

/// The host's rustup target, e.g. `x86_64-unknown-linux-gnu`; MSVC on Windows (D-151).
fn host() -> String {
    let arch = std::env::consts::ARCH;
    if cfg!(windows) {
        format!("{arch}-pc-windows-msvc")
    } else {
        format!("{arch}-unknown-linux-gnu")
    }
}

/// Keeps a console program from opening a console window: the app is a window of its own
/// on Windows. Elsewhere it changes nothing.
pub fn hide_console(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs `command`, sending each line of its output to `log`.
fn run(mut command: Command, log: &mut dyn FnMut(&str)) -> Result<(), Error> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = hide_console(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| io_error(Path::new(&program), e))?;
    if let Some(stderr) = child.stderr.take() {
        // Not `lines()`, which would stop at a path or a message that is not UTF-8, and
        // leave the program writing to a closed pipe.
        let mut stderr = BufReader::new(stderr);
        let mut line = Vec::new();
        while stderr.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            log(String::from_utf8_lossy(&line).trim_end_matches(['\n', '\r']));
            line.clear();
        }
    }
    let status = child.wait().map_err(|e| io_error(Path::new(&program), e))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Failed { program, status })
    }
}

fn download(url: &str, limit: u64) -> Result<Vec<u8>, Error> {
    let failed = |e: ureq::Error| Error::Download {
        url: url.to_owned(),
        message: e.to_string(),
    };
    // The whole download may take long, but not a connection that went silent.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .map_err(failed)?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(failed)
}

/// Whether `data` hashes to the SHA-256 in a `.sha256` file (`<hex>  *rustup-init`).
fn matches_checksum(data: &[u8], sha256_file: &[u8]) -> bool {
    let mut actual = String::new();
    for byte in Sha256::digest(data) {
        let _ = write!(actual, "{byte:02x}");
    }
    std::str::from_utf8(sha256_file)
        .ok()
        .and_then(|text| text.split_whitespace().next())
        .is_some_and(|expected| expected.eq_ignore_ascii_case(&actual))
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| io_error(path, e))
}

/// Windows runs any `.exe`.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)] // the same signature as on Unix
fn make_executable(_: &Path) -> Result<(), Error> {
    Ok(())
}

/// A C compiler on `PATH`, which every bot build needs (D-039).
#[cfg(not(windows))]
#[must_use]
pub fn c_compiler() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    find_program(&path, &["cc", "gcc"])
}

/// The folder of the Visual Studio Build Tools with the C++ tools, which bots for
/// `windows-msvc` need (D-151). rustc finds the linker in it by itself.
#[cfg(windows)]
#[must_use]
pub fn c_compiler() -> Option<PathBuf> {
    let program_files = std::env::var_os("ProgramFiles(x86)")?;
    let vswhere = PathBuf::from(program_files)
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    let mut command = Command::new(vswhere);
    command.args([
        "-latest",
        "-products",
        "*",
        "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
        "-property",
        "installationPath",
    ]);
    let output = hide_console(&mut command).output().ok()?;
    let folder = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !folder.is_empty()).then(|| PathBuf::from(folder))
}

#[cfg(not(windows))]
fn find_program(path: &std::ffi::OsStr, names: &[&str]) -> Option<PathBuf> {
    std::env::split_paths(path)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| candidate.is_file())
}

/// The command that installs the Build Tools' C++ tools through winget (D-151). Their
/// installer shows its own progress and Windows' administrator prompt. Run it only after
/// the user agreed, which includes the Build Tools' license.
#[cfg(windows)]
#[must_use]
pub fn install_c_compiler_command() -> Option<Command> {
    let mut command = Command::new("winget");
    command.args([
        "install",
        "--id",
        "Microsoft.VisualStudio.2022.BuildTools",
        "--exact",
        "--source",
        "winget",
        "--accept-package-agreements",
        "--accept-source-agreements",
        // Also when the Build Tools are there without the C++ tools: winget would otherwise
        // look for a newer version, and find none.
        "--force",
        "--override",
        "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended",
    ]);
    hide_console(&mut command);
    Some(command)
}

/// The command that installs gcc through the system's administrator prompt (D-039), for the
/// package manager this system has. Run it only after the user agreed.
#[cfg(not(windows))]
#[must_use]
pub fn install_c_compiler_command() -> Option<Command> {
    install_command_on(&std::env::var_os("PATH")?)
}

/// [`install_c_compiler_command`] for the package manager on `path`.
#[cfg(not(windows))]
fn install_command_on(path: &std::ffi::OsStr) -> Option<Command> {
    // apt knows no packages, or old ones, until it reads the lists again. Another source's
    // list that cannot be read does not stop the installation.
    const APT: &str = "apt-get update; apt-get install -y build-essential";
    let arguments = [
        ("dnf", &["dnf", "install", "-y", "gcc"][..]),
        ("apt-get", &["sh", "-c", APT][..]),
        (
            "pacman",
            &["pacman", "-S", "--needed", "--noconfirm", "base-devel"][..],
        ),
        (
            "zypper",
            &["zypper", "--non-interactive", "install", "gcc"][..],
        ),
    ]
    .into_iter()
    .find_map(|(manager, arguments)| find_program(path, &[manager]).map(|_| arguments))?;
    let mut command = Command::new("pkexec");
    command.args(arguments);
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::{Toolchain, matches_checksum};

    /// An installation that was cut off is not one, and the next one starts afresh.
    #[test]
    fn half_an_installation_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let toolchain = Toolchain::in_folders(dir.path().join("data"), dir.path().join("cache"));
        let write = |path: std::path::PathBuf| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        };
        write(toolchain.bin("cargo"));
        write(toolchain.toolchain_bin("cargo"));
        assert!(!toolchain.is_installed());
        let manifest = "lib/rustlib/multirust-channel-manifest.toml";
        write(toolchain.toolchain_dir().join(manifest));
        assert!(toolchain.is_installed());
    }

    #[test]
    fn checksums() {
        // SHA-256 of "abc".
        let file =
            b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *rustup-init\n";
        assert!(matches_checksum(b"abc", file));
        assert!(!matches_checksum(b"abd", file));
        assert!(!matches_checksum(b"abc", b""));
    }

    /// An installation waits for one that runs already, also for a rustup that outlived
    /// its app, and deletes nothing of it. Once that one is done, there is nothing to do.
    #[test]
    fn an_installation_waits_for_the_one_that_runs() {
        use std::process::Command;
        let dir = tempfile::tempdir().unwrap();
        let toolchain = Toolchain::in_folders(dir.path().join("data"), dir.path().join("cache"));
        let write = |path: std::path::PathBuf| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        };
        let manifest = "lib/rustlib/multirust-channel-manifest.toml";
        let manifest = toolchain.toolchain_dir().join(manifest);
        let partial = toolchain.toolchain_dir().join("lib/half.rlib");
        write(partial.clone());
        write(toolchain.bin("cargo"));

        // A shell in the place of rustup's installer: it runs until its input closes.
        let shell = if cfg!(windows) {
            std::path::PathBuf::from(std::env::var_os("ComSpec").unwrap())
        } else {
            std::path::PathBuf::from("/bin/sh")
        };
        std::fs::copy(shell, toolchain.rustup_init()).unwrap();
        assert!(!super::runs(&toolchain.rustup_init()));
        let mut installer = Command::new(toolchain.rustup_init());
        let mut installer = super::hide_console(&mut installer)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(super::runs(&toolchain.rustup_init()));

        let (told, waits) = std::sync::mpsc::channel();
        let second = {
            let toolchain = toolchain.clone();
            std::thread::spawn(move || {
                toolchain.install(&mut |line| {
                    let _ = told.send(line.to_owned());
                })
            })
        };
        let line = waits.recv().unwrap();
        assert!(line.starts_with("Another installation"), "{line}");
        assert!(partial.exists());
        write(manifest);
        drop(installer.stdin.take());
        installer.wait().unwrap();
        second.join().unwrap().unwrap();
        assert!(partial.exists());
        assert_eq!(waits.iter().count(), 0);
    }

    /// Ubuntu and Debian read their package lists before gcc is installed.
    #[cfg(not(windows))]
    #[test]
    fn apt_reads_its_lists_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("apt-get"), "").unwrap();
        let command = super::install_command_on(dir.path().as_os_str()).unwrap();
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(
            arguments,
            [
                "sh",
                "-c",
                "apt-get update; apt-get install -y build-essential"
            ]
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn programs_are_found_on_the_path() {
        use super::find_program;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("gcc"), "").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            find_program(&path, &["cc", "gcc"]),
            Some(dir.path().join("gcc"))
        );
        assert_eq!(find_program(&path, &["clang"]), None);
    }
}
