//! Running a bot, with shell scripts standing in for built bots.

#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::mpsc;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use rustbot_runner::{Bot, LogLine, Stream};
use rustbot_runner::{Error, set_test_server, test_server};

#[cfg(unix)]
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// Collects lines until every one of `lines` has arrived; stdout and stderr interleave freely.
#[cfg(unix)]
fn wait_for(logs: &mpsc::Receiver<LogLine>, lines: &[(Stream, &str)]) {
    let mut seen = Vec::new();
    while !lines.iter().all(|&(stream, text)| {
        seen.iter()
            .any(|l: &LogLine| l.stream == stream && l.text == text)
    }) {
        seen.push(logs.recv_timeout(Duration::from_secs(10)).unwrap());
    }
}

/// Held by a test that writes programs and starts them. A process that another test thread
/// forks meanwhile has the file open for writing until its own exec, and Linux does not
/// start such a file (ETXTBSY).
#[cfg(unix)]
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static PROGRAMS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    PROGRAMS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(unix)]
#[test]
fn start_log_and_stop() {
    let _alone = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let (tx, logs) = mpsc::channel();

    // Environment, both streams, and a clean stop on SIGINT.
    let bot = script(
        dir.path(),
        "polite",
        r#"trap 'echo bye; exit 0' INT
echo "token=$DISCORD_TOKEN guild=${DISCORD_TEST_GUILD_ID:-none} no_color=$NO_COLOR dir=$(pwd)"
echo oops >&2
echo ready
while :; do sleep 0.05; done"#,
    );
    let mut running = Bot::start(&bot, " t0k3n \n", Some(" 123456789012345678 "), &tx).unwrap();
    let env = format!(
        "token=t0k3n guild=123456789012345678 no_color=1 dir={}",
        std::fs::canonicalize(dir.path()).unwrap().display()
    );
    wait_for(
        &logs,
        &[
            (Stream::Stdout, &env),
            (Stream::Stderr, "oops"),
            (Stream::Stdout, "ready"),
        ],
    );
    assert_eq!(running.exit_status().unwrap(), None);
    assert!(running.stop(Duration::from_secs(5)).unwrap().success());
    wait_for(&logs, &[(Stream::Stdout, "bye")]);
    // Stopping again reports the same exit.
    assert!(running.stop(Duration::from_secs(5)).unwrap().success());

    // No test server: an inherited one is not passed on.
    let quiet = script(
        dir.path(),
        "quiet",
        r#"echo "guild=${DISCORD_TEST_GUILD_ID:-none}""#,
    );
    let mut done = Bot::start(&quiet, "t", None, &tx).unwrap();
    wait_for(&logs, &[(Stream::Stdout, "guild=none")]);
    while done.exit_status().unwrap().is_none() {}

    // A bot that ignores SIGINT is killed after the grace period.
    let stubborn = script(
        dir.path(),
        "stubborn",
        "trap '' INT\necho ready\nwhile :; do sleep 0.05; done",
    );
    let mut running = Bot::start(&stubborn, "t", None, &tx).unwrap();
    wait_for(&logs, &[(Stream::Stdout, "ready")]);
    let started = Instant::now();
    assert!(!running.stop(Duration::from_millis(300)).unwrap().success());
    assert!(started.elapsed() >= Duration::from_millis(300));

    assert!(matches!(
        Bot::start(&quiet, "  ", None, &tx),
        Err(Error::NoToken)
    ));
    assert!(matches!(
        Bot::start(&quiet, "t", Some("12a"), &tx),
        Err(Error::InvalidServerId(_))
    ));
}

/// A bot whose app is gone is stopped, also when a new build has replaced its program, and
/// no other program is.
#[cfg(target_os = "linux")]
#[test]
fn a_leftover_bot_is_stopped() {
    let _alone = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(dir.path()).unwrap();
    // A shell that waits for a line, until its input closes.
    let start = |name: &str| {
        let program = dir.join(name);
        std::fs::copy("/bin/sh", &program).unwrap();
        let mut child = std::process::Command::new(&program)
            .args(["-c", "read line"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        (program, child, input)
    };
    let (program, mut bot, _input) = start("my-bot");
    let (_, mut other, _other_input) = start("my-bot-2");
    // The bot is this test's child, so it is gone from /proc once somebody waits for it.
    let waiting = std::thread::spawn(move || bot.wait().unwrap());
    let next = dir.join("next");
    std::fs::copy("/bin/sh", &next).unwrap();
    std::fs::rename(&next, &program).unwrap();
    assert!(rustbot_runner::stop_leftover(&program));
    assert!(!waiting.join().unwrap().success());
    assert!(!rustbot_runner::stop_leftover(&program));
    assert_eq!(other.try_wait().unwrap(), None);
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn test_server_is_stored_per_bot() {
    let dir = tempfile::tempdir().unwrap();
    let bot_dir = dir.path().join("bots/some-id");
    assert_eq!(test_server(&bot_dir).unwrap(), None);
    set_test_server(&bot_dir, Some(" 987654321 ")).unwrap();
    assert_eq!(test_server(&bot_dir).unwrap().as_deref(), Some("987654321"));
    for bad in ["", "abc", "-1", "0", "99999999999999999999999"] {
        assert!(matches!(
            set_test_server(&bot_dir, Some(bad)),
            Err(Error::InvalidServerId(_))
        ));
    }
    set_test_server(&bot_dir, None).unwrap();
    set_test_server(&bot_dir, None).unwrap();
    assert_eq!(test_server(&bot_dir).unwrap(), None);
}
