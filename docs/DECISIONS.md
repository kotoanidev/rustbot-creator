# Decision log

Every significant decision in RustBot Creator is recorded here. Decisions marked **Owner**
were made by the project owner and are binding. Changing one requires asking the owner again.

Format: `D-NNN`, then a title. Each entry gives the date, who decided, the decision, the
alternatives that were considered, and why.

---

## Owner decisions

### D-001 — Name: RustBot Creator, repository `rustbot-creator`
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The application is called **RustBot Creator**. The repository is
  `github.com/kotoanidev/rustbot-creator`. Crate names are still open.
- **Alternatives:** repository `RustBot-Creator`, `rustbot`.

### D-002 — Public repository, work directly on `main`
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The repository is public from the start. Every significant change is committed
  to `main` and pushed immediately, so work survives interrupted sessions. No feature branches.
- **Why:** unlimited free GitHub Actions minutes, including the Windows and macOS runners,
  and the community can follow the project from day one.
- **Alternatives:** private until the first release; feature branches + PRs.

### D-003 — License of the application: `MIT OR Apache-2.0`
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The application is dual-licensed under MIT or Apache-2.0, at the user's option.
  This is the same license as djs-rs. The license of the code the app *generates* for users'
  bots is a separate, open question.
- **Why:** it is the Rust ecosystem convention, and a permissive license lets community
  plugins choose their own license.
- **Alternatives:** GPL-3.0-or-later, MPL-2.0.

### D-004 — Working process copied from djs-rs
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The project keeps this decision log, a resumable `PROGRESS.md` and a phased
  `ROADMAP.md`, and uses [Conventional Commits](https://www.conventionalcommits.org/).
- **Alternatives:** the same process with branches + PRs; the same process with Polish
  repository content.

### D-005 — Language
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Claude talks to the owner in Polish. The repository is **100% English**:
  code, identifiers, comments, docs, commit messages, issue and PR texts, and the
  repository description. The **only exception** is the Polish UI translation files (e.g.
  `locales/pl/`, D-024). This was confirmed by the owner on 2026-11-17. Text Claude files
  in other repositories, such as djs-rs issues, is in English too.

### D-006 — The owner makes every significant decision
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Claude never makes a significant decision on the owner's behalf. It asks,
  offering options and marking a recommendation, then records the answer here. This covers
  architecture, dependencies, UI framework, file formats, public interfaces, naming, scope,
  phase order, licensing, publishing and repository settings.

### D-007 — Pure-Rust desktop application, bots built on djs-rs
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The application is written in pure Rust. The bots it creates use
  [djs-rs](https://github.com/kotoanidev/djs-rs), which was at `0.1.0-alpha.1` when this was
  decided.

### D-008 — djs-rs problems are reported, not fixed here
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** djs-rs is in alpha. Its bugs, gaps and remarks about it are filed as issues
  in `kotoanidev/djs-rs`, where another agent handles them. This project never patches or
  works around djs-rs internally. If a djs-rs problem blocks progress, work stops and waits
  for a new djs-rs release.

### D-009 — Platform order: Linux (Fedora first), then Windows, macOS later
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Fedora is the priority platform and the test environment. Linux support then
  extends to all major distributions. Windows comes after Linux is finished. macOS is only a
  future prospect, but nothing should rule it out.
- **Amended by D-124:** Windows comes right after the public Linux release.

### D-010 — Product scope (owner's brief)
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The brief that planning will turn into a detailed plan:
  - **Easy creator:** someone with no programming knowledge can build a complete bot. It
    should be like a "start it"-style panel but much freer, with no limits, able to do
    absolutely anything.
  - **Advanced creator:** control over every feature. Building a bot needs some skill but
    stays simple and convenient. It includes a built-in file editor.
  - **UI:** similar to VS Code, professional, no neon, with a foundation for community
    plugins and themes.
  - **Dependencies:** the application installs all of its dependencies by itself.
  - **Priorities:** a pleasant, easy experience, and performance.
  - **Integrations:** GitHub built in, plus hosts (Cloudflare and other compatible ones).
    Integrations with more apps and services will be chosen later.
  - **Output:** a bot can be downloaded as source code or as a ready deploy, hosted from the
    app on the user's own PC, or deployed to Cloudflare or other popular compatible hosts.

### D-011 — UI framework: gpui + gpui-kit
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The UI is built on [gpui](https://crates.io/crates/gpui), the GPU-accelerated
  framework behind the Zed editor, through [gpui-kit](https://github.com/longbridge/gpui-kit).
  gpui-kit is Apache-2.0 and was at v0.10.0 on 2026-11-16. It pins the matching gpui
  release and provides a code editor (Tree-sitter, LSP diagnostics, completion and hover), a
  serializable dock layout with draggable tabs, JSON themes, 75+ components, AccessKit
  accessibility and headless UI tests.
- **Risk accepted:** both are pre-1.0 and their APIs change often.
- **Alternatives:** iced 0.14 (no ready dock or code editor), egui 0.37 (harder to make look
  professional, weaker editor), Slint 1.19 (GPLv3 / royalty-free / commercial license).

### D-012 — Bots are generated Rust code
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Both creator modes produce a real Rust project on djs-rs, compiled by cargo.
  There is one source of truth, no interpreter, full native performance, and "source code"
  is the natural output. The PC therefore needs a Rust toolchain and a linker or C compiler,
  which the app installs (D-010). The first build takes minutes, and later rebuilds take
  seconds.
- **Alternatives:** a prebuilt engine interpreting a bot description; a hybrid with an
  interpreter for preview and code generation for export.

### D-013 — Cloudflare: Containers first, Workers later
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Full gateway bots are deployed to Cloudflare as Linux containers
  (Cloudflare Containers, kept alive), which needs no changes in djs-rs. Workers, which
  can run only HTTP-interactions bots, come in a later phase. They depend on djs-rs
  supporting `wasm32` and an HTTP interactions server, neither of which exists in
  `0.1.0-alpha.1`.
- **To verify when the phase is planned:** Containers pricing and plan (likely Workers
  Paid), keep-alive configuration, and outbound WebSocket behaviour.
- **Alternatives:** Workers only; both from the start; Cloudflare after other hosts.

### D-014 — Easy creator: forms + node graph
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** In the easy creator, simple settings (command name, description,
  permissions, …) are edited in forms, and logic is a node graph wired by dragging, e.g.
  `/ban → has permission? → yes: ban user → reply` / `no: reply`.
- **Alternatives:** node graph only; Scratch-like blocks; forms + a list of steps.

### D-015 — One project, two views
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** A bot is one project. Its graph and forms are the source of truth. The Rust
  code generated from them lives in a separate directory and is never edited by hand. In
  the advanced mode the user writes their own Rust modules, which the graph calls through a
  "custom code" node. The user can switch between the modes in both directions without
  losing work.
- **Alternatives:** one-way "eject" to a plain Rust project; full two-way graph↔code sync
  (arbitrary Rust cannot be shown faithfully as a graph); separate project types.

### D-016 — Plugins run as WASM in wasmtime
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Community plugins (logic, panels, new nodes, integrations) are WebAssembly
  modules run in wasmtime, as Zed's extensions are. They are sandboxed and get each
  capability as a separate grant. They can be written in Rust or any language that
  compiles to WASM, and the engine is pure Rust. Plugins do not draw UI themselves; they
  describe it through the app's API. Themes are data files (JSON, gpui-kit's format). That
  was stated in the question and not objected to, and VS Code theme import is still open.
- **Alternatives:** JS through gpui-kit's `gpui-shell` (QuickJS, written in C);
  native `.so`/`.dll` (no sandbox, no stable Rust ABI); declarative-only first.

### D-017 — The app manages a private toolchain
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The app installs its own rustup and Rust toolchain into its data directory,
  at the version the generated code needs. It never touches the user's `~/.cargo` or
  `~/.rustup`. System packages, such as a C compiler or linker, are installed only with the
  user's consent, through the system's administrator prompt. This costs about 1 GB of disk.
- **Alternatives:** reuse the user's rustup and install the missing parts; ask on first
  run; build inside Podman/Docker containers.

### D-018 — djs-rs asked for HTTP interactions + wasm32 now
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The need for the Workers phase (D-013) was filed right away as
  [kotoanidev/djs-rs#3](https://github.com/kotoanidev/djs-rs/issues/3), so djs-rs has time
  before that phase.
- **Alternatives:** file it when the Workers phase is planned.

### D-019 — Project format: a folder of TOML + JSON files
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** A bot project is a folder of text files, readable in git diffs and
  mergeable. Settings are in `project.toml`. Graphs are JSON, one file per command or
  event. The user's own Rust modules are in `src/`. Generated code (D-015) is in a separate
  directory. The exact layout and schema versioning are still open.
- **Alternatives:** a folder of RON; a folder of JSON only; a single SQLite file.

### D-020 — Secrets: OS keyring, encrypted file as fallback
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Bot tokens and GitHub and Cloudflare tokens are stored in the OS keyring
  (Secret Service via KDE Wallet or GNOME Keyring, Windows Credential Manager, macOS
  Keychain). Where no keyring exists, they go to an encrypted file unlocked by a master
  password. Secrets never enter project files or git.
- **Alternatives:** keyring only; encrypted file only.

### D-021 — GitHub sign-in: OAuth device flow
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The user clicks "Connect" and types a short code on github.com. The app holds
  only a public client ID, with no client secret. On 2026-11-17 the owner registered a
  **GitHub OAuth App** and handed its management to Claude. Its client ID is
  `Ov23liQbIFt9vqboIA0x`. That value is public, but the client secret must never enter the
  repository. "Enable Device Flow" is on in the app's settings: `POST
  https://github.com/login/device/code` with this client ID returned a device code on
  2026-11-17.
- **Alternatives:** a pasted Personal Access Token; OAuth with a PAT as an advanced option.

### D-022 — Self-hosting: in-app process + background service
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** While the user works, a bot runs as a child process of the app. "Host on
  this PC" installs it as a per-user service (`systemd --user` on Linux, Task Scheduler on
  Windows) with autostart and restarts. Logs and status are always visible in the app.
- **Alternatives:** only while the app runs; always a system-wide service.

### D-023 — Generated code is MIT-0; the user picks their bot's license
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Templates and generated code are licensed MIT-0, which needs no attribution,
  so the whole bot belongs to its user. When creating a project, the user may choose a
  license for their bot. By default there is none.
- **Alternatives:** `MIT OR Apache-2.0` (every bot would have to keep the notice); no
  license, with a statement in the README.

### D-024 — UI in English and Polish from the start, with i18n
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** All UI text goes through an i18n system from day one. English and Polish
  ship with the first version, and the system is ready for community translations,
  including as plugins or language packs. Which i18n library is still open. The Polish
  translation files are the only non-English content allowed in the repository (D-005).
- **Alternatives:** English only with i18n ready; English only, i18n later.

### D-025 — Linux distribution: native packages, RPM on Copr first
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The first package is an RPM in Copr for Fedora, then .deb, AUR, openSUSE
  and a tarball. Updates come through the package manager. Flatpak is not used first,
  because its sandbox conflicts with D-017 (installing system packages) and D-022
  (`systemd --user` services).
- **Alternatives:** AppImage + tarball with a built-in updater; Flatpak (Flathub); RPM +
  AppImage together.

### D-026 — Quality bar: gate + performance budgets
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Every code change passes `fmt`, `clippy -D warnings` and the tests, including
  gpui-kit's headless UI tests, with CI on Linux (Windows joins with D-009). Key paths have
  measured budgets: startup time, frame time, memory, and the speed of code generation and
  of builds. A stage is not done until its numbers are measured. The budget values are
  still open.
- **Alternatives:** the full djs-rs level (benchmarks and stress tests for every stage);
  a minimal gate without performance measurements.

### D-027 — The app builds with the latest stable Rust, with no MSRV
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The app uses edition 2024 and is always built with the latest stable Rust.
  It promises no MSRV, because users install packages rather than compile it, and gpui
  raises its requirements quickly. This applies to the app only. Bots are built by the
  private toolchain (D-017).
- **Alternatives:** a fixed MSRV bumped deliberately; an exact pinned version.

### D-028 — A multi-crate Cargo workspace from the start
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Separate crates from day one: the core (project model, no UI), the code
  generator, the toolchain manager, the runner/hosting, the plugin host, the plugin SDK,
  the integrations, and the UI app. Logic is testable without a window, and rebuilds are
  faster. The exact crate list is confirmed with the owner when the skeleton is built.
- **Alternatives:** one crate, split later; UI + core + SDK.

### D-029 — Crate prefix `rustbot-`
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Crates are named `rustbot-*` (e.g. `rustbot-core`, `rustbot-codegen`,
  `rustbot-plugin-sdk`). `rustbot` itself is taken on crates.io, so the binary and the
  package are `rustbot-creator`. On 2026-11-17 `rustbot-creator`, `rustbot-core`,
  `rustbot-plugin` and `rustbot-sdk` were free. At least the plugin SDK will be published.
- **Alternatives:** `rbc-*`; `rustbot-creator-*`.

### D-030 — rust-analyzer comes as a rustup component
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The editor's LSP server is rust-analyzer, installed into the private
  toolchain (D-017) with `rustup component add rust-analyzer`, so it always matches the
  Rust version.
- **Alternatives:** download it from rust-analyzer's GitHub releases; no LSP at first.

### D-031 — Vertical slice first
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The first implementation phase is the smallest end-to-end path through every
  layer: the app window with the dock, a new project, a `/ping` command in the graph, code
  generation, a build with the private toolchain, and running the bot with its logs in the
  app. It validates the architecture before the scope widens.
- **Alternatives:** layer by layer; a UI prototype with mock data first.

### D-032 — The easy mode is widened first
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** After the slice, the easy mode (forms + graph) is widened first, because the
  advanced mode stands on the same graph (D-015) and the easy mode is the app's
  differentiator.
- **Alternatives:** the advanced mode first; both in parallel.

### D-033 — Scope of the first public release (Fedora)
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The first public release contains everything below. The order of phases
  within it is still open.
  - both modes and running the bot inside the app;
  - export as source code and as a ready build;
  - hosting on the user's PC in the background (`systemd --user`, D-022);
  - GitHub integration (device flow sign-in, creating a repository, pushing the project);
  - deploying to Cloudflare Containers (D-013);
  - JSON themes, with built-in dark and light themes (D-034).
- **Amended by D-123:** the first public release, on Fedora and Ubuntu, comes before
  the advanced mode, GitHub and Cloudflare Containers, which come in later releases.

### D-034 — Themes in the first release, WASM plugins after it
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** JSON themes, with built-in dark and light, ship in the first release. WASM
  plugins (D-016) come in the release after it. From day one the built-in nodes and panels
  are registered the same way plugins will register theirs, so adding the plugin system
  does not require a rewrite.
- **Alternatives:** both in the first release; both after it.

### D-035 — Phase order of the first release: the modes first, then the ways to ship
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** 2 vertical slice (workspace skeleton + CI first) → 3 easy mode → 4 advanced
  mode → 5 JSON themes + first run → 6 export → 7 hosting on the PC → 8 GitHub →
  9 Cloudflare Containers → 10 RPM on Copr + release 1. Each way to ship builds on the
  previous one: the export's build is what hosting and Cloudflare deploy. The details are
  in `ROADMAP.md`.
- **Alternatives:** the whole no-code path first, advanced mode last; interleaved, with
  local shipping early and the external services after the advanced mode.
- **Amended by D-123:** the order after phase 3 follows the incubation timeline.

### D-036 — Crates are created when their phase starts
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The vertical slice creates six crates: `rustbot-core` (project model,
  graph, node registry), `rustbot-codegen` (graph → Rust/djs-rs code), `rustbot-toolchain`
  (private rustup, system packages, `cargo build`), `rustbot-runner` (running the bot, logs),
  `rustbot-secrets` (keyring + encrypted file) and `rustbot-creator` (the gpui app).
  `rustbot-github`, `rustbot-cloudflare`, `rustbot-plugin-host` and `rustbot-plugin-sdk` are
  created in their own phases. No empty crates are kept in advance.
- **Alternatives:** the whole skeleton at once; fewer, larger crates in the slice.

### D-037 — i18n: Fluent for the app's text, rust-i18n inside gpui-kit
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The app's own text uses [Fluent](https://projectfluent.org/) (pure Rust),
  which handles Polish plural forms ("1 plik, 2 pliki, 5 plików") and is a format
  translators know. gpui-kit's components keep their own rust-i18n (YAML) strings, and the
  app supplies a Polish YAML for them.
- **Alternatives:** rust-i18n everywhere (one system, but no plural rules).

### D-038 — Performance budgets: balanced
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Measured on the owner's laptop (i7-1355U, 16 GB RAM, Iris Xe, KDE on
  Wayland), with bots in debug builds and dependencies already compiled:

  | Path | Budget |
  |---|---|
  | Startup to an interactive window | ≤ 500 ms |
  | Frame time (p99), graph of 500 nodes | ≤ 16.6 ms (60 FPS) |
  | Memory, one project open | ≤ 200 MB |
  | Code generation, 500 nodes | ≤ 100 ms |
  | Rebuild after a small change | ≤ 10 s |

- **Alternatives:** strict (250 ms, 120 FPS, 100 MB, 20 ms, 3 s); relaxed (1 s, 30 FPS,
  400 MB, 500 ms, 30 s).

### D-039 — C compiler: the system gcc, installed with consent
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** A C compiler is required to build bots in every setup. djs-rs uses `ring`
  for TLS, which compiles C, and rustc on Linux links through `cc`. If gcc is missing, the
  app installs it through the package manager behind the system's administrator prompt:
  `dnf install gcc` on Fedora, `build-essential` on Debian/Ubuntu, `base-devel` on Arch,
  `gcc` on openSUSE. The owner's machine has gcc 16.2.1 and cmake 4.3.0.
- **Alternatives:** a private zig with cargo-zigbuild (no admin rights, ~80 MB, pre-1.0);
  gcc if present, otherwise zig.

### D-040 — Generated code is committed in `generated/`
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** A bot project's generated Rust code lives in `generated/` (D-015) and is
  committed. The bot's repository builds with plain cargo, without RustBot Creator, so
  there is no lock-in and GitHub Actions can build and deploy it. Code generation is
  deterministic, so diffs show only real changes. Layout v0:
  `project.toml` (settings, `schema = 1`, djs-rs version, license), `graphs/commands/*.json`,
  `graphs/events/*.json`, `src/` (the user's modules), `generated/` (`Cargo.toml`,
  `src/main.rs`, never edited by hand), and `.gitignore` (`target/`, `.env`).
- **Alternatives:** source only, with the generated code in a gitignored `.rustbot/` and a
  standalone project only through export.

### D-041 — Dependency set of the vertical slice
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Approved as a set:
  - already in gpui-kit's tree: `serde`, `serde_json`, `anyhow` (app-level errors),
    `smol` (async in the app), `tracing`;
  - new: `toml` 1.2 (D-019), `thiserror` 2 (typed errors in library crates),
    `fluent-bundle` 0.16 + `unic-langid` 0.9 (D-037), `keyring` 4.2 (D-020; on Linux its
    default store is the pure-Rust zbus Secret Service), `directories` 6 (XDG paths,
    D-017), `ureq` 3 + `sha2` 0.11 (downloading `rustup-init` and verifying its checksum),
    `tracing-subscriber`;
  - dev-only: `insta` (snapshots of generated code), `tempfile`.
  The encrypted-file fallback for secrets (D-020) and its crypto come in a later phase,
  since Fedora KDE has KWallet. Any dependency outside this set still needs approval.
- **Alternatives:** approve each dependency separately.

### D-042 — Our own node-graph canvas on gpui-kit's gpui
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** The easy mode's graph editor is written in this project, on the gpui
  version gpui-kit pins (`gpui-pre` 0.3.12 at gpui-kit 0.10.0). This gives full control
  over UX and the D-038 budget (500 nodes at 60 FPS). The existing crates cannot share a
  window with gpui-kit: `ferrum-flow` 0.3.1 is on `gpui` 0.2, and `gpui-node-graph` 0.1.0 is
  on `gpui-unofficial`.
- **Alternatives:** port `ferrum-flow` (Apache-2.0) as a fork; ask its author to support
  gpui-kit's gpui and wait.

### D-043 — Start Phase 2; plan each later phase when it starts
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Implementation starts with Phase 2 (the vertical slice). Each later phase
  (the node catalog, the GitHub scope, other hosts, …) is planned in detail at its start,
  using what the working slice has shown.
- **Alternatives:** plan phases 3–10 in detail before writing code.

### D-044 — Window layout: classic VS Code
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** An activity bar on the left, a side panel (the project tree), tabbed
  editors in the centre (graphs, files), a bottom panel (logs, problems) and a status bar
  (bot state, Rust version, branch, language). It is all built on gpui-kit's dock, so users
  can rearrange it.
- **Alternatives:** the same with a permanent right-hand properties panel for the selected
  node.

### D-045 — CI: Fedora 44 and Ubuntu from the start
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** GitHub Actions runs the gate as a matrix: a `fedora:44` container (the
  priority platform, D-009) and `ubuntu-latest`. The repository is public, so the minutes
  are free.
- **Alternatives:** the `fedora:44` container only; `ubuntu-latest` only.

### D-046 — Lints as in djs-rs
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `unsafe_code = "deny"`. Clippy `all` + `pedantic` warn, and CI runs with
  `-D warnings`. `missing_docs` applies in library crates but not in the app, and
  `missing_debug_implementations`, `unreachable_pub` and `rust_2018_idioms` are on.
- **Alternatives:** milder (clippy `all` only, no docs requirement); stricter (+ clippy
  `nursery`, `missing_docs` everywhere).

### D-047 — Data in the graph: text templates + data pins
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Text fields accept simple templates, as popular bot panels do
  (`Banned {target.name}`). Computations and complex logic use data pins wired between
  nodes. Both compile to typed Rust and are checked before the build. Execution order is a
  separate kind of wire (flow).
- **Alternatives:** data pins only (Blueprints-like); templates/variables only, with wires
  for order only.

### D-048 — Node positions live in a separate layout file
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Logic is in `graphs/<kind>/<name>.json`, and canvas positions are in
  `graphs/<kind>/<name>.layout.json`. Moving a node does not touch the logic file, so diffs
  and reviews show only real changes.
- **Alternatives:** positions inline in the graph file.

### D-049 — Gateway intents are computed from the graph
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Code generation derives the intents from the nodes used, so a beginner
  never has to know about them. `project.toml` stores only extra intents added by hand
  (advanced mode). The app warns about privileged intents (e.g. `MESSAGE_CONTENT`) that
  must be enabled in the Discord Developer Portal.
- **Alternatives:** intents chosen by hand in `project.toml`.

### D-050 — A random UUID identifies a project (extends D-041 with `uuid`)
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `project.toml` has an `id`, a random UUID v4 generated once when the
  project is created. Secrets in the keyring are keyed by it (D-020), so it survives moving
  or renaming the folder. The `uuid` crate (1.29.3) is already in gpui's dependency tree,
  so it adds nothing to the build. It is added to the approved set of D-041.
- **Alternatives:** key secrets by the bot's package name (collisions, lost on rename) or
  by the folder path (lost on move).

### D-051 — Project format v0
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** Approved as shown:

  ```toml
  # project.toml
  schema = 1
  id = "3f2b6c1e-8a4d-4f7e-9b1a-2c5d7e8f9a0b"
  [bot]
  name = "Ping Bot"
  package = "ping-bot"
  description = "Replies to /ping."
  license = ""            # SPDX expression, empty = none (D-023)
  [djs-rs]
  version = "0.1.0-alpha.1"
  features = []
  [gateway]
  extra-intents = []      # the rest come from the graph (D-049)
  ```

  ```json
  // graphs/commands/ping.json
  { "schema": 1,
    "nodes": {
      "n1": { "type": "core.slash_command",
              "props": { "name": "ping", "description": "Replies with Pong!" } },
      "n2": { "type": "core.reply", "props": { "content": "Pong, {user.name}!" } } },
    "edges": [ { "from": "n1.then", "to": "n2.run" } ] }
  // graphs/commands/ping.layout.json
  { "schema": 1, "nodes": { "n1": [0, 0], "n2": [280, 0] } }
  ```

  - Nodes are a map from id to node, with sorted keys for deterministic diffs. The app
    assigns ids (`n1`, `n2`, …), and they never change.
  - Node types are namespaced: `core.` for built-ins, a plugin's id for plugin nodes
    (D-034).
  - There is one list of edges, `from`/`to` as `node.pin`. The node registry knows whether
    a pin is flow or data.
  - Templates use `{path}`, and `{{` and `}}` give literal braces, as in Rust's `format!`.
- **Alternatives:** readable, editable node ids (`command`, `reply`).

### D-052 — Node registry: node types are Rust structs (data only)
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** A node type is plain data: an id (`core.reply`), a category (Trigger,
  Action, Logic, Data), pins (flow/data, in/out), props (form fields, with whether text
  takes templates), the variables a trigger provides, and the intents it needs (D-049).
  Built-ins are defined in Rust and registered through the same `Registry::register` that
  WASM plugins will use with the same structs serialized (D-034). The registry validates
  graphs for the "Problems" panel. Labels are Fluent keys derived from the id
  (`node-core-reply`, `node-core-reply-content`, D-037). The Rust code for each node type
  comes from `rustbot-codegen`, not from the registry.
- **Alternatives:** declarative TOML files per node type.

### D-053 — Template variables have short names
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** For example `{user.name}`, `{user.mention}`, `{channel.name}`,
  `{server.name}`, `{option.<name>}`. They are short and beginner-friendly, like popular
  bot panels.
- **Alternatives:** djs-rs/discord.js paths (`{interaction.user.username}`).

### D-054 — `{user.name}` is the name people see in the chat
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `{user.name}` is the server nickname if there is one, otherwise the global
  display name, otherwise the username. The exact values are separate:
  `{user.username}`, `{user.display_name}`, `{member.nickname}`.
- **Alternatives:** the username.

### D-055 — Slash commands: a test server while working, global when shipped
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** When the bot runs from the app, its commands are registered on a test
  server the user picks, so they appear at once. Export, hosting and deploys register
  them globally. This is how djs-rs's own example works.
- **Alternatives:** always global; a per-project setting.

### D-056 — The generated bot reads its settings from the environment, or `.env`
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `DISCORD_TOKEN` and `DISCORD_TEST_GUILD_ID`. If the guild id is set, the
  commands are registered on that server; if not, they are registered globally (D-055).
  The runner passes both from the keyring and never writes them to disk. Anyone running an
  exported bot by hand can use a `.env` file instead, which is gitignored (D-040). This is
  how the djs-rs examples work.
- **Alternatives:** environment variables only.

### D-057 — Generated code: one module per graph
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `generated/src/main.rs` holds the client, the intents and the command
  registration. `generated/src/commands/<name>.rs` and `generated/src/events/<name>.rs` hold
  one module per graph. This is readable after export, and editing one graph changes one
  file.
- **Alternatives:** a single `main.rs`.

### D-058 — Code is generated as tokens: `quote` + `prettyplease` (extends D-041)
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `rustbot-codegen` builds code with `quote`/`proc-macro2` (already in the
  tree) and formats it with `prettyplease` 0.3 on `syn` 3. Project content, which may come
  from a cloned repository, then cannot escape a string literal into code that is compiled
  and run. The output is formatted deterministically without rustfmt. These crates are
  added to the approved set of D-041.
- **Alternatives:** text templates with `{:?}` escaping; text templates + rustfmt from the
  private toolchain.

### D-059 — Dependencies of the generated bot
- **Date:** 2026-11-17 · **Decided by:** Owner
- **Decision:** `djs-rs`, `tokio` (macros, multi-threaded runtime) and `tracing-subscriber`.
  The last prints djs-rs's logs (connection, errors, rate limits), and the runner shows
  them in the Logs panel, as in the djs-rs examples.
- **Alternatives:** `djs-rs` + `tokio` only.

### D-060 — Fully local, no accounts
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** The app works 100% locally, and nobody needs an account to use it: there
  is no RustBot Creator account, sign-in, telemetry or cloud backend. The internet is used
  only where a feature cannot work without it: installing packages (the toolchain, crates,
  system packages), hosting and deploys, external integrations (GitHub, Cloudflare and
  later ones), and running the bot itself, which talks to Discord. Each of these is
  optional and started by the user. Templates, node types, themes, translations and docs
  ship with the app.
- **Amended by D-125:** an account exists only inside the optional RustBot Cloud.

### D-061 — App id `io.github.kotoanidev.RustBotCreator`
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** The reverse-DNS id for the desktop file and D-Bus. Data and cache live in
  `~/.local/share/rustbot-creator` and `~/.cache/rustbot-creator`.
- **Alternatives:** an id from the owner's own domain.

### D-062 — The bots' Rust version is pinned per app release
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** Each app release installs one tested Rust version into the private
  toolchain, now `1.100.0` (`rustbot_core::RUST_VERSION`), and only the next release bumps
  it. `generated/rust-toolchain.toml` pins it too, so a hand build of an export uses the
  same version.
- **Alternatives:** always the latest stable; djs-rs's MSRV (1.89).

### D-063 — Bots share one build cache
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** One `CARGO_TARGET_DIR` at `~/.cache/rustbot-creator/target`, so djs-rs and
  the other dependencies compile once for every bot. Right after a build, the binary is
  copied into that bot's own folder, so two bots with the same package name never
  overwrite each other.
- **Alternatives:** a separate `generated/target` per bot.

### D-064 — Project trust: ask before the first build of a project from elsewhere
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** This works like VS Code's Workspace Trust. Projects created in the app are
  trusted. A project from elsewhere (cloned, downloaded) opens for viewing and editing,
  and its first "Build/Run" shows what it contains (the user's own code, dependencies)
  and asks for one confirmation, which is remembered for that project.
- **Alternatives:** no prompt (as plain cargo); a prompt before every build of a project
  from elsewhere.

### D-065 — The test server id is the user's, outside the project
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** The test server (D-055) is stored in the app's data folder and keyed by the
  project id, like the token. A cloned project imposes nobody's server, and changing it
  never touches git.
- **Alternatives:** in `project.toml`, shared with collaborators.

### D-066 — Node properties in a side-bar panel
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** The selected node's form is a "Properties" panel under the project tree in
  the side bar, like VS Code's Outline under the Explorer. It is a dock panel, so it can be
  moved or closed. The canvas stays wide, and long fields such as a reply's content have
  room.
- **Alternatives:** fields directly on the nodes; a form dialog opened by double-click.

### D-067 — Adding nodes: a searchable list, opened three ways
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** A searchable node list opens at the cursor on a right-click on the canvas,
  from a visible "+" button for beginners, and when a wire is dropped on empty canvas,
  where it shows only nodes that fit that pin. It is one implementation, as in Unreal
  Blueprints and ComfyUI.
- **Alternatives:** a palette panel to drag from; both.

### D-068 — Autosave
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** Every change is saved by itself after a short pause, and undo (Ctrl+Z)
  works inside the app. The user still makes git commits.
- **Alternatives:** explicit Ctrl+S with dirty markers; autosave that can be switched off
  in the settings (Phase 5).

### D-069 — New projects use djs-rs 0.1.0-alpha.2
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** New projects pin `=0.1.0-alpha.2` (`rustbot_core::DJS_RS_VERSION`). This
  release fixed [djs-rs#3](https://github.com/kotoanidev/djs-rs/issues/3) (HTTP
  interactions, wasm32). Existing projects keep the version in their `project.toml` until
  the user changes it; an "update djs-rs" action comes later. The generated `/ping` bot
  builds on alpha.2 unchanged, and its breaking change (the gateway behind the `gateway`
  feature) does not touch bots with default features (C-002).
- **Alternatives:** also bump existing projects when they are opened; stay on alpha.1
  until the Workers phase.

### D-070 — Headless UI tests with gpui-kit's `test-support`
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** `rustbot-creator` enables gpui-kit's `test-support` feature in its
  dev-dependencies only. Tests render the real views in a hidden window and simulate
  clicks and keys, so the canvas, the forms and Run are checked in CI. The extra crates it
  pulls never reach the app.
- **Alternatives:** unit tests of the logic only, with manual checks in the window.

### D-071 — Run/Stop in the status bar
- **Date:** 2026-11-22 · **Decided by:** Owner
- **Decision:** "▶ Run" / "■ Stop" sits on the left of the status bar, next to the bot's
  state. It is always visible and takes no room.
- **Alternatives:** a toolbar above the editor; a button in a custom title bar.

### D-072 — The bot detects that it is not on the test server
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Context:** the owner's first live run failed with 403: Discord refuses to register
  commands in a server the bot is not on (`50001 Missing Access`), and the raw error did
  not say what to do.
- **Decision:** on start, the generated bot checks the server list Discord sends with
  Ready. If the test server is not on it, the bot does not try to register its commands.
  It prints a plain message to the Logs, in English like the rest of the bot's output,
  with an invite link that has the `bot` and `applications.commands` scopes and the server
  preselected.
- **Alternatives:** an "Invite the bot" button in the bot settings, which needs the
  application ID; both; only instructions.

### D-073 — Phase 3 starts with the `/ban` example of D-014
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The first nodes of the catalog make the D-014 example work end to end:
  - **Command options:** user, text, number, channel, role.
  - **Condition:** yes/no branches, e.g. "has permission?" or a comparison.
  - **Moderation:** ban, kick, timeout, roles.
  - **Messages:** send to a channel, a reply only the author sees, an embed.

  This crosses every category: trigger, logic and actions.
- **Alternatives:** a welcome bot (events first); buttons and menus; a little of
  everything.

### D-074 — Nodes take values from form fields with a variable picker
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A value such as "which user to ban" is a form field on the node. The field
  offers the variables that fit its type, such as `{option.target}` or `{user}`, in the
  spirit of D-053. No extra wires are needed. The data pins of D-052 stay in the model,
  unused by the easy mode for now.
- **Alternatives:** data pins wired by cables; both (a field, or a connected data pin).

### D-075 — A small console step opens Phase 3
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Before the new nodes, the Logs panel gets:
  - selecting and copying text;
  - level colours (ERROR red, WARN yellow);
  - a "Clear" button;
  - build lines told apart from the bot's lines.

  A full log viewer can come later.
- **Alternatives:** a full log viewer with Phase 7 (hosting on the PC); both.

### D-076 — Command options are a list in the command's form
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The slash command's properties have an "Options" list with "+ Add
  option". Each option has a name, a type (text, number, yes/no, user, channel, role), a
  description and "required". An option becomes the variable `{option.<name>}`, and the
  graph stays uncluttered.
- **Alternatives:** a small node per option, attached to the command.

### D-077 — One node per condition, with "yes" and "no" outputs
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Conditions are separate node types in the node list: "Has permission?",
  "Has role?" and "Compare". Each has a "run" input and two flow outputs, "yes" and "no".
  They are easy to find with search, and their forms stay simple.
- **Alternatives:** one "If" node whose form changes with the kind of condition.

### D-078 — The variable picker: a list for typed fields, {x} for text
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Fields of type user, channel or role are drop-down lists of the variables
  that fit, e.g. "Option: target" or "Command author". Text fields have an {x} button that
  inserts the chosen variable at the cursor.
- **Alternatives:** suggestions after typing `{`; both.

### D-079 — The first embed is basic
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Title, description, colour, image and footer, each taking variables. More
  fields come with the full catalog.
- **Alternatives:** full (fields, author, thumbnail, title link, timestamp).

### D-080 — A role field also takes a role ID
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A role field's list holds the role variables and, last, "Role with ID…".
  That one takes an ID copied from Discord (developer mode → right-click the role → Copy
  ID). It works offline, and the ID survives renaming the role.
- **Alternatives:** variables only (no fixed role for now); the app fetches the test
  server's roles with the bot token (the app itself would talk to Discord, D-060).

### D-081 — "Compare" ignores letter case
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** For "equals" and "contains", "Spam", "SPAM" and "spam" are the same.
  Numbers are compared as numbers.
- **Alternatives:** exact comparison; a "match case" switch on the node.

### D-082 — A moderation action that fails continues at "error"
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Ban", "Kick", "Timeout", "Add role" and "Remove role" have two outputs:
  "then", when the action worked, and "error", when it failed. It can fail when the bot
  lacks the permission, the target's role is above the bot's, or the command came from a
  DM. Wiring "error" lets the bot answer, e.g. "I can't do that". If "error" is not
  wired, the failure goes to Logs and the rest of the command does not run.
- **Alternatives:** the command stops, and Discord shows "The application did not
  respond"; an automatic reply only the author sees.

### D-083 — "Ban" can delete recent messages
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Ban" has a field "Delete messages from the last" with the choices "don't
  delete", 1 hour, 24 hours and 7 days. "Don't delete" is the default.
- **Alternatives:** a ban never deletes messages.

### D-084 — A timeout's length is minutes, as a number or a variable
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Timeout" has a field "Minutes" that takes a number or a variable, e.g.
  `{option.minutes}`, so a `/timeout` command can ask for the length. Discord allows at
  most 28 days (40 320 minutes). Problems flags a larger number that is typed in, and one
  from a variable takes the "error" output (D-082).
- **Alternatives:** a fixed list (1 minute, 5 minutes, 10 minutes, 1 hour, 1 day, 1 week).

### D-085 — Moderation commands are gated by Discord and warned about
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A command with a moderation action gets Discord's default member
  permissions for it, e.g. "Ban members" for "Ban". Members without that permission do not
  see the command, though a server admin can change this under Integrations. Problems also
  warns when an action is not behind "Has permission?" for the command author. The warning
  does not block Run.
- **Alternatives:** only the Discord gate; only the warning; a "Who can use it" field on
  the command, set to "everyone" by default.

### D-086 — "Only the author sees it" is a switch on "Reply"
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Reply" gets a checkbox "Only the command author sees it" (an ephemeral
  reply). It is off by default.
- **Alternatives:** a separate "Reply privately" node.

### D-087 — An embed is a section of the message form
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Reply" and "Send to a channel" have a collapsible "Embed" section with
  the D-079 fields. The embed is sent when its title or description is not empty, and the
  message text may then be empty.
- **Alternatives:** an "Embed" node whose data output wires into the message.

### D-088 — A channel field also takes a channel ID
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Like roles (D-080), a channel field lists the channel variables and, last,
  "Channel with ID…". That lets moderation logs go to a fixed channel, for example.
- **Alternatives:** variables only.

### D-089 — Problems warns when a command may not reply
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Discord needs an answer to a command within 3 seconds, or it shows "The
  application did not respond". Problems warns, without blocking Run (D-085), when a path
  through a command can end without "Reply".
- **Alternatives:** the bot sends a private "✅" itself; nothing.

### D-090 — Problems are shown on the graph next
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The next Phase 3 item is showing problems on the graph. A node with a
  problem gets a red border, and one with a warning a yellow one. Clicking a problem in
  the Problems panel selects its node and shows its form. The full node catalog comes
  after this.
- **Alternatives:** events first; buttons and menus first; bot templates first.

### D-091 — The catalog starts with events
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The first part of the full node catalog is events: graphs in
  `graphs/events/` started by an event, not a command. The first events are: a member
  joined, a member left, a new message, the bot is ready, and a reaction added or removed.
  The app explains the privileged intents that some of them need (Server Members,
  Message Content), which are switched on in the Discord Developer Portal.
- **Alternatives:** buttons and menus; more command actions; bot templates.

### D-092 — New graphs come from "+" in the project tree
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Commands" and "Events" in the project tree each have a "+" button. A new
  command asks for its name, e.g. `ban`. A new event offers the list of events, and its
  file is named after the event, e.g. `member_join`. A graph is deleted by right-clicking
  it, choosing "Delete" and confirming.
- **Alternatives:** a right-click menu on the sections; a "New…" button in the panel's
  toolbar.

### D-093 — "New message" skips bots unless asked
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The "New message" trigger has a checkbox "Also messages from bots", off by
  default. The bot's own messages are always skipped, so it cannot loop by answering
  itself.
- **Alternatives:** always skip bots.

### D-094 — In a message event, "Reply" answers that message
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** In a "New message" graph, "Reply" sends a Discord reply to that message.
  In other events Problems says to use "Send to a channel" instead. A new "Delete message"
  node deletes the message, for automatic moderation.
- **Alternatives:** "Reply" only in commands, with "Send to a channel" in events.

### D-095 — Privileged intents are explained in the form and in Logs
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** An event that needs a privileged intent (Server Members for members
  joining or leaving, Message Content for a message's text) shows a note in its form. The
  note says to switch the intent on in the Developer Portal under Bot, with a link. If
  Discord refuses the intents, Logs show a plain message with the link (as in D-072).
- **Alternatives:** a warning in Problems, which stays even once the intent is on; only
  Logs.

### D-096 — Buttons and menus come next in the catalog
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After the events, the catalog continues with buttons and select menus
  under messages.
- **Alternatives:** more actions (edit or pin a message, nicknames, channels); bot
  templates; waiting for the owner's live test first.

### D-097 — A click continues the same graph, in one of two modes
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** What a button or menu does is wired from the message node's outputs, in
  the same graph. Two modes:
  - **Always works** (the default): the click is routed by djs-rs (`client.component`),
    so buttons keep working after the bot restarts. After the click, only the clicker,
    the channel and the server are known; earlier variables are a problem there.
  - **Wait for a click:** a "Wait for a click (minutes)" field makes the bot wait for
    the click in the same handler (`await_component`). Every earlier variable stays
    usable, which suits confirmations (`/ban` → "Sure?" → Yes → Ban). An output "time
    ran out" follows when nobody clicks in time. These buttons stop working after the
    time or a restart.
- **Alternatives:** only one of the two modes; a separate "Button clicked" graph linked by
  the button's ID.

### D-098 — Buttons are a section of the message form
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Reply" and "Send to a channel" get a folding "Buttons" section, like
  "Embed" (D-087). It holds up to 5 buttons, each with a label and a colour, or a link.
  Each button other than a link adds an output "clicked: <label>" to the node.
- **Alternatives:** a separate "Button" node wired to the message.

### D-099 — A select menu has its own options, one output each
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A message can carry a select menu with options the user types in. One
  option is picked at a time, and each option has its own output (e.g. "Red" → Add
  role).
- **Alternatives:** one "picked" output with a `{choice}` variable and several picks;
  Discord's user, role and channel menus as well (later).

### D-100 — Anyone can click, unless "only the command author" is ticked
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** By default anyone can click a button or use a menu (verification, role
  menus). A checkbox "Only the command author can click" limits it, for confirmations;
  others get a private reply saying the button is not theirs.
- **Alternatives:** always anyone, with a manual "Compare" on the user's ID.

### D-101 — More actions come next in the catalog
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After buttons and menus, the catalog continues with more actions.
- **Alternatives:** modals; the bot's memory (lasting variables); bot templates.

### D-102 — The actions of this round
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:**
  - "Send a DM" to a user, with the same message form as "Send to a channel" (embed,
    buttons, menu).
  - "Add a reaction", "Pin" and "Unpin".
  - "Edit message": new text and embed for a message the bot sent.
  - "Change nickname", a moderation action needing "Manage nicknames", and "Wait", which
    waits some seconds and goes on.
- **Alternatives:** any subset of these.

### D-103 — Message actions work on the event's message or the last one sent
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Add a reaction", "Pin", "Unpin" and "Edit message" pick their message
  from a list: "The event's message" ("New message", reactions) or "Last sent by the
  bot" in this run of the graph.
- **Alternatives:** picking an earlier message node of the graph; also a message by its
  ID and channel.

### D-104 — The bot's memory comes next in the catalog
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After the actions of D-102, the catalog continues with the bot's memory:
  variables that last across runs and restarts.
- **Alternatives:** modals; bot templates; a pause for the owner's live test.

### D-105 — Memory is a JSON file in the bot's folder
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The running bot keeps its memory in one `data.json` in its folder, held in
  memory and written atomically after each change. The generated bot gets `serde_json`
  as a direct dependency, which djs-rs already brings. Hosting without a disk (e.g.
  Cloudflare) will need another store later.
- **Alternatives:** the embedded database redb; SQLite through rusqlite.

### D-106 — Memory variables are declared in a "Memory" list
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The project tree gets a "Memory" branch with "+". Each variable has a name,
  a type (number or text), a scope and a starting value, kept in `project.toml`. Nodes
  pick a variable from a list, so a typo cannot create a new one.
- **Alternatives:** a variable comes into being when a node first names it.

### D-107 — Four scopes
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A memory variable is global (one for the bot), per server (e.g. a log
  channel), per user (e.g. a balance) or per user on a server (e.g. warnings, XP).
- **Alternatives:** only global and per user on a server, for now.

### D-108 — "Set", "Change by" and "Reset", read as `{memory.name}`
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Three nodes: "Set" (a value or a template), "Change by" (add or subtract a
  number, e.g. one more warning) and "Reset" (back to the starting value). Templates and
  "Compare" read a variable as `{memory.name}`.
- **Alternatives:** also a "Ranking" node: the top 10 users by a number variable.

### D-109 — Memory variables are made in the node
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** This replaces the "+" and the separate form of D-106, which the owner found
  bad and unused.
  - A memory node's "Variable" list ends with "New variable…", which asks for a name.
    Enter makes the variable and picks it.
  - The type, scope and starting value of the picked variable are edited in that node's
    form, and the change applies to every node that uses it.
  - The tree's "Memory" branch lists the variables, each with the nodes that use it, and
    clicking a node opens it there.
  - Right-clicking a variable renames it, which also fixes every node and template that
    uses it, or deletes it.
- **Alternatives:**
  - a "Memory" panel in the dock with a table of the variables;
  - removing memory from the app until a better design.

### D-110 — Modals come next in the catalog
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After the bot's memory, the catalog continues with modals: a pop-up form
  that a command or a click opens.
- **Alternatives:** bot templates; the rest of the catalog (channels, threads, roles,
  "Ranking"); phase 4, the advanced mode.

### D-111 — A modal is waited for in the same graph
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A "Show form" node waits for the form to be sent, up to 15 minutes. The flow
  then goes on with the typed values and every variable of the run. A "timeout" output
  runs if nothing was sent in time; Discord does not report a closed form.
- **Alternatives:** a form that always works, handled on its own like the clicks of D-097;
  both, switched in the node.

### D-112 — Modals have text fields only
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A form has 1–5 text fields, each short (one line) or long (a paragraph),
  with a label, "required", a hint and a minimum and maximum length.
- **Alternatives:** also radio groups, checkboxes and menus; all of that and file uploads.

### D-113 — A form opens after a command or a click
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Show form" may follow a slash command or a click of a button or menu,
  before the bot answers it in any way: Discord allows a form only as the first answer.
  Validation checks the order.
- **Alternatives:** only after a command.

### D-114 — Typed values are read as `{field.<name>}`
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Each field has a name, with the rules of a command option's name, and a
  label that users see. After the form is sent, a field's value is `{field.<name>}`.
- **Alternatives:** numbered fields, `{field.1}`.

### D-115 — Bot templates come next, chosen when a project is made
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After forms, phase 3 continues with bot templates. "New project" shows the
  templates as cards with a description, "Empty" (with `/ping`) among them, and then the
  folder dialog.
- **Alternatives:**
  - for the timing: the rest of the catalog first; phase 4;
  - for the choice: also "Add from template" in the project tree; only that.

### D-116 — Four templates to start
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:**
  - "Moderation with warnings": `/ban`, `/kick` and `/timeout`, each checking the
    permission, and `/warn`, which counts warnings in memory and shows the count.
  - "Welcome": a message in a chosen channel when someone joins or leaves, and a welcome
    DM.
  - "Roles from a menu": `/roles` sends a message with a select menu, and picking an
    option gives or takes a role; the clicks always work.
  - "Reports by form": `/report` opens a form and sends the report to the moderators'
    channel, answering privately.
- **Alternatives:** levels with XP for messages.

### D-117 — Channels and roles a template needs are left empty
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A template leaves the fields for the user's channels and roles empty. The
  Problems panel lists them as empty fields, and a click opens the node to fill in the ID.
- **Alternatives:** a short wizard asking for the IDs when the project is made.

### D-118 — Templates speak the app's language
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** A template's bot texts (replies, command and option descriptions, labels)
  are in Polish when the app is in Polish, else in English. They live in the Fluent
  files with the UI text (D-024). Command and option names stay English, e.g. `/ban`.
- **Alternatives:** always English; a language switch on the template's card.

### D-119 — The rest of the catalog: channels, threads, roles, a ranking
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Phase 3 closes with four groups of nodes:
  - "Create channel" (a text channel, in a category if chosen) and "Delete channel";
  - "Create thread" (from the event's or the last message, or in a channel) and "Add to
    thread";
  - "Create role" (name, colour) and "Delete role";
  - "Ranking" (the top users by a number variable of memory), with a "Levels" template:
    XP for messages, `/level` and `/top`.
- **Alternatives:** phase 4, the advanced mode; phase 5, themes and the first run; a
  pause for the owner's live test.

### D-120 — What a node creates is a variable after it
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After "Create channel", "Create thread" or "Create role", the rest of the
  run knows what was created: `{created_channel.mention}` and the like in templates, and
  "Created channel" in the channel, thread and role pickers. A ticket can be created and
  written to at once.
- **Alternatives:** nodes that only create; a later node needs the ID typed in.

### D-121 — A new channel is visible as its category, or private
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** "Create channel" has a choice: "As the category or server" keeps
  Discord's permissions. "Private" lets only a chosen user, a chosen role (e.g. the
  moderators) and the bot see it, which is enough for tickets.
- **Alternatives:** always as the category; privacy only by a category set up on
  Discord.

### D-122 — "Ranking" gives its list as text
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After "Ranking", `{ranking}` holds ready lines such as "1. @who — 120":
  the top 1–25, with mentions that notify nobody. It goes into any message or embed.
- **Alternatives:** a node that replies with a ready embed itself.

### D-123 — The phase order follows the incubation timeline (amends D-035)
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** After phase 3, the app ships to users before the advanced mode, as the
  incubation application promises an MVP in about 6 months. The order is:
  1. 5 first run + themes;
  2. 6 export;
  3. 7 hosting on the PC;
  4. a public Linux release (RPM on Copr and .deb);
  5. Windows;
  6. a pilot of RustBot Cloud;
  7. 4 advanced mode;
  8. 8 GitHub.

  The phases keep their numbers as names. Cloudflare Containers (phase 9) was not placed
  by the proposal and stays after GitHub, as before. So the first public release (D-033)
  no longer waits for the advanced mode, GitHub and Cloudflare: they come in later
  releases.
- **Alternatives:** keep D-035 (the advanced mode next).

### D-124 — Windows right after the public Linux release (amends D-009)
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Windows comes right after the public release on Fedora and Ubuntu, before
  the RustBot Cloud pilot and the advanced mode (months 4–6 of the timeline). Fedora stays
  the priority platform and the test environment.
- **Alternatives:** D-009 unchanged: Windows after everything on Linux.

### D-125 — An account only inside RustBot Cloud (amends D-060)
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The app stays 100% usable with no account. An account exists only inside
  the optional RustBot Cloud feature, which the user starts, the same way GitHub and
  Cloudflare sign-ins work. The app still has no telemetry. Product metrics (sign-ups,
  deploys, subscriptions, churn) come only from the Cloud service's own side.
- **Alternatives:** D-060 unchanged until the Cloud pilot.

### D-126 — The business notes stay out of the public repository
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** `docs/BUSINESS.md`, the product direction with prices, forecasts and the
  incubation application, is kept only on the owner's machine. It is listed in
  `.git/info/exclude`, so it is never committed. Sessions on that machine read it.
- **Alternatives:** commit it as it is; commit a shortened version without prices,
  forecasts and the application.

### D-127 — Themes in gpui-component's JSON format (details D-034)
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Themes use the JSON theme-set format of gpui-component, which gpui-kit is
  built on. The app ships a dark and a light theme and can follow the system. The user's
  own themes are loaded from `~/.config/rustbot-creator/themes` as soon as they change, so
  gpui-component's existing themes work unchanged.
- **Alternatives:** the app's own JSON schema, translated into gpui-kit's colours.

### D-128 — A first-run wizard on the first start
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** The first start opens a wizard with these steps:
  1. language and theme;
  2. installing Rust and gcc, with consent (D-017, D-039);
  3. the bot in the Discord Developer Portal (D-129);
  4. a first project from a template.

  Each step can be skipped, and the wizard can be opened again from Settings.
- **Alternatives:** a wizard when the first project is made; no wizard, with only a
  Developer Portal guide in the bot settings.
- **Amended by D-131:** the Developer Portal step comes after the first project is made.

### D-129 — A Developer Portal guide whose steps are checked
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** Each step has a short text and a button that opens the right page of the
  portal. The app checks the token by asking Discord who the bot is, makes the invite
  link with the permissions the bot needs, and checks that the bot is on the test server.
  There are no screenshots of Discord.
- **Alternatives:** text and links only, with no checks; the same with pictures of the
  portal, which need updating whenever Discord changes it.

### D-130 — Settings as an editor tab, in `settings.toml`
- **Date:** 2026-11-23 · **Decided by:** Owner
- **Decision:** As in VS Code, Settings open as a tab in the editor and are saved in
  `~/.config/rustbot-creator/settings.toml`. The first settings are:
  - language;
  - theme;
  - font size;
  - the toolchain: its state, its disk use, and installing it again;
  - opening the first-run wizard again.
- **Alternatives:** a separate dialog with tabs, using the same file.

### D-131 — The Developer Portal step comes after the first project (amends D-128)
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The wizard's order is: look → tools → a template and its folder →
  Discord. The token goes straight into that project's keyring entry (D-020, C-006). The
  invite link has exactly the permissions its nodes need, and the guide checks the
  privileged intents the project needs.
- **Alternatives:** Discord before the project, with the token kept in memory until a
  project is made (and lost on "Later"); Discord before the project, with the token kept
  in the keyring as a default for new projects.

### D-132 — The test server is picked from the bot's servers
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** After the invite, the app asks Discord which servers the bot is on and
  lists them to choose the test server from. Typing the server's ID stays as the other
  way.
- **Alternatives:** typing the ID only, as before.

### D-133 — The Developer Portal guide is also in the bot settings
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** "Connect to Discord…" in the bot settings (Properties with no node
  selected) opens the same guide for any project, including ones made later.
- **Alternatives:** the guide only in the wizard.

### D-134 — The source export is a standalone Cargo project in a folder
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Export writes the bot as a standalone Rust project to a folder the user
  picks: the generated code (and the user's own code once D-015's custom code node
  exists), a README on building and running it, `.env.example` and the license file.
  No new dependency.
- **Alternatives:** a `.zip` archive (a new dependency); a `.tar.gz` made with the
  system's `tar` (awkward on Windows).

### D-135 — The ready build is the program, `.env.example` and a README
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The ready build is a folder with the bot's program built in release mode
  for this system, `.env.example` (the token, and no test server, so the commands are
  global, D-055) and a short README, plus the license file.
- **Alternatives:** also an example systemd `.service` file for a Linux server; running
  on the PC comes in phase 7 anyway.

### D-136 — The bot's license is picked in the bot settings from a short list
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The bot settings offer: none (the default), MIT, Apache-2.0,
  MIT OR Apache-2.0, MIT-0 and GPL-3.0. The export adds the full license text, which the
  app ships.
- **Alternatives:** asking when a project is made; any SPDX expression in a text field.

### D-137 — Export is a status bar button
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** "Export…" next to Run asks whether to export the source code or a ready
  build, then for the folder. Its progress goes to the Logs panel, like a build.
- **Alternatives:** an "Export" item in the project tree's context menu.

### D-138 — The hosted bot gets its token from the keyring through the app's launcher
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The `systemd --user` service of a hosted bot (D-022) runs
  `rustbot-creator --host <project id>` without a window. This launcher reads the token
  from the keyring and starts the bot, so the token never reaches the disk (D-020,
  D-056). Windows will do the same through Credential Manager. It needs a logged-in
  session, which is when the keyring is unlocked.
- **Alternatives:** the token encrypted with `systemd-creds --user` (systemd 256+, so not
  Ubuntu 24.04, and something else on Windows); a `.env` file with mode 0600 (the token
  on disk).

### D-139 — A hosted bot starts at login
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The hosted bot starts with the user's session and keeps running when the
  app is closed. It stops when the user logs out.
- **Alternatives:** from boot with `loginctl enable-linger`, which would need the token
  outside the keyring.

### D-140 — The hosted bot is a snapshot, changed only by "Update"
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** "Host on this PC" builds the bot in release mode and copies it into the
  app's data folder. Changes to the graphs reach the hosted bot only through "Update".
  The app shows when the hosted version is older than the graphs.
- **Alternatives:** every successful Run also replaces the hosted bot.

### D-141 — Run pauses the hosted bot while testing
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Two copies with one token would answer twice, so Run stops the hosted
  bot's service, and Stop starts it again. The status bar shows that the hosted bot is
  paused.
- **Alternatives:** Run refused while the bot is hosted; both copies allowed, with a
  warning.

### D-142 — Hosting is on the status bar and in the bot settings
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** "Host…" sits next to Export on the status bar, which also shows the hosted
  bot's state: running, paused, failed or out of date. The bot settings get a "Hosting on
  this PC" section with Update, Stop/Start and Remove.
- **Alternatives:** a separate "Hosting" panel listing the hosted bots of all projects.

### D-143 — Hosted logs come from journald, and the memory is shared
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The service logs to the systemd journal. The app follows it with
  `journalctl --user -u <service> -f` into the Logs panel, including what happened while
  the app was closed. Windows will need a log file. The hosted bot and Run use one
  `data.json` (D-105) in the bot's folder in the app's data. They never run at once
  (D-141).
- **Alternatives:** a rotated log file written by the launcher, the same on Linux and
  Windows; separate memory for the hosted bot.

### D-144 — Copr builds the RPM from a spec in the repository, with network access
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** `rustbot-creator.spec` lives in the repository. Copr builds it from git
  with internet access switched on, so `cargo build --release --locked` fetches the
  crates from crates.io at the versions in `Cargo.lock`. The owner creates the Copr
  project.
- **Alternatives:** vendored sources in the SRPM (offline, but hundreds of MB each
  release); no Copr, with an RPM built in GitHub Actions attached to the release (no
  updates through dnf).

### D-145 — The .deb is on GitHub Releases and in a signed apt repository
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** CI builds the .deb on Ubuntu 24.04 and attaches it to the GitHub release.
  It also adds it to a signed apt repository on GitHub Pages, so updates come through
  apt (D-025). The owner creates the GPG key and adds it as a repository secret.
- **Alternatives:** only the .deb on GitHub Releases, updated by hand; a Launchpad PPA
  (no network in its builds, and Ubuntu's Rust is too old).

### D-146 — Release 1 supports Fedora 43–44 and Ubuntu 24.04 and 26.04 on x86_64
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** These are the supported releases. One build made on Ubuntu 24.04 also
  runs on 26.04. Only x86_64, the tested architecture.
- **Alternatives:** aarch64 too, untested on real hardware; only Fedora 44 and
  Ubuntu 26.04.
- **Amended by D-231:** openSUSE Tumbleweed and Leap 16.0, Debian 13, Arch through the AUR,
  and a tarball for glibc 2.35 or later are supported too.

### D-147 — The app ID is `io.github.kotoanidev.RustBotCreator`, with a temporary icon
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The desktop file, the AppStream metainfo and the icon use this ID, based
  on GitHub, with no domain needed. Claude draws a simple SVG icon for now, to be replaced
  by the final one.
- **Alternatives:** the owner provides the icon first; an ID from the owner's own domain.

### D-148 — Packages recommend the C compiler
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The RPM has `Recommends: gcc`, and the .deb `Recommends: gcc, libc6-dev`.
  dnf and apt install them by default, so the app's consent dialog (D-039) is usually
  not needed. It stays for systems that skip recommended packages.
- **Alternatives:** a hard dependency; none, as before.

### D-149 — A `vX.Y.Z` tag releases everything, starting with 0.1.0
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Pushing a tag such as `v0.1.0` starts a workflow. It builds the .deb,
  creates the GitHub release with pre-alpha notes, and updates the apt repository. Copr
  rebuilds the RPM through its webhook for tags. The first version is 0.1.0.
- **Alternatives:** releases started by hand through `workflow_dispatch`, with Copr
  builds started by hand.

### D-150 — 0.1.0 is published only after the owner's live tests
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Claude prepares and checks everything: the spec, the packages, the
  workflow, the apt repository and the icon. No tag is pushed. The owner publishes once
  phases 3–7 have been tested live and they agree.
- **Alternatives:** publishing as soon as the packages build and pass the checks.

### D-151 — Windows bots build with MSVC, and Build Tools are installed with consent
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** On Windows, bots build for `x86_64-pc-windows-msvc`, the standard Rust
  target that rustup recommends. When the Visual Studio Build Tools are missing, the app
  installs them through winget, after asking and behind Windows' administrator prompt
  (2–5 GB). Their license is free for individuals, open source and small teams (the
  Visual Studio Community terms); companies need a Visual Studio license.
- **Alternatives:** a private llvm-mingw (about 200 MB, no administrator, no Microsoft
  license), whose younger `windows-gnullvm` target could fail to build ring, zstd or
  djs-rs; trying gnullvm in CI first and falling back to MSVC.

### D-152 — Windows gets a per-user Inno Setup installer and winget
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** An Inno Setup installer that needs no administrator installs the app
  into `%LOCALAPPDATA%`. It is attached to the GitHub release, with a winget manifest, so
  updates come through `winget upgrade`, in the spirit of D-025.
- **Alternatives:** a WiX MSI with winget (awkward per user, usually needs an
  administrator); only a portable .zip.

### D-153 — Windows builds are unsigned in pre-alpha, then signed through SignPath
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The first Windows releases are not code-signed. The README explains
  SmartScreen's warning. Later the owner applies to the SignPath Foundation, which signs
  open-source projects for free in CI.
- **Alternatives:** a certificate from the start, e.g. Azure Trusted Signing (about
  USD 10 a month) or an OV certificate, which need an identity or company check.

### D-154 — Windows is tested in CI and live by the owner
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** GitHub Actions on `windows-latest` runs the quality gate, the headless
  UI tests and the template bots' builds. The owner tests the interface live on real
  Windows or in a virtual machine.
- **Alternatives:** also a Windows virtual machine on the owner's Fedora, with Claude's
  checklists; CI only.

### D-155 — The Windows program's icon is embedded with `winresource`
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** `winresource` 0.1 is a build dependency of the app, only when building on
  Windows and without its default features. The app's build script embeds the icon and
  the file's name and version in `rustbot-creator.exe`, with the `rc.exe` of the Build
  Tools. Nothing changes on Linux.
- **Alternatives:** `embed-resource` with an own `.rc` file; no icon until signing.

### D-156 — Phase 12, the RustBot Cloud pilot, comes next
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** After phase 11, which waits for the owner's tests on real Windows, work
  moves to phase 12, as D-123 orders it. Its architecture is decided first, then the
  app's side: "Publish", the sign-in that exists only inside Cloud (D-125), and the
  hosted bot's state and logs.
- **Alternatives:** phase 4, the advanced mode, first; the name and trademark check first.

### D-157 — RustBot Cloud's service lives in a separate private repository
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The service is the backend, the accounts and the deployment of bots. Its
  code lives in a separate private repository, e.g. `kotoanidev/rustbot-cloud`, which
  the owner creates, or Claude after the owner's consent. This public repository holds
  only the app's client and the API it speaks, documented here.
- **Alternatives:** new crates in this public repository; a separate public repository
  under a copyleft licence such as AGPL.

### D-158 — The pilot runs on a rented VPS, by invitation and without payments
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The pilot runs on a rented Linux server. Each bot is an isolated process
  with limits on memory, CPU and files, as in local hosting plus a sandbox. Testers join
  by invitation. Payments and VAT invoicing (KSeF) come only after the pilot, which
  measures the willingness to pay (the MVP criterion of at least 10%).
- **Alternatives:** a VPS with payments from the start (Stripe or Przelewy24, and VAT
  invoices); Cloudflare Containers, a container per bot, with a lower margin on small
  bots.

### D-159 — "Publish" sends the sources, and Cloud builds them
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** "Publish" sends the project as the source export does: the generated
  crate and the user's own code. The Cloud server builds it for Linux in a sandbox, with
  its own Rust and djs-rs versions. Publishing works the same from Linux and Windows.
- **Alternatives:** the app builds a Linux program and uploads it, which on Windows needs
  cross-compiling, so at first only from Linux.

### D-160 — Cloud accounts sign in with Discord
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** A RustBot Cloud account is a Discord account. The app opens the browser,
  Discord confirms the user to the Cloud server, and the app gets its session from the
  server. The OAuth client secret lives only on the server, and RustBot keeps no
  passwords. The session is kept in the OS keyring (D-020).
- **Alternatives:** an e-mail link; GitHub.

### D-161 — The app sends the bot token to Cloud with consent
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** On the first publish, the app asks for consent, then sends the bot's token
  from the keyring over TLS. Cloud keeps it encrypted, with the key apart from the
  database, and never shows it. The user can replace or delete it. This is the only way
  a token leaves the PC (amends D-020 for Cloud).
- **Alternatives:** the user pastes the token on a Cloud web page, and the app never sends
  it.

### D-162 — The Cloud server is Rust with SQLite, and bots are systemd units
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The server is one Rust program (axum, tokio, SQLite) in the private
  repository (D-157). Each bot is a systemd unit with `DynamicUser`, memory and CPU
  limits, a system call filter and a read-only file system. Builds run in the same
  kind of sandbox.
- **Alternatives:** the same server with rootless Podman containers; PostgreSQL and
  Firecracker microVMs.

### D-163 — The Cloud API of `docs/CLOUD_API.md`
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The app and Cloud speak the HTTP API in `docs/CLOUD_API.md`, version
  `/v1`:
  - a browser sign-in the app polls for, with no local listener;
  - a deploy as JSON with the source files as text, so no archive dependency;
  - logs polled every 2 s;
  - daily `data.json` backups, 7 kept;
  - error codes the app translates.
  Changes to it are decisions too.
- **Alternatives:** logs over a WebSocket, a new dependency; deploys as `tar.gz`, needing
  `tar` and `flate2`.

### D-164 — Claude creates the private `kotoanidev/rustbot-cloud`
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Claude creates the private repository `kotoanidev/rustbot-cloud` with
  `gh` and builds the server there. It works the same way as here: on `main`, a commit
  and a push after each unit of work, English, and decisions asked of the owner.
- **Alternatives:** the owner creates it; until then, only the app's side, tested against
  a test server.

### D-165 — Pilot limits: 1 bot, 64 MB, 2 MB of sources per tester
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** In the free pilot, each tester has 1 bot with at most 64 MB of memory and
  2 MB of sources, like the future Start plan. The limits are in the server's
  configuration.
- **Alternatives:** 3 bots, 128 MB and 5 MB; 5 bots, 128 MB and 5 MB.

### D-166 — The Cloud server's dependency set
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Approved as a set for `kotoanidev/rustbot-cloud`:
  - `axum` 0.8 and `tokio` 1 (D-162);
  - `rusqlite` 0.43 with `bundled`, so SQLite is built into the program; it is called
    through `spawn_blocking`;
  - `ureq` 3, for the OAuth exchange with Discord;
  - `chacha20poly1305` 0.11, which encrypts the bot tokens, and `getrandom` 0.4, for
    keys, sessions and nonces;
  - `sha2` 0.11, since the database keeps only hashes of sessions;
  - as in the app: `serde`, `serde_json`, `toml`, `uuid`, `thiserror`, `anyhow`,
    `tracing` and `tracing-subscriber`;
  - dev-only: `tempfile`.
  Any other dependency still needs approval.
- **Alternatives:** `sqlx` and `reqwest` in place of `rusqlite` and `ureq`; approving each
  dependency separately.

### D-167 — Caddy serves Cloud over HTTPS
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** On the VPS, Caddy from the system's repository stands in front of the
  server and gets and renews Let's Encrypt certificates itself. The Rust server listens
  only on localhost and has no TLS code.
- **Alternatives:** nginx and certbot; TLS and ACME in the server itself.

### D-168 — The Cloud server is unprivileged and starts fixed unit templates
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The server runs as an ordinary system user. The sandbox lives in fixed
  systemd unit templates for builds and bots (`rbc-build@`, `rbc-bot@` and the like),
  which root installs once with the setup. A polkit rule lets the server start and stop
  only instances of those templates. A break-in into the server gives neither root nor
  a weaker sandbox.
- **Alternatives:** the server runs as root and creates units with any settings
  (`systemd-run`).

### D-169 — Cloud builds fetch first, then build offline
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** A deploy is built in two sandboxed steps. `cargo fetch` has the network
  but runs no code from the project. `cargo build --offline` has no network, so build
  scripts and macros can neither send nor fetch anything.
- **Alternatives:** one build step with the network.

### D-170 — The real Cloud sandbox is tested in the private repository's CI
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** GitHub Actions on `ubuntu-latest`, which has `sudo`, installs the unit
  templates and the polkit rule. It builds a real bot on djs-rs and starts it in the
  sandbox without a token. This uses the private repository's Actions minutes.
- **Alternatives:** check the sandbox only by hand on the VPS.

### D-171 — Cloud lives in the bot settings and the status bar
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** A "RustBot Cloud" section in the bot settings, next to local hosting, has:
  - signing in and out;
  - "Publish";
  - the state and memory;
  - Start, Stop and Delete;
  - the memory backups.
  The status bar gets a "Publish" button and a state label, as hosting has (D-142).
  Without a Cloud address (`RUSTBOT_CLOUD_URL` until the domain exists, D-163), all of
  it is hidden.
- **Alternatives:** a "Cloud" dock panel; a dialog opened from the status bar.

### D-172 — Cloud logs show in the console
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** While the bot runs in Cloud, the console shows its logs, polled every 2 s
  only while its project is open, as it shows the local hosted bot's journal (D-142).
- **Alternatives:** a separate log list in the Cloud section.

### D-173 — A bot runs in one place at a time
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** Publishing to Cloud asks to remove local hosting, and hosting locally asks
  to remove the bot from Cloud. Run, the test, pauses the Cloud bot and resumes it
  afterwards, as it does for local hosting (D-141).
- **Alternatives:** only a warning, and the user keeps track.

### D-174 — Cloud backups can be restored and downloaded
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The section lists the 7 memory backups with their date and size. "Restore"
  asks for confirmation; Cloud backs up the current memory first. "Download" saves the
  file where the user picks.
- **Alternatives:** restore only.

### D-175 — The user's code joins the bot as a `#[path]` module
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** `generated/src/main.rs` includes the project's `src/lib.rs` as the module
  `user`, through `#[path]`. The bot still builds with plain cargo from the project
  folder (D-040). The source export and Cloud send `src/` with `generated/`, in the same
  layout.
- **Alternatives:** `src/` as its own crate, a path dependency of `generated/`; a copy of
  `src/` inside `generated/`.

### D-176 — The "Custom code" node declares its function's signature
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The node's form names the function and its inputs (text, number, user,
  channel… from the graph's variables), and an optional result that becomes a new
  variable. It has "then" and "error" outputs. "Create function" writes a stub with the
  matching signature into `src/`. The compiler checks the rest, so the app needs no Rust
  parser.
- **Alternatives:** the app reads the functions from `src/`, which needs `syn` or a
  running rust-analyzer.

### D-177 — The code editor highlights with tree-sitter
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The editor is gpui-kit's `Editor`. It highlights Rust and TOML through
  gpui-kit's `tree-sitter-rust` and `tree-sitter-toml` features, which add tree-sitter
  (compiled from C when the app builds).
- **Alternatives:** gpui-kit's `syntect` feature; no highlighting at first.

### D-178 — rust-analyzer talks to the app's own LSP client
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The app has its own JSON-RPC client over stdio, typed with `lsp-types`,
  which gpui-kit already builds, so it adds nothing. It covers diagnostics, completion,
  hover and go to definition. rust-analyzer (D-030) is installed when the user first
  opens a code file, after asking.
- **Alternatives:** no LSP at first, only `cargo check` errors in Problems.

### D-179 — The project goes to GitHub through its REST API
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The app makes each commit itself through GitHub's Git Data API (the files,
  a tree, a commit, then moving the branch) with ureq, which it has already. It needs no
  git on the system and no new dependency, and it works the same on Windows. Sending
  goes one way, from the app to GitHub. This is the `rustbot-github` crate (D-036).
- **Alternatives:** the system's git with a `.git` folder in the project; a git library
  (gix), a large new dependency.

### D-180 — GitHub sign-in asks for the `repo` scope (amended by D-187)
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The device flow (D-021) asks for `repo`: public and private repositories.
  An OAuth App has no narrower scope that reaches private ones. The token is kept in the
  OS keyring (D-020).
- **Alternatives:** `public_repo`, with public repositories only.

### D-181 — Create or pick a repository, and send without overwriting
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** The user creates a new repository or picks one of theirs. "Send" makes a
  commit of the project. If the repository has commits that the app did not send, sending
  refuses and says why, and never overwrites them. Bringing changes from GitHub into the
  project comes later.
- **Alternatives:** also pulling changes, with conflicts to resolve; only new
  repositories.

### D-182 — The link to the repository is the user's, in the app's data
- **Date:** 2026-11-24 · **Decided by:** Owner
- **Decision:** As with the test server (D-065), the repository and the last commit sent
  are kept per project in the app's data folder. A cloned project imposes nothing, and
  the project format does not change.
- **Alternatives:** in `project.toml`, shared with collaborators.

### D-183 — Cloudflare Containers deploys run in GitHub Actions
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** Phase 9 builds on phase 8. A send to GitHub carries a workflow that builds
  the bot on GitHub's Linux runners and deploys it to the user's own Cloudflare account
  with Cloudflare's official tools (wrangler, with its container image build). It works
  from Windows too, and the PC needs neither Docker nor Node.js. It needs the project
  linked to a GitHub repository.
- **Checked when planned (D-013):** it needs the Workers Paid plan. Memory and disk are
  billed while the container runs, and CPU only when used. A container sleeps after
  `sleepAfter` without activity (10 minutes by default), so the Worker must keep it
  awake. It has no runtime limit, but the host may restart it (SIGTERM first). The docs
  name no limits on outbound WebSockets, so that is checked live.
- **Alternatives:** the app builds the image and deploys through Cloudflare's API (not
  documented without Docker, and Linux only); a folder for `npx wrangler deploy` (needs
  Node.js and Docker); leaving phase 9 for later.

### D-184 — The app puts the deploy secrets into GitHub
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The app sets the repository's Actions secrets through GitHub's API: the
  Cloudflare API token and account, and the bot token. GitHub needs each secret sealed
  for the repository's public key (a libsodium sealed box), so this takes a crypto
  dependency (asked separately). The bot token leaves the PC only after the user agrees,
  as with Cloud (D-161).
- **Alternatives:** the user pastes the secrets on GitHub's page, which the app opens.

### D-185 — The deploy files exist only in what is sent
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The workflow, the Dockerfile and the wrangler settings are made at every
  send to GitHub, as `generated/` is from the graphs. The project folder on disk does not
  change, and nobody edits them by hand.
- **Alternatives:** written into the project folder (`.github/workflows/`,
  `deploy/cloudflare/`), visible and editable, which changes the project format.

### D-186 — `crypto_box` seals GitHub secrets
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** `rustbot-github` depends on RustCrypto's `crypto_box` with its `seal`
  feature, for libsodium-compatible sealed boxes (D-184). It is pure Rust, built on the
  audited `curve25519-dalek` and on `xsalsa20poly1305`, and needs no C compiler.
- **Alternatives:** `dryoc`, a less used and unaudited libsodium port; pasting the
  secrets by hand.

### D-187 — GitHub sign-in asks for `repo` and `workflow`
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** This amends D-180. GitHub lets an OAuth token create or change files in
  `.github/workflows/` only with the `workflow` scope, which the deploys of D-183 need. So
  the device flow asks for `repo workflow` at once. `repo` already allows sending any
  code, so the added risk is small. A token connected with `repo` alone is asked to
  connect again when a send carries the workflow.
- **Alternatives:** ask for `workflow` only when Cloudflare deploys are set up, with a
  second sign-in then.

### D-188 — WASM plugins come next
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** With phases 2–10 done in code, the next work is the WASM plugins of
  D-016 and D-034, the ground for the marketplace. They are planned in detail first
  (D-043).
- **Alternatives:** Cloudflare Workers bots; other Linux distributions; a review and
  clean-up round first.

### D-189 — The first plugins add nodes, with no capabilities
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** A plugin adds node types: their pins, fields and English and Polish
  texts. During code generation it returns the Rust code of its nodes. It gets no
  capabilities, so no network and no files: it is a pure function of what the app gives
  it. Panels and integrations come later.
- **Alternatives:** nodes and declared panels; all of D-016 at once, with capability
  grants.

### D-190 — Plugins use the WebAssembly Component Model and WIT
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The plugin interface is a WIT world, as Zed's extensions use. Authors
  build components with `wit-bindgen` in Rust or another language, and the types are
  checked on both sides.
- **Alternatives:** core modules passing JSON through memory; Extism.

### D-191 — A plugin node may add crates.io dependencies to the bot (amended by D-195)
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** A plugin declares the crates its nodes need, from crates.io only and with
  pinned versions. They are shown when the plugin is installed. They go into
  `generated/Cargo.toml` only when the project uses one of its nodes.
- **Alternatives:** no extra dependencies, so nodes only use djs-rs, tokio and
  serde_json.

### D-192 — A plugin is one `.wasm` file, installed from Settings
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** A plugin is a single `.wasm` component that describes its own nodes, so it
  needs no archive format. Settings has "Install from file…", which warns that the
  plugin's code goes into the bots. A marketplace comes later.
- **Alternatives:** an index of plugins in a GitHub repository from the start, which
  needs a decision on signing.

### D-193 — Plugins target `wasm32-wasip2`, and the host gives them WASI with no grants
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** An author builds a plugin with `cargo build --target wasm32-wasip2`, which
  makes a component directly. `rustbot-plugin-host` runs it in wasmtime with
  `wasmtime-wasi` (the same project and version), set up with nothing: no files, no
  network, no environment. That is how D-189's "no capabilities" holds.
- **Alternatives:** `wasm32-unknown-unknown` with `wasm-tools component new`, so the host
  needs no WASI, but authors lose most of std and need one more tool.

### D-194 — A project does not record its plugins
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The project format does not change. The graphs already name a plugin
  node's type, e.g. `example.shout`. When its plugin is not installed, Problems say so
  and name the plugin. A plugin's version is not recorded; a change in its code shows in
  the diff of `generated/`.
- **Alternatives:** a `[plugins]` table in `project.toml` with each plugin's version,
  so Problems could also warn about another installed version.

### D-195 — A plugin's crate version is the lowest it needs, and Cargo.lock pins it
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** This amends D-191. A plugin states a crate's lowest version, e.g.
  `2.3.0`, and the bot asks for it as `fastrand = "2.3.0"`, i.e. at least 2.3.0 and
  below 3. The version actually built is pinned by `generated/Cargo.lock`, which is
  committed and used with `--locked`. Exact pins broke as soon as djs-rs itself needed a
  newer 2.x of the same crate, since Cargo builds one 2.x per bot: the generated bot
  with the example plugin failed on `fastrand =2.3.0` against djs-rs's `^2.5`.
- **Alternatives:** exact pins as D-191 had them, which usually break when djs-rs is
  updated.

### D-196 — A marketplace of plugins and templates comes next
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** After phase 13, the next work is the marketplace of D-016: plugins,
  bot templates and themes installed from within the app. It is planned in detail first
  (D-043).
- **Alternatives:** Cloudflare Workers bots; plugin panels and integrations with
  capability grants; a review and clean-up round.

### D-197 — The first marketplace has free plugins, templates and themes
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The marketplace starts with free community items: plugins, bot templates
  and themes, with no accounts and no payments (D-060). Paid items come later, through
  RustBot Cloud (D-125), the only place an account and a payment may exist.
- **Alternatives:** plugins only; paid items from the start, through Cloud.

### D-198 — The index is a public GitHub repository, reviewed through pull requests
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The marketplace is `kotoanidev/rustbot-marketplace`, whose `index.json`
  lists each item: its kind, id, name, author, version, description, file address and
  SHA-256. An author adds or updates an item with a pull request, which the owner
  reviews. There is no server.
- **Alternatives:** a RustBot Cloud server; any index the user adds.

### D-199 — A downloaded file must have the SHA-256 the index gives
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The app refuses a file whose SHA-256 is not the one in the reviewed
  index, so an author cannot swap a file after the review. It uses `sha2`, already
  approved (D-041). The index is not signed.
- **Alternatives:** also an ed25519 signature of the index with the owner's key.

### D-200 — The app reaches the index only when the marketplace is opened
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** The index is fetched when the user opens the marketplace tab or clicks
  "Refresh", and updates of installed items show there. The app does not connect at
  start (D-060).
- **Alternatives:** also a daily check at start, after consent in the first-run wizard.

### D-201 — A downloadable template is one JSON file
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** A template from the marketplace is one JSON file. It holds its id,
  version, English and Polish Fluent texts, its memory variables, and the graphs of its
  commands and events, as the built-in templates have them (C-028), in one file. It
  needs no new dependency and is easy to review in a pull request.
- **Alternatives:** a zip of a template folder, which needs a new dependency and careful
  unpacking.

### D-202 — The marketplace is its own tab
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** A "Marketplace" tab in the dock's centre, as Settings is, opens from the
  status bar and the welcome screen. It filters plugins, templates and themes, has a
  search, and Install, Update and Remove. Downloaded templates show in "New project",
  and themes in the theme list.
- **Alternatives:** no tab: "From the marketplace…" in Settings and in "New project".

### D-203 — Item files come only from GitHub
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** An item's file must be on GitHub: a release asset of the author's
  repository, or a file in the index repository. The app then talks only to GitHub, and
  authors' own servers never see users' addresses. The SHA-256 of D-199 still applies.
- **Alternatives:** any `https` address.

### D-204 — Claude creates the index repository
- **Date:** 2026-11-29 · **Decided by:** Owner
- **Decision:** Claude creates the public repository `kotoanidev/rustbot-marketplace`
  with `gh`, under `MIT OR Apache-2.0`. It gets a README, a guide for authors,
  `index.json` with the example plugin, and CI that checks every entry's address, size
  and SHA-256 on each pull request.
- **Alternatives:** the owner creates it from files Claude prepares; another name.

### D-205 — A review and clean-up round comes next
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** After phase 14, the code of phases 4, 8, 9, 13 and 14, none of it tried
  live yet, is reviewed for bugs and security: tokens, downloads, plugins. Tests and
  documents are filled in where they are thin, before the next large part.
- **Alternatives:** new bot templates; plugin panels and integrations; Cloudflare
  Workers bots.

### D-206 — Windows: check whether ending the task ends the bot, then fix it
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the owner checks on a real Windows PC whether `schtasks /End` leaves the
  hosted bot, the launcher's child, running (C-051). Only if it does, a job object that
  ends the child with the launcher is added, with `windows-sys` as a Windows-only direct
  dependency.
- **Alternatives:** add the job object now, without checking.
- **Outcome (2026-12-22):** checked on a real Windows 11. It does leave the bot running,
  so the job object is in (C-071).

### D-207 — `sys-locale` reads the system language
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** `sys-locale` 0.3.2, already in the tree through gpui, becomes a direct
  dependency of the app. "Follow the system" uses it, so a Polish Windows starts in
  Polish. `LC_ALL`, `LC_MESSAGES` and `LANG` still come first where they are set.
- **Alternatives:** leave it; Windows users pick Polish by hand.

### D-208 — RustBot Cloud takes text files only, for the pilot
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** publishing keeps refusing a project with a file in `src/` that is not
  text, naming the file (C-040). Binary files wait until someone needs them.
- **Alternatives:** base64 files in the Cloud API, on the app's and the server's side.

### D-209 — New bot templates come next
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** after the review round (D-205), new bot templates, e.g. tickets,
  verification and economy. Which ones, and whether they are free, is asked before they
  are planned.
- **Alternatives:** plugin panels and integrations; Cloudflare Workers bots; wait for
  the owner's live tests.

### D-210 — Four new templates: tickets, verification, economy and suggestions
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** tickets (a button opens a private channel for the author and a staff
  role, and "Close" deletes it), verification (a button or `/verify` gives a role),
  economy (a balance per member, with `/balance`, `/pay`, `/top` and `/give` for admins,
  then `/daily` and `/work`), and suggestions (`/suggest` posts to a channel with 👍 and
  👎).
- **Alternatives:** any subset.

### D-211 — Simple versions are free now; richer ones are kept for a paid shelf
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the four templates are simple and free, to bring users in. Richer
  versions, e.g. an economy with collecting or tickets with transcripts, stay for the
  future paid shelf (`docs/BUSINESS.md`, kept local).
- **Alternatives:** everything free; build them but publish nothing until the paid
  shelf exists.

### D-212 — The new templates are published in the marketplace
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** they are D-201 JSON files in `kotoanidev/rustbot-marketplace`, under
  `items/templates/<id>/<version>/`, listed in its index. The app does not grow, and a
  template can be fixed without an app release.
- **Alternatives:** built into the app next to the six templates of D-115; both.

### D-213 — Two new core nodes: "Random number" and "Cooldown"
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** they come before the economy template, which uses them for `/work` and
  `/daily`. The other three templates do not wait for them.
  - **"Random number":** a whole number in a range, for the nodes after it. Bots that
    use it get `fastrand` as a direct dependency (djs-rs already brings it).
  - **"Cooldown":** "not more often than every X", with the time kept in memory.
- **Alternatives:** economy without them now and the nodes later; no new nodes.

### D-214 — An ergonomics pass on the existing UI comes next
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the UI is unpleasant to use, so it is made easier without a new look: no
  decorative redesign, the same components, colours and theme, with the layout and the
  interactions fixed (D-215–D-217).
- **Alternatives:** plugin panels; Cloudflare Workers bots; waiting for live tests.

### D-215 — The canvas: fit, scroll and zoom, easy adding, the open graph shown
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:**
  - **Fit:** a graph fits the canvas when it opens, and a button or F fits it again.
  - **Scroll and zoom:** the wheel and the touchpad scroll the canvas, Ctrl+wheel zooms,
    and dragging the background still pans.
  - **Adding nodes:** a double click on empty canvas opens the node list there, and the
    corner button reads "+ Node".
  - **The open graph:** the editor's tab is named after it (e.g. "/ban"), and it is
    highlighted in the project tree.
- **Alternatives:** any subset.

### D-216 — Properties on the right, full height (amends D-044)
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the project tree on the left, the graph in the centre, and the
  properties as a right dock of full height, instead of under the tree. The dock can
  still be rearranged. D-044 listed this as its alternative.
- **Alternatives:** properties stay under the tree, with better spacing.

### D-217 — A toolbar, a quieter bottom panel, "Bot" in the tree, recent projects
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:**
  - **Toolbar:** above the editor, with a clear Run/Stop button and the bot's state, and
    Export and Host beside it. They leave the status bar.
  - **Bottom panel:** Logs and Problems start low or closed, and open by themselves on
    Run and when there are problems.
  - **"Bot" in the tree:** the token, the test server and the license are under a
    "Bot" item in the project tree, not the form shown when nothing is selected.
  - **Recent projects:** the welcome screen lists the projects opened last, each opened
    with one click. They are kept in the settings.
- **Alternatives:** any subset.

### D-218 — The wheel zooms the canvas, the touchpad pans it (amends D-215)
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:**
  - A mouse wheel zooms around the pointer, as in the node editors of Unreal, Blender
    and ComfyUI. Ctrl+wheel zooms too.
  - A touchpad is told apart from the wheel: two fingers pan, and a pinch zooms.
- **Alternatives:** the wheel scrolls (Shift+wheel sideways) and Ctrl+wheel zooms, as
  in Figma and VS Code, which is what D-215 did.

### D-219 — Dragging empty canvas pans it
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:**
  - A left drag on empty canvas pans, as before and as in ComfyUI.
  - The middle button and Space+drag pan too.
  - Shift+drag draws a selection box.
- **Alternatives:** a left drag draws a selection box, as in Figma, Unreal and Blender,
  and the middle button, Space+drag or a right drag pan.

### D-220 — Several nodes at once, smoothness, zoom controls, a grid
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:**
  - **Several nodes:**
    - a box and Shift+click select several nodes, which move and are deleted
      together;
    - Ctrl+A selects all;
    - Ctrl+C, Ctrl+V and Ctrl+D copy, paste and duplicate.
  - **Smoothness:**
    - zooming and "Fit" are animated;
    - the canvas scrolls by itself while a node, a wire or a box is dragged to its
      edge.
  - **Zoom controls:**
    - −, the zoom in percent (a click goes back to 100%), + and Fit in a corner;
    - Ctrl+0, Ctrl+= and Ctrl+−;
    - the arrow keys move the view, or the selected nodes.
  - **Grid:** a faint dot grid moves with the view. Nodes snap to it, and Alt turns
    snapping off.
- **Alternatives:** any subset.

### D-221 — A redesign of the look and the function of the whole app
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the look is still not satisfying after D-214 to D-220. Maximum effort goes
  into the look **and** the function of the app, with no "AI slop". Every screen is first
  audited on real renders, and the direction is proposed to the owner as pictures before
  it is built.

### D-222 — Look A: cool graphite with one blue accent
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the app gets the look of mock-up A (D-221):
  - cool graphite greys, with one blue accent for the main action, the selection and
    focus, in a dark and a light version;
  - the canvas is the darkest surface, and nodes stand above it;
  - icons replace text glyphs such as "▶", "+" and "⚙".
  The app ships these two themes and uses them by default. The user's own themes still
  work (D-127).
- **Alternatives:** B, warm graphite with a rust accent; A by default with B as a theme.

### D-223 — The default text size is 13 px
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** the default font size goes from 16 to 13 px, as in JetBrains, VS Code and
  Zed. The setting keeps its range of 12–20 px.
- **Alternatives:** 14 px; keep 16 px.

### D-224 — New functions with the redesign
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:**
  - **Discord preview:** under the form, a message or a command looks as Discord will
    show it, with sample values for its variables.
  - **Content on nodes:** a node shows what it does, such as a reply's text, who is
    banned or a command's options, not only its type.
  - **Search with Ctrl+K:** one field in the toolbar finds commands, events, nodes,
    message texts and the app's own actions.
  - **A "Hosting" menu (amends D-217):** Export, hosting on this PC and Cloud move into
    one menu next to Run. The toolbar also gets the project's name, undo and redo, and
    the save state.
- **Alternatives:** any subset.

### D-225 — Emoji: report the bug, and look for a workaround
- **Date:** 2026-11-30 · **Decided by:** Owner
- **Decision:** emoji are blank on Fedora. Its only emoji font is COLRv1, and gpui's font
  renderer draws only COLRv0 and bitmaps. The bug is reported to `longbridge/gpui-kit`.
  A workaround with a color emoji font in the app is tried, and the owner is asked about
  its size and licence before it is added.
- **Alternatives:** only report it; leave it for later.

### D-226 — Emoji: no workaround (superseded by D-229)
- **Date:** 2026-12-06 · **Decided by:** Owner
- **Decision:** the emoji step of phase 18 is skipped. No emoji font is bundled, and the
  backend is not switched to GPUI Fast for it. The report upstream (gpui-kit#4267)
  stays open, and emoji will work once the fix reaches the backend the app uses.
- **Alternatives:** wait for the gpui-fast release and switch the backend; bundle Twemoji
  Mozilla (1.5 MB, CC-BY 4.0) or Noto Color Emoji (10.7 MB, OFL).

### D-227 — Simpler nodes at a low zoom
- **Date:** 2026-12-06 · **Decided by:** Owner
- **Decision:** when the graph is zoomed far out, nodes draw less than their full content,
  done as well as it can be. Text that would be too small to read is left out, so a
  large graph stays smooth with every node on screen.
- **Alternatives:** keep drawing everything.

### D-228 — "Zmień w pamięci" stays
- **Date:** 2026-12-06 · **Decided by:** Owner
- **Decision:** the Polish name of the memory change node stays "Zmień w pamięci" (C-061).
- **Alternatives:** the old name.


### D-229 — Emoji: our own workaround
- **Date:** 2026-12-06 · **Decided by:** Owner (replaces D-226)
- **Decision:** checked first: on 2026-12-06 gpui-kit#4267 is open, and no release of
  gpui-fast (0.1.20), gpui-pre (0.3.15) or gpui-kit (0.12.0) has the fix. So the app
  works around it on its own. gpui's SVG renderer (usvg and resvg 0.45, with the system
  fonts) draws COLRv1 emoji in colour, which a test in a separate crate confirmed. The
  app's own texts draw each emoji as a small SVG image of that emoji, in the system emoji
  font. No dependency is added. Text inputs belong to gpui-kit, and their emoji stay
  blank until the fix is released.
- **Alternatives:** wait for the release; bundle an emoji font.

### D-230 — New, vivid colours
- **Date:** 2026-12-06 · **Decided by:** Owner
- **Decision:** the colours look washed out, "as if through a fog". The themes get a
  new, vivid palette with more contrast and saturation: clear text, strong category
  colours on nodes and a bright accent. Tinted greys of the same washed-out style are not
  what is wanted (variants A–D shown on 2026-12-06 were rejected).
- **Alternatives:** the current graphite; variants of it (Discord-like, warm, slate).

### D-231 — Packages for AUR, openSUSE, a tarball and Debian 13
- **Date:** 2026-12-11 · **Decided by:** Owner
- **Decision:** after phase 18, the next work is the other Linux packages of D-025, all
  four at once:
  - **AUR:** `rustbot-creator-bin`, which installs the release tarball (D-232);
  - **openSUSE:** Tumbleweed and Leap 16.0, built by the same Copr project from the same
    spec (D-144), which Copr has build roots for;
  - **a tarball:** one x86_64 archive on the GitHub release for every other distribution,
    built on Ubuntu 22.04 so it needs only glibc 2.35 (Debian 12 and RHEL 10 too). It has
    no updates of its own;
  - **Debian 13:** the .deb built on Ubuntu 24.04 and the apt repository serve it as
    they are. Debian 13 joins the supported releases of D-146, and CI installs the .deb
    in a `debian:13` container.
- **Alternatives:** any subset of these; an AUR package built from source; openSUSE's
  own Open Build Service (no network in builds, so vendored crates).

### D-232 — The release workflow publishes `rustbot-creator-bin` to AUR
- **Date:** 2026-12-11 · **Decided by:** Owner
- **Decision:** the AUR package repackages the release tarball, so it installs in
  moments. A `vX.Y.Z` tag (D-149) updates its PKGBUILD and `.SRCINFO` in AUR with plain
  `git push` over SSH, with a key kept as a repository secret; no new GitHub Action is
  added. The owner creates the AUR account and the key once.
- **Alternatives:** a package built from source on the user's machine (minutes, several
  GB), or both; the workflow attaching the files and the owner pushing them by hand.

### D-233 — Windows: the installer's first run in CI, and a checklist for the owner
- **Date:** 2026-12-11 · **Decided by:** Owner
- **Decision:** the start on Windows finishes what phase 11 left open in CI. The release
  workflow is run by hand, without a tag, to check the Inno Setup installer and the
  winget manifests. The bot templates build on `windows-latest` (D-154). The owner gets
  a step-by-step checklist for the live tests on a real Windows.
- **Alternatives:** the same with a guide to a Windows 11 virtual machine on Fedora; CI
  only, without the checklist.

### D-234 — An autonomous round: a full review, a rebuild, the newest gpui-kit
- **Date:** 2026-12-22 · **Decided by:** Owner
- **Decision:** Claude works alone on a full review of the code, the rebuilding it shows
  is needed, an upgrade of gpui-kit to its newest stable version, and improvements to the
  interface, the features and the rest. Claude's choices in it are logged as `C-NNN` for
  the owner to review. Whatever cannot be undone or is critical waits for the owner:
  releases, tags, publishing, repository settings.

## Defaults chosen by Claude (reviewable)

### C-001 — Repository housekeeping
- **Date:** 2026-11-17
- **Choice:** `.editorconfig` and the license texts are taken from djs-rs, with the copyright
  holder "The RustBot Creator contributors". `.gitignore` covers the Rust build output,
  editor files and `.env` secrets. There is no Cargo workspace, toolchain file or CI yet,
  because their shape depends on open questions below.

### C-002 — Generated bots keep djs-rs's default features
- **Date:** 2026-11-17
- **Choice:** Generated bots use djs-rs's default `zstd-stream` gateway compression rather
  than the pure-Rust `zlib-stream`. A C compiler is required anyway (D-039), so the
  pure-Rust option saves nothing, and zstd is djs-rs's own default.

### C-003 — How project format v0 is read and written
- **Date:** 2026-11-17
- **Choice:** Every file is written to a temporary file and then renamed, so a crash
  never leaves half a file. Unknown fields are rejected, so a typo in a hand-edited
  `project.toml` is an error rather than silently ignored. Any `schema` other than 1 is
  rejected until migrations exist (open question). `package` is derived from the name:
  ASCII letters and digits are kept, everything else becomes `-`, there is no
  transliteration, and the user can edit it. `Project::create` refuses a folder that
  already has `project.toml`, and writes `.gitignore` only if none exists. Maps are
  `BTreeMap`, because gpui's dependency tree turns on serde_json's `preserve_order`.

### C-004 — Details of the generated bot
- **Date:** 2026-11-22
- **Choice:** djs-rs is pinned with `=` (`=0.1.0-alpha.1`), because alphas may break each
  other. `generated/Cargo.toml` has an empty `[workspace]`, so a bot inside another cargo
  workspace still builds. Commands are registered on `ClientReady`. Ctrl+C shuts the
  client down cleanly. Module names come from graph file names: lowercase ASCII, other
  characters become `_`, a leading non-letter gets `command_`, and keywords get
  `_command`; two graphs that map to one name are an error. `write` removes files in
  `generated/src` that the project no longer generates. Variables are read from
  `cmd.interaction()`: the router's `CommandInteraction` derefs to the command data, whose
  `guild_id` is where the command is registered, not where it was used. A test
  (`generated_bot_compiles`, its own CI job) builds the generated bot against djs-rs from
  crates.io.

### C-005 — How the private toolchain installs and builds
- **Date:** 2026-11-22
- **Choice:** rustup-init comes from `static.rust-lang.org` and is checked against its
  `.sha256` before it runs. It installs with `--no-modify-path --profile minimal`, with
  `RUSTUP_HOME` and `CARGO_HOME` in the data folder. Every rustup or cargo command sets
  `RUSTUP_TOOLCHAIN`, which outranks any `rust-toolchain` file on the way. Builds are debug
  builds (D-038). The binary is copied, then renamed, to
  `~/.local/share/rustbot-creator/bots/<project id>/<package>`, in the data folder rather
  than the cache because the background service (D-022) runs it from there. Cargo runs in
  the cache folder with `--manifest-path`, because it reads `.cargo/config.toml` from its
  working folder and every folder above it, so neither a project nor the repository
  around it can change how the bot is built. Only Linux on the
  host's architecture is supported until the Windows phase. gcc is found on `PATH` as `cc`
  or `gcc`. The install command is `pkexec` + dnf/apt-get/pacman/zypper, which the app
  runs only after the user agrees.


### C-006 — Keyring entries and backend
- **Date:** 2026-11-22
- **Choice:** keyring 4's default `v1` feature, which on Linux uses the Secret Service
  through zbus in pure Rust (no libdbus), so KDE Wallet or GNOME Keyring. Every entry uses
  the service `io.github.kotoanidev.RustBotCreator` (D-061). A bot token's user is
  `<project id>/discord-token` (D-050). Whitespace around a pasted token is trimmed. The
  round-trip test touches the real keyring, so it is `#[ignore]`d (CI containers have no
  Secret Service).

### C-007 — How the runner runs a bot
- **Date:** 2026-11-22
- **Choice:** The bot starts in its own folder (`bots/<project id>/`), so a `.env` in the
  project is not read when the app runs it. The token and the test server go only into
  the child's environment. Without a test server, `DISCORD_TEST_GUILD_ID` is removed, so
  an inherited one does not apply. stdin is null. stdout and stderr are read on two
  threads and sent line by line (lossy UTF-8) to a `Sender<LogLine>` the caller owns.
  Stopping sends SIGINT, which the generated bot handles like Ctrl+C, through the `kill`
  program (std cannot send it and unsafe code is denied), then kills the bot after a grace
  period. Dropping a `Bot` stops it with 5 s of grace. The test server (D-065) is a
  one-line file `bots/<project id>/test-server`, checked to be a Discord id.

### C-008 — The app shell of the slice
- **Date:** 2026-11-22
- **Choice:** The UI language follows `LC_ALL`, `LC_MESSAGES` or `LANG`: Polish for `pl*`,
  English otherwise, with a missing Polish message falling back to English. The Fluent
  files are `crates/rustbot-creator/locales/{en,pl}/main.ftl`, compiled into the app, and a
  test checks that both define the same messages and that every `t("…")` exists. There is
  no activity bar yet, because the slice has one activity. Panels cannot be closed until
  a menu can reopen them. "New project…" names the project after the folder picked in the
  system dialog and adds a `/ping` command (`templates/ping.json`).
  `rustbot-creator <folder>` opens a project directly. The default gpui-kit theme is used
  until Phase 5.

### C-009 — How the graph canvas works
- **Date:** 2026-11-22
- **Choice:** Nodes are 190 px wide, with a 30 px title tinted by category (trigger blue,
  action green, logic yellow, data magenta, an unknown type red) over 24 px rows of pins:
  inputs on the left, outputs on the right. Wires are cubic Béziers, coloured by pin kind
  (flow in the text colour, each data type its own colour). A left drag on empty canvas
  or the scroll wheel pans the view; there is no zoom yet. An input keeps one wire, so a
  new wire replaces the old one. A new node gets the next free `nN` id and empty fields,
  and appears with its first row under the pointer. A node without a layout position is
  drawn in a column on the left. Undo keeps up to 200 steps, and a drag is one step.
  Autosave waits 500 ms (D-068) and also runs when the app quits; a failed save goes to
  the logs and is retried on the next change. Node, pin and field names come from Fluent
  (`node-…`, `pin-…`, `prop-…`), and a plugin's node without them shows its id. The
  geometry and edits live in `src/canvas.rs` and are unit-tested without the UI.

### C-010 — `wgpu` 30.0.1 in the lockfile
- **Date:** 2026-11-22
- **Choice:** With gpui-kit's `test-support` (D-070), cargo also resolves the optional
  `gpui-fast` backend, which pins `wgpu = "=30.0.1"`, while gpui's own backend had locked
  30.0.2. `cargo update -p wgpu --precise 30.0.1` satisfies both. `gpui-fast` is in the
  lockfile but is never built (`cargo tree -e normal,dev` does not list it). Undo this
  when gpui-kit's two backends agree on wgpu again. (Undone with gpui-kit 1.1.0, C-072.)

### C-011 — The properties form and the bot settings
- **Date:** 2026-11-22
- **Choice:** Each field of the selected node is a one-line input labelled from Fluent
  (`prop-<node>-<field>`). Template fields list the variables the graph's trigger
  provides, such as `{user.name}`. Typing writes through `AppState::edit`, and the first
  change after a field gains focus starts one undo step, so Ctrl+Z takes back a whole
  edit, not a letter. After an undo the inputs show the restored text. With no node
  selected, the panel shows the bot settings. The token input is masked, is saved to the
  keyring by Enter or "Save" on a background thread, and is cleared at once, so the token
  does not stay in the window. The panel only reports whether a token is stored and never
  shows it. The test server is saved on Enter or when the field loses focus, and a
  non-numeric id is reported under it. `shortcut:` multi-line text (a long reply) waits
  for gpui-kit's textarea, which has another state type.

### C-012 — How Run works in the app
- **Date:** 2026-11-22
- **Choice:** Run saves, refuses while any graph has problems, and then goes through
  these steps. Trust (D-064) is stored as one canonical path per line in
  `trusted-projects` in the data folder, so a copy or move asks again; a path with a line
  break is never stored. A missing gcc or private Rust is installed only after a dialog
  (gpui's `window.prompt`) says what happens and how much it downloads. Codegen runs on
  the UI thread (it takes milliseconds). Installs, builds and the keyring run on
  background threads, and their lines are moved into Logs every 50 ms. The token is read
  from the keyring just before the start and dropped right after. With no token, the log
  points to the bot settings. Stop moves the bot to a background thread and stops it with
  5 s of grace. Logs keep the last 5000 lines and follow new ones. Library errors keep
  their English text inside a translated sentence.

### C-013 — Plain logs and clickable links
- **Date:** 2026-11-23
- **Choice:** the runner sets `NO_COLOR=1` for the bot, because tracing writes colour
  codes even into a pipe, and the Logs panel shows plain text. A log line that is only an
  `https://` address is drawn as gpui-component's `Link`, which opens it in the browser.
  This covers the invite link of D-072. Links inside longer lines stay plain text.

### C-014 — How the console step works (D-075)
- **Date:** 2026-11-23
- **Choice:** each log line is its own gpui-base `SelectableText`, in document order. The
  window's selection spans them, and `Root` copies the selection on Ctrl+C. One shared
  handle for all lines keeps only the last line in this gpui-base version.
  - **Focus:** the panel takes focus on click, so Ctrl+C reaches the window.
  - **Lines:** each line knows its source (app, build, bot) and its level. The level is
    read from cargo's `error:`/`warning:` and tracing's `ERROR`/`WARN`; any other bot
    stderr counts as an error.
  - **Colours:** errors are red, warnings yellow, build output muted, and the app's own
    step messages semibold.
  - **Clear:** "Clear" sits in the panel's tab-bar toolbar, like VS Code's panel actions.

### C-015 — How command options are stored and generated (D-076)
- **Date:** 2026-11-23
- **Choice:**
  - **Storage:** the options are the slash command's `options` prop: a JSON list of
    `{ "name", "type", "description", "required" }`. The project schema version does not
    change, since props were already free JSON.
  - **Types:** text, number (Discord's NUMBER, a decimal), yes/no, user, channel and role.
    Role is a new data type with `id`, `name` and `mention`.
  - **Validation:** Discord's rules, checked as problems. A name is 1-32 lower-case
    letters (or letters without case), digits, `-` or `_`, and is unique. A description is
    1-100 characters. Required options come first, and there are at most 25.
  - **Variables:** an option is `{option.<name>}`. Users, channels and roles need a
    field, as `{option.target.mention}` does.
  - **Generated code:** the locals are named by position (`option_0_name`), since option
    names may have letters that are not ASCII. An optional option that is not filled in
    is empty text, and yes/no prints `true`/`false`.
  - **Editor:** the Properties panel shows each option as a box with name, a type
    drop-down, description, "Required" and "Remove", and "+ Add option" below. A new
    option is text, named `option1`/`opcja1` (the first free one), with an empty
    description that Problems asks for. Text edits are one undo step per focus. Adding,
    removing, the type and "Required" are one step each.

### C-016 — Generated messages notify only what their author wrote
- **Date:** 2026-11-23
- **Choice:** a security review found that text from users reached replies unfiltered:
  `/ban reason:@everyone`, or a nickname, could ping the whole server. Every generated
  reply now sets Discord's `allowed_mentions`:
  - a `{user.mention}` or `{option.<user or role>.mention}` variable notifies that user
    or role;
  - `@everyone`/`@here` notify only when typed into the template itself;
  - anything else notifies no one, including `<@id>` typed by hand.

  Discord allows `@everyone` and `@here` together or not at all. So when a template
  allows them, every variable's value except the `….mention` ones goes through a generated
  `quiet()`. It puts a zero-width space after every `@` and one in front of the value. A
  user's "@everyone" cannot ride on an author's "@here", and neither can a value glued to
  an `@` in the template, as in `@{option.x}` with "everyone".
  This is the safe default. The owner may want a per-node switch later.

### C-017 — Typed fields, choices and how conditions are generated
- **Date:** 2026-11-23
- **Choice:**
  - **Field kinds:** `PropKind::Variable(type)` holds a variable's name (`user`,
    `option.target`). A role field also takes an ID of 17-20 digits that fits a Discord ID
    (D-080). `PropKind::Choice(list)` holds one value of a fixed list.
  - **Permission list:** "Has permission?" offers the 13 permissions bots check most, by
    lower-case name. Administrators pass every check, since Discord gives them every
    permission.
  - **Defaults:** a new node starts with empty fields, and Problems asks for the required
    ones. No user is chosen for it, so a later "Ban" never targets the author by default.
    `add_node` now gives the options list `[]` rather than `""`.
  - **Form:** fields appear in the node type's order. Pickers are drop-downs, and a role
    picker shows an ID field after "Role with ID…". A picker's list is rebuilt when the
    variables change, such as after adding an option.
  - **Generated code:** a condition becomes `if … { yes } else { no }`, and an empty branch
    is left out. A node that two branches reach is generated in each of them, and only a
    real loop is an error. The command module allows clippy's nested-`if` lints, since the
    nesting mirrors the graph.
  - **Compare:** "equals", "does not equal" and "contains" lower-case both sides (D-081).
    "Greater" and "less" parse both sides as numbers and are false if either is not one.

### C-018 — How moderation actions are generated
- **Date:** 2026-11-23
- **Choice:**
  - **Number fields:** `PropKind::Number { max }` takes a number above 0 and at most
    `max`, or a `{variable}` template. Problems checks a typed number (`BadNumber`); a
    template's number is checked when the bot runs. "Minutes" uses `max` = 40 320.
  - **Fields:** each action takes the user (a user variable), its own fields, and an
    optional "Reason (audit log)" with templates, left out when empty. "Delete their
    messages" starts at "don't delete" and maps to `delete_message_seconds`.
  - **"error" wired:** the action runs in an `async` block. A failure prints
    `WARN /<command>: <error>` (a warning in Logs) and runs the "error" branch.
  - **"error" not wired:** `?` ends the command handler, and djs-rs logs the error.
  - **What counts as a failure:** Discord refusing the call, a command from a DM (no
    server), an option that was not given, or minutes out of range.
  - **Permissions:** an action does not check the author's permissions itself. That is
    "Has permission?" in the graph (D-014's example), and D-085 gates and warns.

### C-019 — Which actions D-085 gates and warns about
- **Date:** 2026-11-23
- **Choice:**
  - **Permission field:** `NodeType` has an optional `permission`, which plugins can set
    too: `ban_members` for "Ban", `kick_members` for "Kick", `moderate_members` for "Time
    out" and `manage_roles` for the role actions.
  - **Acting on the author:** an action that targets the command author is not gated
    and gets no warning. That way "/verify" can give its user a fixed role, and members
    can still see it. A role picked from an option is gated even then, since the author
    could pick any role.
  - **The gate:** a command's `default_member_permissions` holds every permission its
    gated actions need. Discord then asks for all of them.
  - **Warnings:** warnings are a separate list (`Registry::warnings`). Problems shows
    them in yellow after the problems, and Run ignores them. An action warns if any path
    from the trigger reaches it without passing the "yes" of a "Has permission?" for
    `user`, the author. A check on the target guards nothing.

### C-020 — How messages are built
- **Date:** 2026-11-23
- **Choice:**
  - **Field kinds:** `PropKind::Bool` is a checkbox, and a new node starts with `false`.
    `PropKind::Color` takes `#RRGGBB` or a template, and Problems flags any other typed
    value (`BadColor`).
  - **Message fields:** "Reply" and "Send to a channel" share their fields: text, then
    the node's own fields, then `embed_title`, `embed_description`, `embed_color`,
    `embed_image` and `embed_footer`. The form folds the `embed_…` fields under "Embed",
    which opens by itself when one of them is filled in. A message with no text, title
    or description is `EmptyMessage`.
  - **Embed values:** a field whose variables come out empty when the bot runs is left
    out, and so is a colour from a variable that is not one. Discord's embed limits are
    checked by djs-rs, and a failure ends the command with an error in Logs.
  - **Several replies:** with more than one "Reply" in a command, each checks a
    `replied` cell. The first replies, and the later ones send follow-ups, so a second
    "Reply" never fails.
  - **"Send to a channel" has no "error" output** (D-082 covers moderation). A failed
    send ends the command with an error in Logs. Mentions follow C-016, as in replies.
  - **Not replying (D-089):** a command warns unless every way through it replies. Nodes
    wired to one pin run in turn, so one that always replies is enough. A node's output
    pins are branches, and each one must reply. An unwired "error" does not count, since
    the command fails there anyway.

### C-021 — How problems show on the graph
- **Date:** 2026-11-23
- **Choice:**
  - **Border colour:** red for a node with a problem, yellow for a warning, and a problem
    wins. A selected node keeps that colour with a thicker border; otherwise selection
    keeps its usual ring colour.
  - **Clicking a problem:** a click on a line in Problems opens its graph, selects its
    node, and centres the node in the editor, waiting for the canvas's size if needed. A
    problem of the whole graph, such as "no trigger", only opens the graph.
  - **Cost:** the editor checks the open graph as it draws (0.7 ms for 500 nodes, frames
    within D-038, `docs/PERFORMANCE.md`). Keeping the result per change is the noted
    upgrade.

### C-022 — How event graphs work
- **Date:** 2026-11-23
- **Choice:**
  - **Triggers:** `core.member_join`, `core.member_leave`, `core.message`, `core.ready`,
    `core.reaction_add` and `core.reaction_remove`.
  - **What each provides:** `user` and `server` for members; `user`, `channel`,
    `server` and `message` (its text) for messages; the same with `emoji` instead of
    `message` for reactions; nothing for "ready".
  - **Intents:** members need `GUILD_MEMBERS`, messages need `GUILD_MESSAGES` and
    `MESSAGE_CONTENT`, and reactions need `GUILD_MESSAGE_REACTIONS`.
  - **Where nodes work:** `NodeType` has an optional `triggers` list, which plugins can
    set too. "Reply" works under commands and "New message", "Has permission?" only
    under commands (Discord sends a member's permissions with commands only), and
    "Delete message" only under "New message". Elsewhere it is `WrongTrigger`. "Only the
    command author sees it" outside a command is `PrivateOutsideCommand`.
  - **The palette** offers no triggers, since a graph has its own, and only the nodes
    that work under the open graph's trigger.
  - **Missing data:** "Has role?" says no where the event carries no roles (a member who
    left, a removed reaction). A reaction's user name is fetched, since the event carries
    only the ID.
  - **Generated code:** each event graph is `generated/src/events/<name>.rs`, registered
    with `client.on(Events::…)`. "Ready" adds a handler next to the bot's own. A failed
    moderation action logs `WARN <graph>: <error>`.
  - **Bots:** with "Also messages from bots" on, the bot still skips itself by comparing
    the author with its application ID, which is the bot's user ID.

### C-023 — Adding and deleting graphs in the project tree
- **Date:** 2026-11-23
- **Choice:**
  - "+" by "Commands" opens a name field above the tree. Enter adds the command if the
    name follows Discord's rule (1–32 lower-case letters, digits, `-`, `_`) and is free;
    otherwise the field says why. Leaving an empty field closes it. The new graph holds
    the "Slash command" trigger with that name.
  - "+" by "Events" lists the event triggers. The graph is named after the event
    (`member_join`), then `member_join_2` and so on, since one event may have several
    graphs.
  - New graphs are saved at once and opened.
  - Right-click on a graph → "Delete" asks first, in a system dialog. Pending changes are
    saved, both files go, and the undo steps of the other graphs are kept.
  - A bot refused for privileged intents (close code 4014) prints a plain line and the
    portal link on its own line, which the Logs open (D-095, as in D-072).

### C-024 — How buttons and menus work
- **Date:** 2026-11-23
- **Choice:**
  - **Storage:** a message node holds `buttons` (`{id, label, style, url}`, style
    `primary`, `secondary`, `success`, `danger` or `link`) and `menu` (`{id, label}`), plus
    `menu_placeholder`, `wait` (minutes, up to a day), `only_author` and `not_yours`.
  - **Outputs:** ids are `b1`, `b2`, … and `o1`, `o2`, …; each id is also its output pin, so
    a wire stays on its button when others are removed. `Registry::pins(node)` adds them to
    the type's pins, with "timeout" when the message waits. Removing a button in the form
    removes its wires in the same undo step.
  - **Rules:** at most 5 buttons (label 1–80 characters) and 25 options (1–100); a link
    needs an `http(s)://` address.
  - **After a click that always works:** the handler is a new run. `user` is the clicker,
    `channel` and `server` are the click's, and nodes behave as under a command:
    "Reply" answers the click, and "Has permission?" checks the clicker. Validation
    tracks this per node; "Has permission?" lists `core.click` among its triggers.
  - **After a click waited for:** every variable keeps its value, "Reply" answers the
    click, and "then" follows when the wait is over. The buttons are removed from the
    message when the wait ends, except on a private reply, which cannot be edited that way.
  - **Answering clicks:** a click that no "Reply" answers is acknowledged silently, so
    Discord does not say it failed.
  - **Custom IDs:** `c.<graph>.<node>:<item>` for commands and `e.…` for events, with
    `:<author ID>` when only the author may click; a waited-for click uses `wait:<item>`.
    The menu's item is `menu`, and the option's id is its value.
  - **Only the author:** ticking it fills "Answer to others" with a translated default;
    an empty answer acknowledges the click without a message. "Bot is ready" has no user,
    so it is a problem there.
  - **Form:** the "Buttons and menu" section folds like "Embed". The menu hint shows once
    the menu has options, and the answer to others once "only the author" is ticked.
  - **Palette:** in a graph with buttons or a menu, it also offers nodes that work after
    a click, such as "Reply" in an event graph.
  - **Permissions after a click (security review):** Discord's gate (D-085) covers only
    using the command, not clicking. A click that always works starts unchecked, and
    "Has permission?" after it checks the clicker. After a click waited for that anyone
    may make, a check of `user` checks who started it, not the clicker, so an action that
    needs a permission gets the warning "anyone who clicks can make it run" until "only
    the user who started it" is ticked.

### C-025 — How the actions of D-102 work
- **Date:** 2026-11-23
- **Choice:**
  - **Failures:** "Send a DM", "Add a reaction", "Pin", "Unpin", "Edit message" and
    "Change nickname" have an "error" output, as moderation has (D-082). A DM fails when
    the user takes none from the server; an unwired "error" ends the run with a line in
    Logs.
  - **Which message:** "Last sent by the bot" is the last message any "Reply", "Send to a
    channel" or "Send a DM" sent in this run, kept only when some node uses it. It costs
    one more request per reply, since Discord does not return the reply. Before any
    message was sent, it is an error. "The event's message" is the problem
    `NoEventMessage` outside "New message" and reactions, and after a click that always
    works. Private replies cannot be pinned, reacted to or edited.
  - **Emoji:** a Unicode emoji as typed, or a custom one as Discord writes it,
    `<:name:id>` or `<a:name:id>`; `{variables}` are allowed, e.g. `{emoji}`.
  - **Edit message:** new text and embed; an empty text keeps the old one, and buttons
    stay.
  - **Change nickname:** an empty nickname, or a template that comes out empty, gives the
    user back their own name. It needs "Manage nicknames" on others (D-085).
  - **Wait:** up to 900 seconds (15 minutes), as long as a command can still follow up;
    a `{variable}` is checked when the bot runs.

### C-026 — How the bot's memory works
- **Date:** 2026-11-23
- **Choice:**
  - **Where:** `data.json` in the folder the bot runs in. For the app, that is the bot's
    folder in the app's data (`bots/<project id>/`, beside `test-server`), so a
    `cargo clean` never wipes it. A bot built by hand keeps it in its working folder.
  - **Layout:** `{ "<variable>": { "<key>": value } }`. The key is empty for a global
    variable, a server's ID, a user's ID, or `server:user` for a user on a server. Whole
    numbers are kept without `.0`.
  - **Safety:** each change writes a new `data.json.tmp`, syncs it and renames it over
    `data.json`, so a crash leaves one whole file. If saving fails, the old value stays
    and the node's "error" output runs. A damaged `data.json` stops the bot at start, so
    it is never overwritten. Changes take a lock, so two "+1"s at once both count.
  - **Reading:** `{memory.<name>}` is the value of whoever and wherever this run is.
    `{memory.<name>.<user variable>}` (e.g. `{memory.warnings.option.target}`) is another
    user's. Values are read where they are used, so a message after "Change by" shows the
    new value.
  - **Nodes:** "Set", "Change by" and "Reset" have "Whose": empty means the user who
    started the run. They also have an "error" output. "Change by" on a text variable,
    or a typed value that is not a number for a number, is a problem. A `{variable}` is
    checked when the bot runs. A variable kept per server or per user where none is known
    (e.g. in "Bot is ready") is a problem.
  - **Variables (as D-109 changed it):** "New variable…" makes a variable kept per user
    on each server (warnings, XP). It holds a number, or text when "Set" already has text
    typed. Its name follows the rules for a command's name. A number variable refuses a
    starting value that is not a number. Renaming fixes the "Variable" fields and
    `{memory.…}` in every graph, but undo steps taken before keep the old name. Deleting
    asks first, and the saved values stay in `data.json`. Memory changes have no undo
    yet.

### C-027 — How forms work
- **Date:** 2026-11-23
- **Choice:**
  - **Order:** Discord takes a form only as the first answer to a command or click, within
    3 seconds. So before "Show form" only conditions may run, and it must be alone on its
    wire: nodes on one output run one after another. A sent form cannot be answered with
    another form.
  - **Waiting:** an empty "wait" waits 15 minutes. The form's custom ID is
    `form:<node>`, and only the user who opened it can send it. After "time ran out",
    nothing can reply, because the form was the answer: "Reply" there is the problem
    `ReplyAfterClosedForm`. "Send to a channel" and DMs still work.
  - **Answering:** after a form is sent, "Reply" answers it. If nothing does, a form
    opened from a click is acknowledged quietly. A form opened from a command cannot be,
    so a private "thinking" answer is made and deleted at once; otherwise Discord shows
    an error in the form.
  - **Fields:** `{field.<name>}` is known after "then", for the rest of the run, until a
    click that always works starts a handler of its own. An optional field left empty is
    empty text. `-` and `_` in a name make the same Rust name, so two names that differ
    only there are the problem `BadForm`. The title, labels and hints are plain text,
    without variables.

### C-028 — How bot templates are made
- **Date:** 2026-11-23
- **Choice:**
  - **Files:** each template is a folder in `crates/rustbot-creator/templates/<id>/`,
    with one graph JSON per command or event, built into the app; nothing is downloaded
    (D-060). The `/ping` of D-057 moved to `templates/empty/`.
  - **Texts:** a string that is exactly `"$tpl-…"` is the Fluent message of that name,
    in the app's language (D-118). Braces in those messages are written `{"{"}` and
    `{"}"}`, as Fluent wants.
  - **Layout:** nodes are placed when the project is made: columns by their distance
    from the trigger, rows in the order the wires reach them. Templates have no layout
    files.
  - **Contents:**
    - "Moderation" keeps warnings in a number variable per user on each server.
    - "Roles from a menu" toggles each role with "Has role?". Its role changes are
      warnings (C-024), because anyone may pick an option: that is the point of a role
      menu.
    - "Welcome" needs the Server Members intent, switched on in the portal (D-095).
  - **Checks:** a test makes every template in the current language. Its only problems
    must be empty channel and role fields, and with those filled in it must generate.
    `template_bots_compile` builds each bot by hand.

### C-029 — How the rest of the catalog works
- **Date:** 2026-11-23
- **Choice:**
  - **Created things (D-120):** after "then", `created_channel`, `created_thread` and
    `created_role` are variables with `id`, `name` and `mention`. They are known on
    "then" only, like a form's fields, and a second node of the same kind replaces the
    first for the rest of the run.
  - **Private channels (D-121):** @everyone is denied "View channel". The chosen user,
    the chosen role and the bot are allowed to view, send and read the history. The bot
    finds its own ID with one "Get Current User" request.
  - **Threads:** public, from the last message the bot sent, the event's message, or no
    message in a channel. Members may start threads by default, so no permission is
    checked.
  - **Permissions:** the channel nodes need "Manage channels" and the role nodes "Manage
    roles", with the usual warning when nothing checks them (D-085).
  - **Ranking (D-122):** a "Data" node. A variable per user ranks every user, and one per
    user on each server ranks this server. An empty count lists 10, and nobody ranked
    gives "—". Its mentions notify nobody.
  - **"Levels" template:** 1 XP per message from members, not bots, kept per user on
    each server. Since "New message" asks for the Message Content intent, the bot needs
    it switched on in the portal (D-095).
  - **A fix found on the way:** an action whose "error" is wired ran in an `async` block
    that borrowed the "last sent message" cell. That made the handler not `Send`, so a
    bot pinning "the last one" with "error" wired did not build. The block now reads a
    copy.

### C-030 — Which catalog nodes need a permission check
- **Date:** 2026-11-23
- **Choice:** a security review found two holes in C-029, fixed in the same day's
  commit:
  - "Create channel" took the moderation rule of D-085, "acting on the author is
    allowed", from its "user" field. That field only says who sees the channel, so any
    member could make the bot create public channels. Now a channel needs "Manage
    channels", with the warning and Discord's gate, unless it is a ticket: private, for
    the author, and seen by a fixed role or none.
  - "Add to thread" needed nothing, and the bot may see private threads its users cannot.
    It now needs "Manage threads", which "Has permission?" lists too. A thread the bot
    just created is public, so adding to it needs nothing.
  - Members can still open as many tickets as they like. Limiting that, e.g. one ticket
    per member through memory, is up to the bot's author.

### C-031 — How settings and themes work
- **Date:** 2026-11-23
- **Choice:**
  - **The file:** `settings.toml` holds `language` (`en`, `pl`, or empty for the
    system's), `theme` (a theme's name, or empty to follow the system) and `font-size`
    (12–20, default 16). A missing or unknown key is ignored. A damaged file gives the
    defaults, with a line on stderr, and is replaced when a setting changes. It is written
    to a new file and renamed over the old one.
  - **Language:** both Fluent bundles are made once, so the language changes without a
    restart. Inputs made before the change keep their old placeholders until they are
    made again.
  - **Themes:** the built-in ones are gpui-component's "Default Light" and "Default Dark".
    Choosing a theme sets it for its own mode. "Follow the system" uses the built-in pair
    and follows the window's light or dark. The themes folder is created at start and
    watched.
  - **Where Settings open:** "⚙ Settings" on the right of the status bar opens a closable
    tab in the dock's centre. "Settings" on the welcome screen shows them over it, with
    "Back".
  - **Toolchain:** Settings show whether Rust is installed, where, and the size of its
    `rustup` and `cargo` folders, measured in the background. Installing it again comes
    with the wizard's installer.
  - **Dependencies:** the app now uses `serde`, `toml` and `directories`, which the
    workspace already had (D-041).

### C-032 — How the first-run wizard works
- **Date:** 2026-11-24
- **Choice:**
  - **When it opens:** when the app starts without a project and `first-run-done` in
    `settings.toml` is not set. Finishing or skipping it sets that key. A project named
    on the command line opens at once, without the wizard. The owner's machine sees it
    once after this update.
  - **Its steps:** language and look (Settings' own lists), the tools, then a first
    project. The Developer Portal step of D-129 goes in before the last one.
  - **Moving through it:** "Back", "Next" and "Skip the wizard" are always there. While
    gcc or Rust is missing, "Next" reads "Skip this step". The last step offers "Choose a
    template", which goes to the template cards, or "Later". With a project open, it
    offers only "Finish".
  - **Installing:** the same installer as Run, moved to `install.rs`, with the same
    consent dialogs. The step shows the installer's current step and its last 8 lines.
  - **From Settings:** "Open the first-run wizard again" opens it over the window.
    Installing Rust from Settings goes through the wizard, so there is one place that
    shows the progress. A forced reinstall over a working Rust is not offered.

### C-033 — How the Developer Portal guide works
- **Date:** 2026-11-24
- **Choice:**
  - **Asking Discord:** the app calls Discord's API v10 with `ureq` from the workspace,
    in the background, with Discord's "DiscordBot (url, version)" User-Agent.
    `/oauth2/applications/@me` gives the bot's name, the application ID and its flags.
    `/users/@me/guilds` lists the servers. A 401 means a wrong token; any other failure
    shows Discord's error.
  - **The token:** a typed token is checked first and kept in the project's keyring entry
    only when Discord knows it. The field is cleared before the check, so the token does
    not stay in the window. A token saved before is checked when the guide opens.
  - **Intents:** the privileged intents the project's nodes and `extra-intents` use are
    listed. Each counts as on when its application flag, or its "limited" flag for bots on
    fewer than 100 servers, is set.
  - **Permissions:** the invite asks to view channels, send messages, embed links and read
    the history. On top of that come the permission of each node type (the one members
    need), "Manage messages" for deleting and pinning, "Add reactions", and the thread
    permissions. It never asks for Administrator.
  - **Where it shows:** over the window, like the wizard, with "Finish" to go back. After
    the wizard's "Choose a template", it opens as soon as the project is made.

### C-034 — How export works
- **Date:** 2026-11-24
- **Choice:**
  - **The steps:** "Export…" asks for the source code or a ready build, then for a new
    folder in a save dialog. The suggested name is `<package>` for the source and
    `<package>-linux-<arch>` for the build.
  - **The source:** it is `generated/` as the folder's root, plus `Cargo.lock` when the
    project has one, so the versions the bot was tried with stay the same. Only a plain
    `Cargo.lock` file is copied, never a link. It also gets `.gitignore` (`target/`,
    `.env`), `.env.example`, `README.md` and the license. Before writing, it saves the
    graphs, checks them for problems and writes `generated/`. It builds nothing, so it does
    not ask for trust (D-064).
  - **The build:** it does Run's steps (trust, installing with consent, `generated/`), but
    with `cargo build --release` through `Toolchain::build_release`. The folder gets the
    program, `.env.example`, `README.md` and the license. While an export works, the
    status bar shows it in place of Run, so a run and an export never build at once.
  - **Files:** the README and `.env.example` are in English, like the generated code. The
    license texts ship in `crates/rustbot-creator/licenses/`:
    - MIT and Apache-2.0 from this repository;
    - GPL-3.0 from Fedora's copy of the FSF text;
    - MIT-0 from the SPDX text.
    MIT and MIT-0 name "The authors of <bot name>" as the copyright holder, without a
    year. "MIT OR Apache-2.0" writes `LICENSE-MIT` and `LICENSE-APACHE`. "GPL-3.0" is
    stored as the SPDX `GPL-3.0-or-later`, the FSF's usual wording. A license typed into
    `project.toml` by hand stays on offer in the list, without a text in the export.
  - **Replacing:** each export holds a `.rustbot-export` marker. An existing folder is
    used only when it is empty, or when it holds an earlier export and the user agrees to
    replace it. Anything else is refused and never touched. The export is written next to
    the target first, then renamed into its place.

### C-035 — How hosting on the PC works
- **Date:** 2026-11-24
- **Choice:**
  - **The service:** `rustbot-<project id>.service` in `~/.config/systemd/user/`
    (`$XDG_CONFIG_HOME` if set). It runs `"<the app>" --host <id> <package>` with
    `Restart=on-failure` after 10 s and `WantedBy=default.target`, then is enabled and
    restarted. The bot's name in `Description` loses control characters, and `%` and `$`
    are escaped, so no name or path can add a setting.
  - **The launcher:** `--host` is handled before gpui starts. It takes the place of its
    own process with the program (`exec`), so systemd watches and signals the bot itself.
    The bot gets the token, `NO_COLOR=1` and no test server, so its commands are global.
    It runs in the bot's folder, where `data.json` is.
  - **Exit codes:** a missing token, program or project gives 78 (`EX_CONFIG`), which
    `RestartPreventExitStatus` keeps from restarting. A keyring that cannot be read gives
    1, which is retried: right after login it may not be open yet.
  - **The snapshot:** the release program goes to `bots/<id>/hosted/<package>` (copied,
    then renamed, so the running one keeps its file). Next to it is `version`, a hash of
    the generated code. The app regenerates every 5 s while the bot is hosted and says
    "out of date" when the hash differs. Graphs with problems keep the last answer.
  - **Watching:** the state comes from `systemctl --user is-active` every 5 s. The
    journal is followed from its last 30 lines, and its lines show in the Logs panel
    prefixed with "[hosted]".
  - **Run:** Run asks systemd for the state just before it starts the bot, and stops a
    running service. Stop, or the bot exiting, starts it again. When the app quits during
    Run, it first stops the test bot, then starts the service.
  - **Remove:** after asking, it disables the service, deletes the unit and the
    snapshot, and keeps `data.json` and the token.
  - **A known limit:** the service names the app's path at the time of "Host…" or
    "Update". After the app moves (e.g. `cargo clean` in development), "Update" writes the
    new path.

### C-036 — How the Linux packages are made
- **Date:** 2026-11-24
- **Choice:**
  - **Third-party notices:** the program contains about 640 crates, and most of their
    licenses ask for their notices to ship with it. All are permissive: one MPL-2.0 crate
    is used unchanged, and an "Apache-2.0 OR GPL-2.0-only" crate is used under Apache.
    `packaging/third-party-licenses.py` reads `cargo metadata` after the build and writes
    `THIRD-PARTY-LICENSES.txt`, about 1 MB. Each crate's license files are in it once
    per distinct text. Crates without a license file get the standard MIT or Apache text
    the app ships. No tool such as cargo-about is added.
  - **Libraries opened at run time:** wgpu, wayland-sys and fontconfig open their
    libraries with `dlopen`, so neither rpm nor `dpkg-shlibdeps` sees them. The RPM
    requires them by soname, and the .deb names their packages. Both recommend
    `mesa-vulkan-drivers`.
  - **The RPM:**
    - it builds with Fedora's own Rust (1.100 in Fedora 43), above the dependencies'
      highest MSRV of 1.92;
    - it has no debuginfo package;
    - `%check` validates the desktop file and the metainfo, and starts the launcher,
      which stops with 78 without a display. The test suite runs in CI, not in the RPM.
  - **Names:** the .deb's maintainer and the spec's changelog use
    `kotoanidev <kotoanidev@users.noreply.github.com>`, from the public GitHub login.
  - **The apt repository:** `apt/` on GitHub Pages, with one suite `stable`, component
    `main` and `amd64` only. The key is RSA 4096 with no passphrase, kept only in the
    `APT_GPG_KEY` secret and an offline copy. Users get it as `rustbot-creator.gpg` and
    use it through `signed-by`.
  - **The workflow:** it checks both packages on every run, including a run by hand: the
    .deb on Ubuntu 24.04, and the RPM on Fedora 43 and 44 through the same SRPM steps as
    Copr. Each is installed and its launcher started. Only a tag publishes. GitHub marks
    the release as a pre-release. Copr's webhook gets only "Branch or tag creation"
    events.
  - **The window:** `app_id` matches the desktop file, so Wayland desktops show the app's
    name and icon.
  - **The icon:** a temporary one: a bot's head over two connected nodes on orange. It
    uses neither the Rust logo nor the Discord logo.

### C-037 — How the app works on Windows
- **Date:** 2026-11-24
- **Choice:**
  - **The toolchain:**
    - the private Rust is installed for `x86_64-pc-windows-msvc`, with `.exe` names;
    - the Build Tools are found with `vswhere` (the C++ tools component) and installed
      with `winget install Microsoft.VisualStudio.2022.BuildTools`, with the VC++
      workload, passive. Their installer shows its own progress and Windows'
      administrator prompt;
    - the consent dialog names the Build Tools' license (D-151).
  - **No consoles:** the app is a Windows-subsystem program. Every console program it
    starts (cargo, rustup, the bot, `schtasks`, PowerShell) gets `CREATE_NO_WINDOW`.
  - **Stop:** Windows has no Ctrl+C for a bot without a console, so Stop ends the bot at
    once. `data.json` is written atomically, so nothing is left half-written. A console
    control event needs a Windows API dependency, which is not approved.
  - **Hosting:** a Task Scheduler task `\RustBot Creator\rustbot-<id>` for the user,
    registered with `schtasks /Create /XML`. Its trigger is the user's login, it runs
    with the user's rights, with no time limit, also on battery.
    - **Restarts:** Task Scheduler does not restart a task that ran and failed. The
      launcher therefore restarts the bot itself after 10 s, except after exit code 78.
    - **Logs:** the bot's output and the launcher's notes go to `hosted\bot.log`. It is
      rotated at 1 MB, keeping one old file, and the app follows it in place of the
      journal.
    - **State:** read from "Last Result" of `schtasks /Query`, a number in every
      language (C-071). A result other than success, "running", "queued", "never ran" or
      "ended by the user" counts as failed.
    - **Update:** the hosted bot stops before its snapshot is replaced on every system,
      since Windows cannot replace a running program.
    - **Stopping:** `schtasks /End` ends only the launcher. A job object ends the bot
      with it (D-206, C-071).
  - **Tests:** CI on Windows also runs the keyring round trip against Credential Manager
    and a real Task Scheduler round trip. Tests compare generated paths with `/` on every
    system. `.gitattributes` keeps LF line endings.

### C-038 — How the Windows installer is made
- **Date:** 2026-11-24
- **Choice:**
  - **Supported systems:** Windows 10 and 11 on x64, as in D-146's spirit.
  - **The installer:** Inno Setup installs for the current user into
    `%LOCALAPPDATA%\Programs\RustBot Creator`, with no folder or start menu questions,
    in English or Polish.
    - Its `AppId` is fixed for good:
      `{DE009DB1-48A6-499C-BC15-91778D656FDF}`.
    - It adds a Start menu shortcut with the app ID as its AppUserModelID, and an
      optional desktop one.
    - The shortcuts use the `.ico`, made from the SVG icon.
    - CI's runner uses its own Inno Setup, or Chocolatey's when it has none.
  - **Uninstalling:** it removes the hosted bots' tasks, which would start a program that
    is gone. It keeps the user's data and the private Rust in
    `%LOCALAPPDATA%\rustbot-creator`.
  - **The program's icon:** embedded in the `.exe` with `winresource` (D-155).
  - **The data folder:** on Windows, the app's data, the private Rust and the caches live
    in `%LOCALAPPDATA%\rustbot-creator`, never in the roaming profile. The caches are in
    its `cache` folder. Linux is unchanged.
  - **The workflow:**
    - the installer is built, installed silently, its launcher started (it stops with
      78) and then uninstalled;
    - for a tag, the installer is attached to the release, and
      `make-manifests.sh` writes the winget manifests (schema 1.9, Inno, user scope)
      as an artifact;
    - the owner opens their pull request to `microsoft/winget-pkgs`.
  - **The release notes** explain SmartScreen's warning (D-153).

### C-039 — The Cloud server's defaults
- **Date:** 2026-11-24
- **Choice:**
  - **Sign-in:** a login lives in memory for 10 minutes, at most 1000 at once, and a
    restart just ends it. A session lasts 90 days. The browser's page after Discord is
    in English and Polish.
  - **Bots:** each bot has an internal id of 24 hex characters, so the unit's user
    `rbc-<id>` fits Linux's limit. Tokens must look like Discord bot tokens.
  - **Deploys:** at most 1000 files, and the request's body may be twice the sources'
    limit, to allow JSON escaping.
  - **Builds:** one at a time. A build is stopped after 15 minutes, and its log keeps the
    last 64 KB. A restart fails the builds it interrupted.
  - **The sandbox:**
    - a build hands its program back through a world-writable `out` folder, which is
      reachable only through the unit's bind mount;
    - the server takes only a plain file from it, never a link, so it needs no root
      helper;
    - the build units get 2 GB, the bots 64 MB (D-165) and a quarter of a CPU;
    - the units deny private networks and cloud metadata, except the local DNS
      resolver.
  - **The local-unsafe sandbox,** for development and tests, refuses to start unless the
    server listens only on localhost.
  - **Private CI:** Linux only, plus the real sandbox job (D-170).
  - **A deploy without a `Cargo.lock`** gets one from the fetch step, which resolves it
    in a copy in the unit's private `/tmp`. It runs no project code there (D-169). Then
    publishing needs no local build (D-159).

### C-083 — Switching a wire to another node
- **Date:** 2026-12-22
- **Why:** the owner found switching a connected node to another inconvenient and
  unintuitive. A wire pulled out of a wired output added a second one, and it joined only
  within 9 px of a pin.
- **Choice:**
  - **A wire pulled out of an output that has one switches it.** The old wire goes when the
    new one is dropped on a node, or when a node is picked from the list. Shift keeps the
    old one too, and an output with several wires gets one more.
  - **A wire is dropped anywhere on a node,** and joins its nearest pin that fits. The node
    and the pin light up before.
  - **Several nodes may lead to one,** as the model and the "Roles" template always had it.
    The editor took the old wire off without a word. Only an input for a value keeps one
    wire. This replaces the rule of C-009.
  - **A wire is taken by either end,** within 40 px of its pin. An end dropped on empty
    canvas still removes the wire (C-076).
  - **A click selects a wire,** and Delete removes it, as does its menu under the right
    button.
  - **Pins and wires are taken from as far on screen at every zoom.**
  - **A line in the canvas's corner** says what dropping the wire will do.

### C-082 — A menu on nodes (D-234)
- **Date:** 2026-12-22
- **Choice:** a right click on a node opens a menu: Copy, Cut, Paste, Duplicate, Remove its
  wires and Delete, with their shortcuts, which only the keyboard had. It is about the
  selected nodes; a node that is not selected is selected first. Shift+F10 opens it too. A
  right click on the empty canvas still lists the nodes to add.

### C-081 — A button on a clickable row (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **A click on a button is not a click on its row** (`ui::on_row`). "×" by a recent project
    opened the project instead of taking it off the list, and "+" by Commands, Events and
    Code folded the section.
  - **The Discord guide is centred**, as the wizard is, since it has the whole window.

### C-080 — What driving the app on Windows found (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **rust-analyzer that stops on its own** starts again when it ran for at least a minute;
    otherwise Logs say so, and the next code tab opened starts it. The same after a start
    that failed. Open code tabs move to the new one.
  - **Properties drawn before they hear of a change** no longer crash when their node is
    gone. The driver draws in that order after an undo.
  - **Ctrl+K finds the user's code files** by their path in `src/`.
  - **A language switch** also reaches the state of the private Rust in Settings, and a
    wizard step skipped with something left to install is not marked as done.
  - **Project files with a byte order mark**, as Notepad and PowerShell may save them, open.
  - **Checked for real on Windows**, in folders of their own: installing the private Rust
    (31 s), a first bot build (70 s) and a rebuild (6 s), and rust-analyzer's help.

### C-079 — Logs draw the end of a long log, and Windows is measured (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **Logs draw the last 500 lines** of the 5000 kept, since each line takes time on every
    frame. "Show earlier lines" above them adds 500 more and keeps the place. "Copy
    everything" still copies all. A virtual list was not taken: a selection could not span
    lines that are not drawn.
  - **Lines dropped from the start** no longer move the ones being read.
  - **The Task Scheduler's messages** are read in the console's code page, so they are not
    garbled in Polish. It takes one more feature of `windows-sys`, which D-206 allowed.
  - **Measurements on Windows** are in `docs/PERFORMANCE.md`; all fit the budgets of D-038.
    The time on a CPU is printed only on Linux, which can tell it.

### C-078 — What random graphs and a second reading changed in the generated bot (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **A test makes 150 random graphs** that validation finds nothing wrong in, of every
    built-in node, and compiles the bot of them. CI runs it with "generated bot compiles",
    and `RUSTBOT_SEED` tries other graphs.
  - **The bot's own reactions start nothing,** as its own messages do not (D-093): a graph
    that answers a reaction with a reaction would run for ever.
  - **A "Reply" that two wires lead to** may run twice, so it follows up the second time.
  - **"Send a DM"** goes to "error" also when its user option was not given, as the other
    actions do (D-082).
  - **A first answer after a wait of 3 seconds or more** is a warning in Problems, next to
    the one of D-089. Only typed waits count, not how long an action takes.
  - **A click that waits and is never replied to** is answered at once, since Discord takes
    that only within 3 seconds. Other clicks are still answered last, so a failure shows.
  - **`{message}` is the text of the message** also in "Edit message", "Create thread" and
    "Add a reaction". They read the message's ID instead.
  - **`{{` and `}}` are single braces** also in a text without variables.
  - **Names that Windows keeps for devices,** such as `/aux`, get the file and module
    `aux_command`.
  - **A form's fields `a-b` and `a_b`** are two variables, and one named `m²` works.
  - **Broken generated code** is an error that names its file, not a crash of the app.

### C-077 — What the second review changed in running, hosting and releasing (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **The bot of Run ends with the app,** also in a crash. On Windows it is in a job object
    (D-206). On Linux the next Run stops the copy that was left, which it finds by its
    program in `/proc`.
  - **A hosted bot stops only once its new build is beside it,** and starts again when the
    update fails. Code edited during the build shows as out of date.
  - **Between this PC and Cloud** (D-173), the bot leaves the old place last, once the new
    one has it built. Both questions come before anything is built or deleted.
  - **Run asks Cloud whether the bot runs** before it pauses it. While it is paused, the
    user cannot sign out, since nothing could start it again.
  - **A keyring that is missing and one that is locked** have texts of their own, which say
    what to do. On Linux the hosted launcher does not ask again after a refusal.
  - **The hosted log on Windows** is started anew at 1 MB while the bot runs (C-037).
  - **The systemd unit** does not try again when the app is gone (exit status 203). A folder
    name systemd cannot run a program from is refused with that reason.
  - **The Windows installer** starts the hosted bots again also when the update failed or
    was cancelled.
  - **The Publish job can run again** after a step failed, and never runs when the workflow
    is started by hand (D-149).

### C-076 — What the second review changed in the interface (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **Leaving a project saves everything first,** the code tabs too: opening another one,
    closing this one and closing the window. When something cannot be saved, the app asks
    before it is lost.
  - **A wire is taken off by its end at an input.** Dropped on another input it joins
    there, and on the empty canvas it is gone. Problems says so.
  - **A node moves only after 4 px,** so a click is no undo step. Holding an arrow key is
    one undo step.
  - **"Variable" adds to the end** of a field the user has not been in yet.
  - **A token stays typed until it is stored,** in the guide, the bot settings and the
    Cloudflare step. Only a token Discord refused is cleared. The bot settings show what
    the guide stored.
  - **GitHub sign-in goes on after a failed poll,** and a repository that is gone, renamed
    or out of reach is named as that. No request follows a redirect with the token.
  - **The keyboard:** Enter opens the row the arrows are at in the project tree, and Tab
    and Enter open a problem.
  - **A new language reaches the open project's panels at once.** Their lists are known by
    their words, so they are made again.
  - **Only one installation of Rust runs at a time** (D-017). Another one, also from a
    second window of the app, waits for it and deletes nothing.
  - **Cargo runs in the disk's root folder** (D-062), so `~/.cargo/config.toml` does not
    change a bot's build either.

### C-075 — Discord's markdown in the preview, and clearing the build cache (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **"Preview in Discord" (D-224) draws the markdown Discord does:** bold, italic,
    underline, strikethrough, spoilers, code, headings, lists, quotes and small lines. An
    embed's title has only the marks within a line, and its footer none. A heading keeps
    the text's size. Links are drawn since C-078, but not in a title or a footer.
  - **Settings shows the size of the build cache and clears it,** after asking. It empties
    the bots' shared target folder (D-063) and rust-analyzer's (D-178), which grew without
    end. Built and hosted bots are elsewhere and stay. While cargo holds its lock, nothing
    is removed.

### C-074 — The node list, and what else the full review changed (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **The node list (D-067) is gpui-kit's `Command`.** It shows every node, not the first
    12, in the groups Triggers, Actions, Logic and Data, with their icons and colours. A
    line under the list says what the highlighted node does. The arrows, Enter and Escape
    work, and the search also reads the descriptions; the group with the best answer comes
    first. Triggers are offered only when the graph has none.
  - **Renaming a command's option or a form's field** changes it in the nodes that use it,
    as renaming memory does (D-109), in the same undo step. A name that is half typed, or
    taken by another option, waits. When another form in the graph has a field of the same
    name, its uses are left alone.
  - **Any change after an undo is a step of its own.** Typing on in the same field used to
    leave the redo in place, and it then lost what was typed.
  - **Ctrl+X** cuts the selected nodes. A trigger stays, as with Delete.
  - **Logs** follow new lines only while the end is in view, and a button leads back to it.
    "Copy everything" is in the panel's toolbar.
  - **Escape** gives up a name being typed in the project tree or for a new variable.
  - **Removing a plugin** asks first, since bots with its nodes stop building.
  - **Settings measures Rust again** when it is opened again and after the wizard.
  - **The user's own build settings** (`RUSTFLAGS`, `CARGO_BUILD_TARGET`, a compiler
    wrapper) do not reach cargo and rust-analyzer: they moved the built bot elsewhere, or
    broke the build.
  - **The Discord checks** of the guide end after 30 s, and an older answer cannot replace
    a newer one.

### C-073 — What the full review fixed first (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **Reported in Problems, before the build:** a loop in a graph; a number that is not
    finite (`inf`, `1e999`); a command name or a text Discord refuses, such as a
    description over 100 characters; an address that is not `http` or `https`. Each of
    them stopped the generator or the bot at its start before. Two graphs with the same
    command name are refused when code is generated.
  - **Loops end the check too:** what a node may use is now what every way to it has run,
    kept per node and joined, not one way at a time. The time no longer grows with the
    number of ways, and a loop in a foreign project cannot hang the app.
  - **Memory:** renaming a variable also changes it in "Cooldown", "Ranking" and the
    inputs of custom code. A number that starts with something else starts at 0.
  - **A command is shown by the name in its node,** as Discord shows it, in the tabs, the
    tree, Problems and the search. The file keeps the name it was made with.
  - **The last lines of a bot that ends** reach Logs before its exit does.
  - **An interrupted Rust installation** no longer counts as one: rustup writes its
    manifest last, and without it the folder is removed and installed again.
  - **Publishing to the Cloud** checks the graphs first, as Run and export do.
  - **Recent projects on Windows** are kept as `C:\…`, not `\\?\C:\…`, so each is listed
    once. Older entries are changed when the settings load.
  - **The status bar** says when Rust is not installed, and leads to Settings.
  - **Escape** closes the search at once, also with something typed.
  - **The user's own code** is saved through a temporary file and a rename.

### C-072 — gpui-kit 1.1.0 on the official GPUI (D-234)
- **Date:** 2026-12-22
- **Choice:**
  - **The version:** 1.1.0 of 2026-12-21, the newest. From 1.0 on, the Kit's own API
    follows semantic versioning, and it moves to a new GPUI only in a minor release.
  - **The backend:** the Kit's default, which is now Zed's official `gpui` 0.3.0 instead
    of the `gpui-pre` snapshots. Any gpui-based crate must use that version (D-042). The
    other backend, GPUI Fast, is an open question for the owner.
  - **What changed in the app:** the window opens asynchronously. If it cannot open, the
    app says so and exits with 1. The two backends agree on `wgpu` 31.0.1, so the pin of
    C-010 is gone.
  - **Looking at the app on Windows:** `shots` (C-057) needs a headless renderer, which
    GPUI has only on Linux and macOS. The Kit's new `driver` feature clicks, types and
    takes screenshots in the real app instead. It is turned on only on the command line,
    never in a release. `RUSTBOT_FOLDERS`, read by debug builds only, keeps the app's
    settings and data in another folder meanwhile. The commands are in `CLAUDE.md`.

### C-071 — Hosted bots on Windows really stop (D-206)
- **Date:** 2026-12-22
- **Checked:** on Windows 11, `schtasks /End` ended only the launcher, in 3 rounds of 3.
  The bot stayed online after Stop, a pause for Run and Remove, and Update could not
  replace its running program.
- **Choice:**
  - **The job:** `--host` puts itself in a job object with "kill on close" before it
    starts the bot. The handle is never closed, so the bot ends with the launcher however
    that ends. `windows-sys` 0.61 is the version gpui already builds. Its `unsafe` calls
    are only in `rustbot_runner::job`.
  - **Waiting:** Windows takes about a second to end the launcher. So Stop, a pause,
    Update and Remove wait, for up to 10 s, until nothing uses the hosted files.
  - **The state:** it comes from `schtasks /Query … /FO CSV /V`, at about 20 ms of CPU
    time. PowerShell took over 2 s of it every 5 s while a project was open.
  - **The installer:** an update stops the hosted bots that run, since their launcher is
    the program it replaces, and starts the same ones afterwards. Uninstalling stops them
    before it removes their tasks. The release workflow tests both with a stand-in bot.

### C-070 — How emoji are drawn as SVG images (D-229)
- **Date:** 2026-12-10
- **Choice:** `emoji.rs` finds emoji itself, with no dependency. It looks for characters
  shown as emoji by default (Unicode's `Emoji_Presentation`), others followed by U+FE0F,
  keycaps, flags, skin tones and parts joined by U+200D. Characters shown as text by
  default, such as a bare ⚠, are left to the text renderer. gpui still makes room for an
  emoji it leaves blank, so each one is painted into that room as an SVG of the emoji, in
  "Noto Color Emoji" or the other emoji fonts gpui's SVG renderer tries on Linux. Each
  emoji is drawn once per size and scale, and kept. A wrap point that gpui places at the
  end of the upper line holds an emoji that starts the lower one. Only on Linux, where the
  bug is: other systems draw emoji in text. Used in node summaries, the Discord preview,
  template cards and search results.

### C-069 — The vivid palette's colours (D-230)
- **Date:** 2026-12-10
- **Choice:** The owner approved these from screenshots before and after:
  - **Dark:** panels `#181b21`, the editor and the active tab `#121419`, raised `#232731`,
    nodes and popovers `#1f232b`, borders `#2a2f3a`, text `#f1f3f7`, muted text
    `#a3abb9`, the accent `#3b82f6`;
  - **Light:** panels `#f5f7fb`, the editor `#eaeef5`, nodes white, borders `#d3d9e3`,
    text `#0e1116`, muted text `#4b5466`, the accent `#1d6bf3`;
  - **Category colours,** dark then light: amber `#ffb224`/`#e88c00` (triggers), green
    `#36d07a`/`#12a150` (actions), cyan `#22c3ee`/`#0aa2c0` (logic), violet
    `#c77dff`/`#a43ef0` (data), red `#ff5d5d`/`#e5323e`;
  - **Node headers** take 30% of their category's colour (16% before), with a line under
    them at 60%, both close up and far out (`HEADER_TINT`, `HEADER_LINE`).

  The syntax colours of the code editor are unchanged.

### C-068 — Screenshots in the README
- **Date:** 2026-12-06
- **Choice:** At the owner's request, four screenshots in `docs/screenshots/` show the
  progress in the README: the editor on the moderation template's `/warn` with the
  Discord preview, the start page, the search and Settings. They are in English, at
  2560×1600, about 1.3 MB in all. The `showcase` group of the `shots` test renders them,
  so they can be made again after a change to the look.

### C-067 — Problem marks are kept between frames (D-038)
- **Date:** 2026-12-06
- **Choice:** The editor keeps the open graph's problem marks, and checks the graph again
  only when it, the memory or the plugins changed. The registry comes only from the
  plugins and the memory. It compares them with what it checked last, as
  `AppState::generated` does for the code. The validation walks in `rustbot-core` look
  edges up by the node they leave. A 501-node graph went from p50 13–15 ms a frame to
  7.6–7.8 ms (`docs/PERFORMANCE.md`).

### C-066 — The search (D-224)
- **Date:** 2026-12-01
- **Choice:**
  - **Opened** with Ctrl+K anywhere, or from the field in the toolbar and on the start
    page. Escape or a click outside closes it, and what had the focus gets it back.
  - **It finds** commands and events, nodes by their name, the graph they are in and any
    text they hold, and the actions that can be done now; on the start page, recent
    projects and templates. Several words may be in different places: "ban reply".
  - **Order:** names that start with the query, then names that have it, then texts. At
    most 40 nodes are listed, and none before something is typed.
  - **More shortcuts,** shown in the mock-ups: Ctrl+O opens a project, unless the bot runs
    or builds, and Ctrl+, opens Settings.
  - The icons of Run and Hosting are 14 px: gpui-kit's large button draws them bigger than
    its text.

### C-065 — Settings, the marketplace, the wizard, the guide, Problems and Logs (D-222)
- **Date:** 2026-12-01
- **Choice:**
  - **Pages:** Settings, the marketplace and the Developer Portal guide are made of the
    same parts in `ui.rs`: a page on the canvas's colour, headings, and framed lists of
    rows.
  - **Marketplace:** an icon for each kind of item, quiet "Install" buttons and a blue
    "Update". Loading, no network and nothing found each have their own note, and no
    network a button to try again.
  - **Wizard:** its steps are listed on the left, with the ones done ticked.
  - **Guide:** a step is ticked once Discord confirms it, and grey until its turn.
    Icons replace "✓", "✗" and "•".
  - **Problems:** each has an icon, and its place on the right. The list scrolls; before,
    the lines below the panel's edge could not be reached.
  - **Status bar:** warnings are counted beside problems. With warnings alone, it said
    "No problems" while the panel listed them.

### C-064 — The start page (D-222)
- **Date:** 2026-12-01
- **Choice:**
  - **Left side:** "New project" and "Open project", then the pages Projects, Marketplace
    and Settings, which open on the right without leaving it. At the bottom, whether
    Rust is ready; if not, a click opens the wizard at that step.
  - **Recent projects:** name, folder, what the project has and when it last changed, as
    time passed ("3 h ago"), since the app has no time zone data. An × under the pointer
    takes a project off the list; its folder stays. They are read in the background.
  - **Templates** are on the same page, and "New project" shows them alone (D-115).
  - **Left out of the mock-up:** the search field, since the list has at most 8 projects,
    and "From a template file…", which is not a function the app has.

### C-063 — The preview in Discord (D-224)
- **Date:** 2026-12-01
- **Choice:**
  - **Where:** "Preview in Discord" in the inspector, for the four message nodes and for
    a command. It follows a short form. Under a long one it stays in view, in at most
    half of the panel, while the form scrolls. It can be folded.
  - **A message** has the bot's name with Discord's "APP", its text, embed, buttons and
    menu, in Discord's dark or light colours like the app's theme. A reply in a command's
    graph shows who used the command, also when only a click leads to it. A private reply
    says "Only you can see this", and an edited message ends in "(edited)".
  - **A command** is drawn as Discord lists it: `/name`, its options, required ones
    brighter, and its description.
  - **Examples:** names and mentions of the author, the server, the channel and the
    user, channel and role options show as example names ("@Sam"), and the line below
    tells which: "Example: target = @Sam". Any other variable shows as its `{path}`.
  - **Left out:** pictures, since the app fetches none (D-060), and Discord's markdown,
    which shows as typed.

### C-062 — The inspector's form (D-222)
- **Date:** 2026-12-01
- **Choice:**
  - **Header:** the node's icon in its category's colour, its title (14 px, semibold) and
    one sentence on what it does (`about-core-*`, written for every built-in node). A
    command says how it is called: "Runs this graph when someone uses /ban on a server".
    The bot's settings get the same header.
  - **Fields:** names are 12 px, medium and muted, over what is typed in. Switches replace
    checkboxes, with the name on the left of the panel and the switch on the right. Every
    select says "Choose…" ("Wybierz…") until set, since gpui-kit's "Please select" has
    no Polish.
  - **Sections:** Embed and "Buttons and menu" open from a 34 px header across the panel,
    under a line, with an arrow and, at the end, "none" or how many buttons and menu
    options there are.
  - **Lists:** a command's options, buttons, menu options, form fields and code inputs
    have a header with their name, how many there are and "+ Add". Each item is a card,
    and a bin with the tooltip "Remove" deletes it. A text field's variable menu is
    "{} Variable".
  - **Bot settings:** "Save" sits beside the token, buttons are as wide as their text,
    and Hosting, RustBot Cloud and GitHub are titled parts under a line (`ui::group`).
  - **Message fields:** a message's text and an embed's description take 3 to 12 lines
    and grow with the text. In every field that takes variables, each `{…}` is one chip,
    drawn as on the nodes. A chip moves and deletes as one, and the field keeps `{path}`
    as its text.
  - **Scrolling:** the form scrolls when it is taller than the panel.
  - **Problems:** a problem says where it is as "/ban › Reply" instead of "ban: n4", and
    names a field as the node does ("Reason", not `reason`).

### C-061 — The canvas's nodes, wires and controls (D-222, D-224)
- **Date:** 2026-12-01
- **Choice:**
  - **Nodes:** 190 px wide with 8 px corners. The 30 px title sits on a 16% tint of the
    category's colour and shows an icon for what the node does, such as a gavel for
    "Ban", or else its category's (`summary::icon`). Reactions get a heart, since the
    icon set has no smile. A command's title is `/name`.
  - **Lines (D-224):** under the title, up to three 16 px lines come from the fields that
    differ from a new node's, in the form's order (`summary.rs`):
    - a message or a description shows its first line, ending in "…" when more follow;
    - other fields show as "Name: value", with the name cut before the form's hint
      ("Reason (audit log)" becomes "Reason");
    - variables, and `{…}` in texts, are chips with their path, as typed in templates;
    - a switch that is on gets a check mark, a command's options are chips, and buttons,
      menu options, form fields and code inputs are counted;
    - colours are left out.
  - **Pins:**
    - the first "run" input and a lone flow output sit in the title, unnamed;
    - the others are named, in 20 px rows under the lines;
    - a pin is a 10 px ring, filled when wired;
    - flow pins and their wires are grey, and the selected nodes' wires take the accent.
  - **Selection:** a 2 px accent ring, 4 px outside the node, so that a problem's red or a
    warning's orange border still shows.
  - **Controls:** "Add node" is an outlined button with a plus. The zoom control is one
    pill: −, the zoom in percent, +, then Fit as a frame icon.
  - **Node picker:** in the canvas's lower half it opens above the pointer. It stays
    inside the canvas and scrolls its list when there is little room.
  - **Names:** "Change memory by" becomes "Change memory" ("Zmień w pamięci"), since the
    node shows the amount.
  - **Templates:** nodes in a column are 150 px apart, and further below a tall node, so
    that no node covers another.

### C-060 — The project tree (D-222)
- **Date:** 2026-11-30
- **Choice:**
  - **Rows:** each is 26 px. A section has a fold arrow, an icon and, at its end, how many
    it holds:
    - "Bot" a robot;
    - Commands a slash in a square;
    - Events a lightning bolt;
    - Memory a database;
    - "Code (src/)" a code file;
    - the generated code a lock, since it is read-only.

    Items sit under their section's name, a long name ends in "…", and a variable shows
    its type.
  - **Folds:** a folder opened or closed by hand stays so while the tree is made again.
    A variable's uses (D-109) and the generated code start closed, one click away.
  - **"Bot"** shows a warning sign, with "No token is saved yet." as its tooltip, while the
    keyring has no token. It is read when the bot settings first look and when a token
    is saved. When the keyring cannot be read, nothing is shown.
  - **"+"** is a quiet icon with a tooltip: "New command", "New event", "New file".

### C-059 — The toolbar, the status bar and the type scale (D-223, D-224)
- **Date:** 2026-11-30
- **Choice:**
  - **Type scale:** text is 13 px, secondary text 12 px and labels 11 px, all in rems
    so that they follow the font size setting (`ui.rs`). gpui-kit's own small sizes are
    made for 16 px: at 13 px, its `text_xs` is 9.75 px.
  - **Toolbar, left to right:**
    - the project's name opens a menu with "Open project…", the recent projects and
      "Close project". These wait while the bot runs or builds;
    - undo and redo, then "Saved", "Saving…" or "Not saved, see Logs";
    - the bot's state as a dot and a word, with hosting and Cloud after it. In a narrow
      window these are cut short first;
    - Run, or Stop while the bot runs. While it builds, Run shows a spinner;
    - "Hosting ▾" holds what the toolbar offered before, under the same conditions:
      export always, hosting on this PC while the bot is not hosted, and Cloud while
      signed in and not published. "Bot settings" comes last;
    - the marketplace and Settings, as icons with tooltips.
  - **Status bar:** the problems with a check or a warning icon, then Logs and the Rust
    version. The language moved out, since the setting is in Settings.
  - **Panels:** the tree and Properties draw a header with their name in capitals,
    instead of the dock's title bar and its empty "···" menu. A closed bottom panel takes
    no space, since the status bar opens it. Tabs that close (code, Settings,
    Marketplace) show ×.
  - **Icons:** Cloud, Server, Store and Terminal are added from gpui-kit's Lucide set
    with its `icon_assets!`, so nothing new is added to the dependencies. The hosting and
    Cloud labels lose their ⌂ and ☁ signs, since their text names the state.

### C-058 — The app's own themes (D-222)
- **Date:** 2026-11-30
- **Choice:**
  - **Where they live:** "RustBot Dark" and "RustBot Light" are built into the app from
    `themes/rustbot.json`. They are applied directly, not through gpui-kit's theme
    registry, which drops every theme it did not load from a folder whenever the user's
    themes change.
  - **gpui-kit's themes:** its "Default Dark" and "Default Light" are no longer offered,
    and a setting that names them gets the app's themes instead.
  - **Contrast:** every text colour has at least 4.5:1 on the surfaces it is used on
    (WCAG AA), white on the accent included.
  - **Node categories:** triggers are orange (the theme's yellow), actions green, logic
    cyan and data magenta. Blue is left to the accent.
  - **The canvas** is the background, 22% darker in a dark theme and 4% in a light one.
    The active tab and the code editor have the same colour.

### C-057 — The app is looked at in pictures rendered without a window (D-221)
- **Date:** 2026-11-30
- **Choice:** the ignored test `shots` renders every screen to PNG files with gpui's
  headless renderer, so the UI is judged on what the app draws, in both themes and
  languages and at several window sizes. It needs no new dependency. It refuses to run
  with a session bus, so it cannot reach the keyring, and it uses a temporary folder for
  projects and settings.
- **Found with it:** the app never registered gpui-kit's assets, so no component icon was
  drawn (select chevrons, check marks, the dock's buttons). `main.rs` registers them now.

### C-056 — How several selected nodes behave (D-220)
- **Date:** 2026-11-30
- **Choice:**
  - **Properties:** with several nodes selected, Properties shows the one clicked last,
    as Blender shows its active object. A box selection of several shows none.
  - **Clicks:** a click on one of several selected nodes, without dragging, selects it
    alone, as in Figma.
  - **Clipboard:**
    - copying keeps nodes in the app, not the system clipboard, so no text from
      elsewhere is pasted into a graph;
    - triggers are left out, since a graph has one;
    - only the wires between copied nodes come along.
  - **Paste position:** Ctrl+V puts the nodes at the pointer when it is over the canvas,
    and else 40 px below and right of the originals. Ctrl+D always does the latter, and
    keeps the clipboard.

### C-055 — Where the UI ergonomics put things (D-215–D-217)
- **Date:** 2026-11-30
- **Choice:**
  - **Toolbar:** it spans the window above the dock, not only the editor, so Run stays
    in reach while a code tab or Settings is in front.
    - Run is the primary button and Stop the danger one.
    - Export, Host and Publish are outlined, followed by the bot's state.
  - **Bottom panel:** 180 px when open. The status bar's "Logs" and "Problems: N" open
    and close it on their tab.
  - **Canvas:**
    - zoom 30–200%;
    - a graph opened for the first time is fitted only if it does not fit at 100%, and
      fitting never zooms in past 100%;
    - F and "Fit" fit the graph.

### C-054 — The economy template, and Fluent checked in templates
- **Date:** 2026-11-30
- **Choice:**
  - **`economy` 1.0.0:**
    - memory per member: `coins`, `last_daily` and `last_work`;
    - `/balance` and `/top` (ranking of 10);
    - `/pay` refuses 0 or less and more than the balance;
    - `/give` needs Manage Server;
    - `/daily` gives 100 once in 1440 minutes, and `/work` gives a random 10–50 once
      in 60.

    Amounts are numbers, so they may have decimals.
  - **Fluent:** a template whose texts Fluent cannot fully read is refused. A line after
    a message's first must be indented, and a broken one used to be dropped quietly.
  - **App version:** the index has no "needs app version" field. The economy's
    description says it needs the two new nodes. See "Open questions".

### C-053 — The "Random number" and "Cooldown" nodes
- **Date:** 2026-11-30
- **Choice:**
  - **`core.random`** (Data):
    - `min` and `max` are numbers or templates, so 0, negatives and
      `{memory.x}` work, unlike a number field. Typed-in ones must be numbers.
    - It gives `{random}`, a whole number from the lower to the higher, both included,
      rounded. The order of the two does not matter.
    - The generated code calls `fastrand::i64`. A bot that uses the node gets
      `fastrand = "2"`, unless a plugin already asks for `fastrand`, whose requirement is
      kept (djs-rs brings 2.x anyway).
  - **`core.cooldown`** (Logic):
    - `variable` is a number memory variable that keeps the Unix time of the last
      "then". `user` is whose it is, empty for who started this. `minutes` is from 1 to
      43200 (30 days).
    - "then" when the time has passed, which also stores now; "waiting" otherwise. Its
      scope is the variable's, e.g. per member.
    - `{cooldown}` is the whole minutes left, rounded up, 0 on "then", and known on both
      outputs.
    - Two runs at the same moment may both pass; that is accepted for a game's
      cooldown.

### C-052 — The first marketplace templates
- **Date:** 2026-11-30
- **Choice:**
  - **Where they live:** `tickets`, `verification` and `suggestions` 1.0.0 are in
    `items/templates/<id>/1.0.0/<id>.json` of the marketplace. Their texts are their own
    `tpl-<id>-…` keys (D-201), so each has its own "failed" text.
  - **The buttons always work (D-097):**
    - the ticket panel and its "Close", and the verification panel, keep working after
      the bot restarts;
    - "Close" deletes `channel`, the channel it was clicked in.
  - **Close and permissions:** "Close" has no permission check, so it warns that a
    member without Manage Channels can reach it. That is on purpose: only the member and
    the staff see the ticket channel, and the member may close their own ticket.
  - **Left for the user to fill in:** the ticket category and the staff role, the
    verified role, and the suggestions channel.
  - **The check:** `marketplace_templates_compile` (ignored, `RUSTBOT_TEMPLATES`) reads
    each file, fills the empty IDs, needs no problems, prints the warnings, and builds
    the bot with clippy `-D warnings`.

### C-051 — Fixes from the review of phases 5–7, 10 and 11 (D-205)
- **Date:** 2026-11-30
- **Choice:**
  - **One token online once (D-141):**
    - after Stop, the hosted copy starts again only once the test bot has exited;
    - "Start" under hosting is refused while Run is testing, also when the hosted copy
      was already stopped when Run began;
    - when the app quits while a Stop is still in progress, the hosted copy is left to
      start at the next login.
  - **Hosting:**
    - the service runs the app's path without Linux's ` (deleted)`, which it has after a
      package upgrade replaced the program while it was open;
    - the 5 s check of whether the hosted copy is up to date uses
      `AppState::generated`.
  - **Windows log:** a line still being written when following starts waits for its
    end, and a rotation drops the old file's unfinished line.
  - **Start:**
    - arguments are read with `args_os`, so a project path that is not UTF-8 opens;
    - with no home folder, settings are not kept and no themes folder is made, instead
      of both landing in the current folder.
  - **License:** the pick is mapped back by its label as the list made it, so "None"
    in another language is still none.
  - **Open, for the owner:**
    - whether `schtasks /End` leaves the bot running on Windows (it needs a real PC);
    - the system language on Windows, which needs a new dependency.

### C-050 — Fixes from the review of phase 4 (D-205)
- **Date:** 2026-11-30
- **Choice:**
  - **Code tabs:**
    - a tab never saves over a file it could not read, e.g. one that is not text;
    - "Create function" saves the code tabs first and adds the function after them;
    - an open tab with nothing unsaved shows the file again when it changed on disk.
      Reloads and the generated view tell rust-analyzer the new text.
    - opening a tab again retries code help, as "help-waits" says.
  - **"Custom code":** with "error" wired, the inputs are made inside the call
    (`async { … }`), so one that fails, e.g. no server in a DM, goes to "error" as an
    action's does (D-082).
  - **Code generation:** one function called by several "Custom code" nodes with other
    input types or another result is reported (`FunctionClash`), not left to rustc.
  - **Run:** a project with "Custom code" and no `src/lib.rs` is stopped before the
    build, with a hint to "Create function".
  - **Texts:** the start of rust-analyzer and the code file errors the user sees are in
    Fluent.
  - **Left as they are:**
    - rust-analyzer's own error texts, which reach only the editor's help;
    - no `didClose`, since a tab is kept for the session.
  - **Generated code for showing:** `AppState::generated` keeps the last output, and
    makes it again only when the graphs, the manifest or the plugins changed. The
    project tree and the generated tabs use it. A drag changes the layout on every
    frame, and generating the D-038 project takes 25 ms in release, more than a frame.

### C-049 — Fixes from the review of phases 8–14 (D-205)
- **Date:** 2026-11-30
- **Choice:**
  - **Send:** "Send" reads `src/` after the code tabs have saved (`App::defer`), so the
    commit has the code the editor shows.
  - **Empty repositories:** a send to an empty repository goes on from a commit with no
    parents and only `.gitignore`, which is what an earlier send that failed partway
    leaves. Any other commit is still never overwritten.
  - **New repositories:** "Create repository" waits up to 10 seconds for GitHub's first
    commit, so the link starts from it.
  - **Cloudflare:**
    - the account lookup has its own error message, and never goes through GitHub's
      errors, which sign out on some messages;
    - the Dockerfile builds without `--locked`, because a `Cargo.lock` older than the
      manifest (e.g. before a plugin added a crate) would fail every deploy.
  - **Marketplace:** it never replaces or removes a file it did not install.
  - **Plugins:** the plugin host is made at start, which takes under a millisecond, so a
    plugin can be installed while the others still compile. The install warning names
    nodes from the plugin's own texts, each as `Name (id)`. Everything the plugin wrote
    in the warning (its name, version and node names) becomes one short line, without
    control or bidi characters, so it cannot fake the warning's own text.
  - **Projects:** opening a project refuses a `bot.package` that is not a Cargo package
    name (letters, digits, `_` and `-`, at most 64). It names files and folders of
    exports, so a project from elsewhere could otherwise lead writes out of the chosen
    folder.

### C-048 — How the marketplace works in the app
- **Date:** 2026-11-29
- **Choice:**
  - **The index:** it is read from
    `raw.githubusercontent.com/kotoanidev/rustbot-marketplace/main/index.json` as
    `{ "schema": 1, "items": [...] }`, at most 4 MB.
    - An item has `kind` (`plugin`, `template` or `theme`), `id`, `name`, `author`,
      `version`, `description` (by language, `en` always), `url`, `sha256` and `size`.
    - An item this app cannot read, e.g. of a later kind, or one that breaks the rules
      is left out, so old apps keep working when the index grows. Unknown fields are
      ignored.
    - A schema other than 1 asks for a newer app.
  - **Files:** a file is allowed only at
    `https://github.com/<owner>/<repo>/releases/download/<tag>/<file>` or
    `https://raw.githubusercontent.com/<owner>/<repo>/<ref>/<path>`, with no `..`,
    query or user part (D-203). It must have exactly `size` bytes and the `sha256`.
    Plugins may be up to 64 MB, and templates and themes up to 1 MB.
  - **Installing:**
    - a plugin gets the same warning as "Install from file…", and its id must be the
      entry's;
    - a template must parse (D-201) with the entry's id, and goes to
      `<data dir>/templates/<id>.json`;
    - a theme must parse as gpui-kit's theme set, and goes to
      `<config dir>/themes/<id>.json`, where the theme watcher picks it up.

    `<data dir>/market.json` keeps each installed item's kind, id, version and SHA-256.
  - **Status:**
    - "Installed" when the item is there with the index's SHA-256;
    - "Update" when the marketplace installed another version;
    - "You already have one with this id", with no buttons, when the item is there but
      not from the marketplace, e.g. the user's own theme or a plugin from a file. The
      marketplace never replaces or removes such a file (C-049);
    - "Install" when it is not there.
  - **The tab:** "Marketplace" opens from the status bar and the welcome screen. It
    fetches the index when it is first made and on "Refresh", never at start (D-200).
    It has filters, a search over name, author, id and description, and one
    Install or Remove at a time.

### C-047 — How the app keeps plugins
- **Date:** 2026-11-29
- **Choice:**
  - **Where:** installed plugins are `<data dir>/plugins/<id>.wasm`, beside the private
    Rust. They load in the background after the window opens, so the first frame does
    not wait for wasmtime to compile them (D-038). A project opened earlier gets their
    nodes once they are in.
  - **Settings, "Plugins":** lists each plugin with its id, node count and crates, with
    "Remove". "Install from file…" reads the file, shows its nodes and crates under a
    warning that its code goes into the bots with their token, and on "Install" copies
    it in. Installing a plugin whose id is installed replaces it. A file in the folder
    that is not a plugin is listed with why. Plugin files are at most 64 MB.
  - **Texts:** a plugin's English and Polish Fluent texts are used only for its own
    keys, `node-<id>-…` and `prop-<id>-…`, and the app's own texts come first.
  - **Code:** the app answers codegen's `Plugins` trait. A plugin is a pure function of
    a node (D-189), and the project tree and code view generate often, so each answer
    is kept, with up to 1000 kept before they are all forgotten.
  - **Numbering:** the plugins phase is phase 13 in `ROADMAP.md`, since phase 11 is
    Windows and 12 the Cloud pilot.

### C-046 — What the plugin host allows
- **Date:** 2026-11-29
- **Choice:**
  - **Every call runs in a fresh store:** a new instance with an empty WASI, where TCP,
    UDP and name lookup are switched off too. The compiled component is kept, so a
    call costs one instantiation. The store's limits are:
    - 2·10⁹ units of fuel, about a second;
    - one linear memory of at most 64 MiB, with 16 instances and 16 tables of
      100 000 elements;
    - 3 seconds in all, waiting included, since fuel does not count a WASI sleep.

    The call runs on async wasmtime, so on the time limit it is dropped together with
    whatever it waits on. Busy code yields every 10⁷ units of fuel, so the limit holds
    for it too. A plugin that loops, grows or waits forever fails with "the plugin
    failed". The timer is `smol`'s, already in the tree (D-041).
  - **`describe` is checked before anything else uses it.**
    - The id is lower-case letters, digits and `_`, and `core` is taken.
    - Each node type is `<id>.<name>`, an action with exactly the pins `run`, `then`
      and `error`.
    - Its props are text, numbers, switches or choices.
    - It gives at most one variable, a text or number named `<id>.<name>`.
    - Its intents are upper-case names, and it asks for no permission (yet).
  - **Crates (D-191, D-195)** need a crates.io name, a full semver version (the lowest
    one) and plain feature names, so nothing a plugin says can reach outside its line
    of `generated/Cargo.toml`.
  - **Code** from `generate` is at most 1 MiB.
  - **Tests:** the host's tests build the example and a hostile plugin. The hostile one
    tries to read, write, connect, read the environment, loop, take 1 GiB and sleep
    for an hour, and must fail at each. CI installs `wasm32-wasip2` for them.

### C-045 — How Cloudflare deploys are made
- **Date:** 2026-11-29
- **Choice:**
  - **Setting up:** inside the GitHub section, once the project is linked. The user
    pastes a Cloudflare API token, made from the "Edit Cloudflare Workers" template. The
    app reads the first account the token reaches, asks before the bot token leaves the
    PC, and seals three Actions secrets: `CLOUDFLARE_API_TOKEN`,
    `CLOUDFLARE_ACCOUNT_ID` and `DISCORD_TOKEN`. The Cloudflare token is not kept on
    the PC. "Stop deploys" leaves the bot running on Cloudflare.
  - **The files a send carries** (D-185):
    - `.github/workflows/cloudflare.yml`: `cloudflare/wrangler-action` v3.15.0 with
      wrangler 4.169.1, on each push to the default branch. The actions are pinned to
      full commit SHAs and wrangler to an exact version, since they get the
      repository's secrets. They are updated on purpose in app releases;
    - a root `Dockerfile`: `rust:<RUST_VERSION>-trixie` builds `generated/`, with CMake
      for `voice`, and `debian:trixie-slim` runs it. The build follows the sent
      `Cargo.lock` without `--locked` (C-049);
    - a root `wrangler.jsonc`: one `lite` container at most, a SQLite Durable Object,
      and a cron trigger every minute;
    - `deploy/cloudflare/worker.js`: a Durable Object that starts the container when it
      is not running, sets the longest inactivity timeout, and looks again every minute
      from its alarm.

    The Dockerfile sits at the root so the build context is the repository whichever
    folder wrangler takes it from.
  - **The Worker** uses the runtime's own `ctx.container` API, so the workflow needs no
    npm package. The Worker name is the package with `_` as `-`.
  - **Known limits:** the bot's `data.json` lives on the container's disk, so its memory
    starts empty after a restart. The setup text says so. The Worker and the container
    settings follow Cloudflare's docs but have not run on a real account yet.
  - **No `rustbot-cloudflare` crate:** the deploy runs in Actions, so the app's own
    Cloudflare call is one account lookup, in `cloudflare.rs`.

### C-044 — How GitHub works in the app
- **Date:** 2026-11-29
- **Choice:**
  - **Where:** a "GitHub" section in the bot settings, below hosting and Cloud.
    "Connect GitHub" opens GitHub's device page and shows the code to type. The token
    goes to the keyring entry `github/token`, one for the whole app.
  - **Linking:** a new repository is named after the bot's package and is private by
    default. It is made with a first commit (`auto_init`). "Pick one of mine" lists up
    to 300 repositories the token can push to, recently changed first. Picking one that
    has commits asks first, as the next send replaces its files (its history stays).
    The link and the commit sent last are kept in `github.json` in the project's data
    folder (D-182).
  - **Sending:** the code tabs and the graphs are saved first. A send holds
    `project.toml`, `.gitignore`, `graphs/`, `generated/` as the graphs make it now
    with its `Cargo.lock`, and `src/` as an export takes it: no `.env` files, hidden
    folders or links. Other files in the folder are not sent. The commit message is
    typed above "Send", or "Update the bot". A repository that is still empty first
    gets `.gitignore` through the contents API, since the Git Data API needs a commit.
  - **Refusing:** when GitHub has commits that were not sent from here, the log says
    so and nothing is sent. Unlinking and linking again replaces the files after
    asking.

### C-043 — How code help works
- **Date:** 2026-11-24
- **Choice:**
  - **A copy of the project.** rust-analyzer works on a copy in the app's cache
    (`analyzer/<project id>/`), laid out as the source export: a root `Cargo.toml`,
    `generated/` and `src/`. rust-analyzer resolves a `#[path]` module only inside one
    package, so `generated/Cargo.toml` alone would leave the user's code out. The copy
    is written fresh at start, then follows each code save and each graph or
    `project.toml` save. It holds the files the app makes and, of `src/`, only `.rs`
    files. It has no `Cargo.lock` from the project, and rust-analyzer gets
    `linkedProjects` with the copy's manifest alone, so it never loads another
    `Cargo.toml` it finds. A project from elsewhere therefore cannot run a program
    through a `.cargo/config.toml`, a `rust-analyzer.toml`, a manifest with a build
    script, or pinned versions. `cargo check` runs only crates.io crates the app's
    manifest names, as for any bot made in the app. The user's modules are compiled,
    not run, and a module of a binary cannot define a procedural macro. This is why
    code help needs no trust prompt (D-064).
  - **rust-analyzer** is the rustup component of the private Rust. It runs from the
    toolchain's folder with `CARGO` and `RUSTC` set to the private ones, and with its
    own target folder (`analyzer-target`), so its `cargo check` never waits for a
    Run's build. That folder takes extra disk space.
  - **Asking:** once per opened project, when the first file in `src/` opens, and only
    when the private Rust is installed (the first Run installs it). "Not now" holds
    until the project is opened again.
  - **In the editor:** completion in `src/` files; hover, go to definition and
    diagnostics in every code tab. Positions are in UTF-32, as the editor counts
    characters, and snippets are off. Go to definition in another file of the project
    opens its tab at the place. A definition outside the project (djs-rs, std) is not
    shown yet.
  - **Problems** keeps listing graph problems only. rust-analyzer's errors show in the
    code tabs.

### C-042 — How the code editor works
- **Date:** 2026-11-24
- **Choice:**
  - **The tree** has "Code (src/)" with every file under `src/` and a "+" for a new
    module file (`points.rs`: a Rust name and `.rs`, not `lib.rs`), which starts with a
    note on `mod points;`. "Generated code" lists the files the graphs make now. A link
    anywhere in `src/` empties the list, as building refuses the project then (D-064).
  - **Tabs:** one closable tab per file in the dock's centre. A closed tab opens again
    as it was. "Create function" opens `src/lib.rs` at the new function.
  - **Saving:** a file is saved 0.4 s after typing stops, as graphs autosave, and also
    when the app quits and before Run, an export, hosting or publishing. The tab name
    shows "●" until then. If the file changed outside the app since it was read, the
    tab stops saving and offers "Reload", so nothing typed elsewhere is overwritten.
  - **The generated view** is read-only and follows the graphs as they change.
  - **Files** are read and written only under `src/`, through no link.

### C-041 — How "Custom code" works
- **Date:** 2026-11-24
- **Choice:**
  - **Inputs:** each has a Rust name, a type and a value. Text and numbers take a
    template. A user, channel or role takes one variable, written `{option.target}` or
    `option.target`, and a channel or role may be an ID. A server input is the server the
    graph runs on. The function gets them as `String`, `f64`, `UserId`, `ChannelId`,
    `RoleId` and `GuildId`, after `ctx: &djs_rs::Context`. A yes-or-no input is not
    offered yet.
  - **The result** is none, text (`String`) or a number (`f64`), and the nodes after it
    read it as `{code.<function>}`. The function returns `Result<…, HandlerError>`; an
    error goes to "error", or ends the handler as other actions' errors do (D-082).
  - **"Create function"** appends a stub to `src/lib.rs`, and makes the file with a
    header first. It does nothing when the file already has `fn <name>(`, and refuses a
    link in place of `src/` or `src/lib.rs`. The stub has `#[allow(unused_variables)]`
    and returns an empty result.
  - **`main.rs` includes the user's code** only when a graph has a "Custom code" node, so
    projects without one generate as before.
  - **The source export and Cloud** get a root `Cargo.toml` that builds
    `generated/src/main.rs`, with `autobins` and `autolib` off, so the user's `src/` is
    not taken for more targets. `rust-toolchain.toml` moves to the root. The user's
    `src/` goes along with plain files only: no links, no `.env` files and no hidden
    folders.
  - **"Out of date"** for hosting and Cloud now also covers the user's `src/`.

### C-040 — How the app talks to Cloud
- **Date:** 2026-11-24
- **Choice:**
  - **The address:** `RUSTBOT_CLOUD_URL` must be HTTPS. Plain HTTP is allowed only for a
    server on `127.0.0.1`, `localhost` or `[::1]`, for development, so a session or token
    never travels in the clear. The sign-in page must be HTTPS too.
  - **Connections:** each call has a new one and a 30-second limit, because Cloud closes
    a connection when it answers before reading the body.
  - **Polling:** while signed in and the project is open, the app checks the bot's state
    every 6 s and its backups every minute. While the bot is published, it fetches the
    logs every 2 s (D-172). The first page shows only the last 30 lines, as hosting does.
    A sign-in waits 10 minutes for the browser.
  - **Publishing:** the token is asked for, and sent, only when Cloud has none for the
    bot (D-161). After the build, a stopped bot is started. The build's log shows in
    the console when it fails.
  - **Signing out** revokes the session and forgets it. Published bots keep running.
    A session Cloud refuses is forgotten, and the user is told to sign in again.
  - **Backups** download to a file the user picks, named `data.json` by default.
---

## Open questions (to ask the owner when relevant)

- **GPUI Fast as the backend (C-072):** gpui-kit's other backend is one Cargo feature
  away. It is the Kit authors' GPUI with fixes and performance work. On Linux it draws
  emoji everywhere, also in text fields, where official GPUI leaves them blank with
  Fedora's font (D-229, gpui-kit#4267), and menus may reach past the window. Official
  GPUI is closer to the wider ecosystem and is the Kit's default. Switch, or wait for the
  fix in official GPUI?
- **Polish for gpui-kit's own strings (D-037):** gpui-component compiles its rust-i18n
  YAML into itself, so the app cannot add a Polish one at runtime. A few component
  strings, such as an input's context menu or "Search...", stay English. Contribute a
  Polish translation upstream to gpui-component, or ask gpui-kit for a runtime hook?
- **The app version an item needs:** an item that uses newer nodes, e.g. the economy
  template, installs on an older app and then shows unknown nodes. Should the index get
  an optional `app` field (the lowest version) that older apps show as "needs a newer
  app"? It matters once there are releases.

The agenda for detailed planning. Each one becomes a `D-NNN` once the owner answers it.

- **Project format details** (D-019, D-040): the JSON schema of graphs, and migrations
  between schema versions.
- **Plugins** (D-016, D-189–D-192): panels and integrations with capability grants,
  plugin API versioning and stability, a marketplace, and signing.
- **Themes:** importing VS Code themes.
- **Toolchain details** (D-017, D-039): CMake for `voice`, toolchain updates, and build
  caching to make the first build faster.
- **Other hosts** besides Cloudflare (D-013).
- **GitHub integration** (D-021, D-179–D-182): pulling changes from GitHub into the
  project, releases and Actions.
- **Community files:** CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, issue templates, and when
  to add them.
- **RustBot Cloud** (D-125, D-157, D-158): payments and VAT invoicing, after the pilot.
- **Paid templates and a marketplace:** templates are compiled into the app (C-028). Paid
  ones need a package format installed later, tied to plugin distribution and signing.
  Generated code stays MIT-0 (D-023), even from a paid template.
- **Name and trademark:** "RustBot" contains "Rust". Check the Rust Foundation's trademark
  policy before the brand, domain and logo are fixed.
- **Templates for a paid shelf:** economy and collecting (gacha), tickets and verification.
  Build them now as free templates, or keep them for paid ones?
