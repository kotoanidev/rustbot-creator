# RustBot Creator

**Build Discord bots on your desktop, with no coding or with full control over the code.**

RustBot Creator is a desktop application written in pure Rust for creating Discord bots on
top of [djs-rs](https://github.com/kotoanidev/djs-rs).

> **Pre-alpha.** It works, and you can build and run real bots with it, but it has not been
> released yet. There are no packages, and the interface will still change.

## Screenshots

![The graph editor: the /warn command of the moderation template, with the Discord preview of the selected reply](docs/screenshots/editor.png)

| Start page | Ctrl+K search | Settings |
|---|---|---|
| ![The start page with templates](docs/screenshots/start.png) | ![Searching for "warn" finds the command and the nodes that mention it](docs/screenshots/search.png) | ![Settings](docs/screenshots/settings.png) |

The screenshots are rendered from the app itself, without a window:
`DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null RUSTBOT_SHOTS=<folder> RUSTBOT_SHOTS_ONLY=showcase cargo test -p rustbot-creator -- --ignored shots`.

## What works today

- **Bots from templates or from scratch.** A new project starts from a template: empty,
  moderation with warnings, welcome, roles from a menu, reports by form, or levels.
- **A node-graph editor.** Each slash command and event is a graph of nodes, edited in a
  workspace in the style of VS Code, with a project tree, properties, problems and a
  console.
- **The nodes:**
  - triggers: slash commands with options, members joining and leaving, new messages,
    the bot starting, and reactions;
  - messages: replies (also ones only the author sees), messages to a channel, DMs,
    embeds, buttons, select menus and forms, plus editing, reacting and pinning;
  - moderation: ban, kick, timeout, roles and nicknames;
  - the server: creating and deleting channels and roles, and threads;
  - logic: permission and role checks, comparisons, and waiting;
  - memory: variables that last, kept for the bot, per server, per user or per member,
    and rankings.
- **Checks while you build.** Empty fields, wrong variables and missing permission checks
  are shown on the graph before the bot runs.
- **Build and run inside the app.** The graphs become readable Rust in the project's
  `generated/` folder. The first build installs a private Rust toolchain for your bots, in
  the app's data folder. The bot token is kept in the system keyring, and the bot runs with
  its logs in the app.
- **A first-run wizard and a Discord guide.** It sets the language and look, installs the
  tools after asking, and walks through the Developer Portal: the token, the intents, the
  invite and the test server, each checked.
- **Themes.** Light, dark and any gpui-component theme dropped into the themes folder.
- **Export.** The bot as a standalone Rust project, or as a ready program, with a README,
  `.env.example` and the license you pick.
- **Hosting on your PC.** The bot runs in the background from every login, as a
  `systemd --user` service on Linux or a Task Scheduler task on Windows, with its state
  and logs in the app.
- **Your own Rust.** A "Custom code" node calls your functions in the project's `src/`,
  written in a built-in editor with help from rust-analyzer. The generated code is shown
  read-only beside it.
- **GitHub and Cloudflare.** Sign in to GitHub with a code, then send the project to a
  repository as one commit. From there, GitHub Actions can deploy the bot to Cloudflare
  Containers on every send. Not yet tried on real accounts.
- **Plugins.** WebAssembly components add their own nodes, and run sandboxed in the app
  with no files, network or environment. See the
  [example plugin](examples/plugins/example).
- **A marketplace.** Free plugins, templates and themes from the reviewed index in
  [rustbot-marketplace](https://github.com/kotoanidev/rustbot-marketplace), each checked
  against its SHA-256. The app goes online for it only when the tab is opened.
- **English and Polish.** Fully local: no account and no telemetry.

## Coming next

A public release for Fedora, Ubuntu and Windows. Windows support is new and not yet
tested on a real PC. The plan is in [`ROADMAP.md`](ROADMAP.md).

## Building from source

On Fedora or Ubuntu, with Rust from [rustup](https://rustup.rs):

```bash
git clone https://github.com/kotoanidev/rustbot-creator
cd rustbot-creator
pkexec scripts/install-build-deps.sh   # once: the system libraries of the UI (dnf or apt)
cargo run --release -p rustbot-creator
```

On Windows 10 or 11, Rust from rustup needs the Visual Studio Build Tools with the C++
workload; then run the same commands without the `pkexec` line.

To run a bot, you need a Discord application and its bot token from the
[Discord Developer Portal](https://discord.com/developers/applications).

## Status

Pre-alpha. Progress is in [`PROGRESS.md`](PROGRESS.md), and every decision with its
reasons is in [`docs/DECISIONS.md`](docs/DECISIONS.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion
in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.

RustBot Creator is an independent project and is not affiliated with Discord Inc.
