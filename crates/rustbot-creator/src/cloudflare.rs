//! Deploys to the user's own Cloudflare account through GitHub Actions (D-183–D-185): the
//! files a send to GitHub carries, and the account a Cloudflare API token reaches.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use rustbot_core::Project;
use serde_json::Value;

/// The Workers runtime the Worker is written for.
const COMPATIBILITY_DATE: &str = "2026-11-01";
/// The actions and wrangler the workflow runs with the repository's secrets, pinned to
/// exact commits and versions so a moved tag cannot reach them. Update them on purpose,
/// in an app release.
const CHECKOUT: &str = "actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4.4.0";
const WRANGLER_ACTION: &str =
    "cloudflare/wrangler-action@9acf94ace14e7dc412b076f2c5c20b8ce93c79cd # v3.15.0";
const WRANGLER: &str = "4.169.1";
/// The first line of every file made here.
const MADE: &str =
    "Made by RustBot Creator at every send to GitHub (D-185): do not edit, it is replaced.";

/// The files that deploy the bot from GitHub Actions: the workflow, the image and the
/// Worker that keeps it running. `locked` when the send carries `generated/Cargo.lock`.
pub(crate) fn deploy_files(
    project: &Project,
    branch: &str,
    locked: bool,
) -> BTreeMap<PathBuf, Vec<u8>> {
    let package = &project.manifest.bot.package;
    let branch = serde_json::to_string(branch).unwrap_or_else(|_| "\"main\"".to_owned());
    let workflow = format!(
        r#"# {MADE}
name: Deploy to Cloudflare
on:
  push:
    branches: [{branch}]
  workflow_dispatch:
concurrency:
  group: cloudflare
  cancel-in-progress: true
permissions:
  contents: read
jobs:
  deploy:
    runs-on: ubuntu-24.04
    timeout-minutes: 60
    steps:
      - uses: {CHECKOUT}
      - uses: {WRANGLER_ACTION}
        with:
          apiToken: ${{{{ secrets.CLOUDFLARE_API_TOKEN }}}}
          accountId: ${{{{ secrets.CLOUDFLARE_ACCOUNT_ID }}}}
          wranglerVersion: "{WRANGLER}"
          secrets: |
            DISCORD_TOKEN
        env:
          DISCORD_TOKEN: ${{{{ secrets.DISCORD_TOKEN }}}}
"#
    );
    let rust = rustbot_core::RUST_VERSION;
    let cmake = if project
        .manifest
        .djs_rs
        .features
        .iter()
        .any(|f| f == "voice")
    {
        // djs-rs's `voice` builds a C library with CMake.
        "RUN apt-get update && apt-get install -y --no-install-recommends cmake\n"
    } else {
        ""
    };
    let locked = if locked { " --locked" } else { "" };
    let dockerfile = format!(
        "# {MADE}\n\
         FROM rust:{rust}-trixie AS build\n\
         {cmake}WORKDIR /bot\n\
         COPY . .\n\
         RUN cargo build --release{locked} --manifest-path generated/Cargo.toml\n\
         \n\
         FROM debian:trixie-slim\n\
         RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \\\n    \
         && rm -rf /var/lib/apt/lists/*\n\
         COPY --from=build /bot/generated/target/release/{package} /usr/local/bin/bot\n\
         CMD [\"/usr/local/bin/bot\"]\n"
    );
    let wrangler = format!(
        r#"// {MADE}
{{
  "name": "{name}",
  "main": "deploy/cloudflare/worker.js",
  "compatibility_date": "{COMPATIBILITY_DATE}",
  "containers": [
    {{ "class_name": "Bot", "image": "./Dockerfile", "instance_type": "lite", "max_instances": 1 }}
  ],
  "durable_objects": {{ "bindings": [{{ "class_name": "Bot", "name": "BOT" }}] }},
  "migrations": [{{ "tag": "v1", "new_sqlite_classes": ["Bot"] }}],
  "triggers": {{ "crons": ["* * * * *"] }}
}}
"#,
        name = worker_name(package)
    );
    let worker = format!("// {MADE}\n{WORKER}");
    [
        (".github/workflows/cloudflare.yml", workflow),
        ("Dockerfile", dockerfile),
        ("wrangler.jsonc", wrangler),
        ("deploy/cloudflare/worker.js", worker),
    ]
    .into_iter()
    .map(|(path, text)| (PathBuf::from(path), text.into_bytes()))
    .collect()
}

/// The Worker: one Durable Object starts the bot's container when it is not running, and
/// looks again every minute, from its alarm and from the cron trigger.
// shortcut: written from Cloudflare's docs, not yet tried on a real account; adjust
// once the owner's live test shows how the container behaves.
const WORKER: &str = r#"import { DurableObject } from "cloudflare:workers";

const MINUTE = 60 * 1000;

export class Bot extends DurableObject {
  async keepRunning() {
    const container = this.ctx.container;
    if (!container.running) {
      container.start({ enableInternet: true, env: { DISCORD_TOKEN: this.env.DISCORD_TOKEN } });
    }
    // A container stops a while after its Durable Object goes idle, unless told to wait.
    if (typeof container.setInactivityTimeout === "function") {
      await container.setInactivityTimeout(6 * 60 * MINUTE);
    }
    await this.ctx.storage.setAlarm(Date.now() + MINUTE);
  }

  async alarm() {
    await this.keepRunning();
  }
}

const bot = (env) => env.BOT.get(env.BOT.idFromName("bot"));

export default {
  async scheduled(_controller, env) {
    await bot(env).keepRunning();
  },
  async fetch(_request, env) {
    await bot(env).keepRunning();
    return new Response("The bot is running.\n");
  },
};
"#;

/// A Worker name from the bot's package: lower-case letters, digits and dashes.
fn worker_name(package: &str) -> String {
    let name: String = package
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(63)
        .collect();
    let name = name.trim_matches('-');
    if name.is_empty() {
        "bot".to_owned()
    } else {
        name.to_owned()
    }
}

/// The id of the Cloudflare account `token` reaches, for wrangler in the workflow.
pub(crate) fn account(token: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!("rustbot-creator/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent
        .get("https://api.cloudflare.com/client/v4/accounts")
        .header("Authorization", format!("Bearer {token}"))
        .call()
        .map_err(|e| e.to_string())?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    let body: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    account_in(&body)
}

/// The first account of Cloudflare's answer, or its error.
fn account_in(body: &Value) -> Result<String, String> {
    if body["success"] != true {
        return Err(body["errors"][0]["message"]
            .as_str()
            .unwrap_or("Cloudflare refused the token")
            .to_owned());
    }
    // shortcut: the first account; ask which one if a token reaching several is common.
    body["result"][0]["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "the token reaches no Cloudflare account".to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    #[test]
    fn the_deploy_files_name_the_bot_and_its_branch() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        project.manifest.bot.package = "my_bot".to_owned();
        let files = super::deploy_files(&project, "main", true);
        let text = |path: &str| String::from_utf8(files[Path::new(path)].clone()).unwrap();
        let workflow = text(".github/workflows/cloudflare.yml");
        assert!(workflow.contains("branches: [\"main\"]"), "{workflow}");
        assert!(
            workflow.contains("${{ secrets.DISCORD_TOKEN }}"),
            "{workflow}"
        );
        // Every action the secrets reach is pinned to a commit, and wrangler to a version.
        for line in workflow.lines().filter(|l| l.contains("uses:")) {
            let sha = line.split('@').nth(1).unwrap().split(' ').next().unwrap();
            assert!(
                sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
                "{line}"
            );
        }
        assert!(
            workflow.contains("wranglerVersion: \"4.169.1\""),
            "{workflow}"
        );
        let dockerfile = text("Dockerfile");
        assert!(
            dockerfile.contains("FROM rust:1.100.0-trixie AS build"),
            "{dockerfile}"
        );
        assert!(
            dockerfile.contains("--release --locked --manifest-path"),
            "{dockerfile}"
        );
        assert!(
            dockerfile.contains("/target/release/my_bot /usr/local/bin/bot"),
            "{dockerfile}"
        );
        assert!(!dockerfile.contains("cmake"), "{dockerfile}");
        let wrangler = text("wrangler.jsonc");
        assert!(wrangler.contains(r#""name": "my-bot""#), "{wrangler}");
        assert!(text("deploy/cloudflare/worker.js").contains("export class Bot"));

        project.manifest.djs_rs.features.push("voice".to_owned());
        let files = super::deploy_files(&project, "release/1", false);
        let dockerfile = String::from_utf8(files[Path::new("Dockerfile")].clone()).unwrap();
        assert!(dockerfile.contains("install -y --no-install-recommends cmake"));
        assert!(
            dockerfile.contains("--release --manifest-path"),
            "{dockerfile}"
        );
    }

    #[test]
    fn worker_names_and_accounts_are_read() {
        assert_eq!(super::worker_name("my_bot"), "my-bot");
        assert_eq!(super::worker_name("__"), "bot");
        assert_eq!(super::worker_name(&"a".repeat(80)).len(), 63);
        let ok = json!({ "success": true, "result": [{ "id": "acc1", "name": "Ann" }] });
        assert_eq!(super::account_in(&ok), Ok("acc1".to_owned()));
        let none = json!({ "success": true, "result": [] });
        assert!(super::account_in(&none).is_err());
        let refused = json!({ "success": false, "errors": [{ "message": "Invalid token" }] });
        assert_eq!(super::account_in(&refused), Err("Invalid token".to_owned()));
    }
}
