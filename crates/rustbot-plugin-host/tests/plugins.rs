//! The example plugin and a hostile one, built for wasm32-wasip2 and run in the host.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use rustbot_plugin_host::{Error, Host};

/// Builds a plugin crate once per test run, into a target folder kept between runs.
fn build(manifest: &str, file: &str) -> Vec<u8> {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join(manifest);
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args([
            "build",
            "--release",
            "--locked",
            "--target",
            "wasm32-wasip2",
        ])
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target)
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "{} does not build:\n{}",
        manifest.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read(target.join("wasm32-wasip2/release").join(file)).expect("the component")
}

fn example() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| {
        build(
            "../../examples/plugins/example/Cargo.toml",
            "rustbot_example_plugin.wasm",
        )
    })
}

fn hostile() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| build("tests/hostile/Cargo.toml", "rustbot_hostile_plugin.wasm"))
}

#[test]
fn the_example_adds_its_nodes_and_makes_their_code() {
    let host = Host::new().unwrap();
    let plugin = host.load(example()).unwrap();
    assert_eq!(plugin.id, "example");
    let ids: Vec<&str> = plugin.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["example.shout", "example.roll"]);
    assert_eq!(plugin.crates[0].name, "fastrand");
    assert_eq!(plugin.crates[0].version, "2.3.0");
    let languages: Vec<&str> = plugin.texts.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(languages, ["en", "pl"]);

    let props = [("text".to_owned(), "\"hi\"".to_owned())];
    let code = host.generate(&plugin, "example.shout", &props).unwrap();
    assert!(
        code.contains("(\"hi\").to_string().to_uppercase()"),
        "{code}"
    );
    let error = host.generate(&plugin, "example.shout", &[]).unwrap_err();
    assert_eq!(
        error,
        Error::Refused("example.shout has no text".to_owned())
    );
}

#[test]
fn what_is_not_a_plugin_is_refused() {
    let host = Host::new().unwrap();
    assert!(matches!(host.load(b"not wasm"), Err(Error::NotAPlugin(_))));
}

#[test]
fn a_plugin_reaches_no_files_network_or_environment() {
    let host = Host::new().unwrap();
    let plugin = host.load(hostile()).unwrap();
    let run = |kind: &str| host.generate(&plugin, kind, &[]);
    for kind in ["read", "write", "connect"] {
        assert!(
            matches!(run(kind), Err(Error::Refused(_))),
            "{kind}: {:?}",
            run(kind)
        );
    }
    assert!(!Path::new("/tmp/rustbot-hostile").exists());
    assert_eq!(run("environment"), Ok(String::new()));
}

#[test]
fn a_plugin_that_runs_grows_or_waits_forever_is_stopped() {
    let host = Host::new().unwrap();
    let plugin = host.load(hostile()).unwrap();
    let start = std::time::Instant::now();
    for kind in ["loop", "memory", "sleep"] {
        let result = host.generate(&plugin, kind, &[]);
        assert!(
            matches!(result, Err(Error::Failed(_))),
            "{kind}: {result:?}"
        );
    }
    assert!(start.elapsed().as_secs() < 30);
    let slept = host
        .generate(&plugin, "sleep", &[])
        .unwrap_err()
        .to_string();
    assert!(slept.contains("took longer than 3 seconds"), "{slept}");
}
