//! The launcher's bot ends with the launcher on Windows (D-206).

#![cfg(windows)]

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Set for the copy of this test that plays the launcher: what it does.
const ROLE: &str = "RUSTBOT_TEST_LAUNCHER";

/// This test program again, as a launcher.
fn launcher(test: &str, role: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--nocapture"])
        .env(ROLE, role)
        .stdin(Stdio::null());
    command
}

fn runs(pid: &str) -> bool {
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

/// Ending the launcher the way Task Scheduler does, from outside, ends its bot.
#[test]
fn a_bot_ends_with_its_launcher() {
    if std::env::var(ROLE).is_ok() {
        rustbot_runner::job::end_children_with_this_process().unwrap();
        // Stands in for the bot: it would run for a minute.
        let mut bot = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        println!("\nbot {}", bot.id());
        bot.wait().unwrap();
        return;
    }
    let mut launcher = launcher("a_bot_ends_with_its_launcher", "start a bot")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let bot = BufReader::new(launcher.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix("bot ").map(str::to_owned))
        .unwrap();
    assert!(runs(&bot));
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    let ended = Instant::now();
    while runs(&bot) {
        assert!(
            ended.elapsed() < Duration::from_secs(10),
            "the bot outlived its launcher"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The launcher still ends with its own exit code: Task Scheduler and the app read it.
#[test]
fn the_launcher_keeps_its_exit_code() {
    if std::env::var(ROLE).is_ok() {
        rustbot_runner::job::end_children_with_this_process().unwrap();
        std::process::exit(i32::from(rustbot_runner::service::CANNOT_START));
    }
    let status = launcher("the_launcher_keeps_its_exit_code", "exit")
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(
        status.code(),
        Some(i32::from(rustbot_runner::service::CANNOT_START))
    );
}
