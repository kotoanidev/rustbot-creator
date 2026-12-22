# Roadmap

The phased plan for RustBot Creator. Checkboxes are updated as work lands on `main`. Scope
decisions are in [`docs/DECISIONS.md`](docs/DECISIONS.md). The phase order is D-035,
changed by D-123 after phase 3: the phases are listed in the order they are done, and keep
their numbers as names.

Legend: `[x]` done · `[~]` in progress · `[ ]` not started

A phase is done only when it passes the quality gate and its performance budgets are
measured (D-026, D-038).

---

## Phase 0 — Initialization ✅
- [x] Decision log, CLAUDE.md, roadmap, progress file
- [x] Licenses (MIT OR Apache-2.0), README
- [x] Public GitHub repository

## Phase 1 — Detailed planning
- [x] Answer the open questions in `docs/DECISIONS.md` that the next phase needs
- [x] Phase order of the first release (D-035)

---

# Release 1 — Fedora and Ubuntu (D-033, D-123)

## Phase 2 — Vertical slice (D-031) ✅
Goal: a `/ping` command made in the graph runs as a real bot, end to end through every
layer, before the scope widens.
- [x] Cargo workspace with the six slice crates (D-036), lints, rustfmt/clippy config, CI on
      Linux (fmt, clippy, tests); first CI run green on Fedora 44 and Ubuntu
- [x] Project format v0: `project.toml` + graph JSON + layout JSON (D-019, D-051), in
      `rustbot-core` with tests
- [x] Node registry in `rustbot-core`, built the way plugins will use it (D-034, D-052),
      with the slice's nodes `core.slash_command` and `core.reply`, graph validation and
      templates (D-047, D-053, D-054)
- [x] Code generation of the `/ping` project on djs-rs (D-012, D-015, D-056–D-059); the
      generated bot builds against djs-rs 0.1.0-alpha.2 (CI job, D-069), 501 nodes in 7.6 ms
- [x] Private toolchain: install rustup + Rust into the app's data directory and build the
      bot (D-017, D-039, D-061–D-063); install 29 s, first build 42 s, rebuild 1.1 s
- [x] Bot token in the OS keyring (D-020, D-050), tested against KDE Wallet
- [x] Runner: start and stop the bot, with live logs in the app (D-022, in-app part);
      the log panel itself comes with the app shell
- [x] App shell: window, dock, project tree, minimal graph canvas, form panel, log panel,
      English + Polish text (D-024, D-037)
- [x] Budgets measured (D-038), all met; live test with the owner's test bot passed on
      2026-11-23 (`/ping` answered on the test server)

## Phase 3 — Easy mode (D-014, D-032) — in progress
- [x] Console step (D-075): select and copy, level colours, Clear, build lines apart from
      the bot's
- [x] The `/ban` example of D-014 (D-073), with values from form fields (D-074):
  - [x] Command options as a list in the command's form (D-076)
  - [x] Variable picker: lists for user/channel/role fields, {x} for text (D-078)
  - [x] Conditions with "yes"/"no" outputs: has permission, has role, compare (D-077)
  - [x] Moderation: ban, kick, timeout, add/remove a role
  - [x] Messages: send to a channel, a reply only the author sees, a basic embed (D-079)
- [x] Full node catalog and forms over what djs-rs covers: events, components, and so on
  - [x] Events: member joined/left, new message, bot ready, reactions (D-091–D-095)
  - [x] Adding commands and events from the project tree, deleting graphs (D-092)
  - [x] Buttons and select menus: clicks that always work or are waited for (D-096–D-100)
  - [x] More actions: DM, reactions, pins, editing, nicknames, waiting (D-101–D-103)
  - [x] The bot's memory: lasting variables in four scopes (D-104–D-108)
  - [x] Modals: forms with text fields after a command or click (D-110–D-114)
  - [x] Channels, threads, roles and "Ranking" (D-119–D-122)
- [x] Validation and errors shown on the graph
- [x] Bot templates: empty, moderation, welcome, roles from a menu, reports, levels
      (D-115–D-119)

## Phase 5 — Themes + first run (D-034, D-017, D-127–D-133) ✅
- [x] Settings as an editor tab, saved in `settings.toml`: language, theme, font size,
      toolchain, reopening the wizard (D-130, C-032)
- [x] JSON themes in gpui-component's format: built-in dark and light, following the
      system, and the user's own from a folder (D-127)
- [x] First-run wizard: language and theme, Rust and gcc with consent, a first project
      from a template (D-128, C-032)
- [x] The Developer Portal guide, with checks: the token, the intents, the invite link,
      and the test server picked from the bot's servers. It follows the first project in
      the wizard and is in the bot settings (D-129, D-131–D-133, C-033)

## Phase 6 — Export (D-023, D-134–D-137, C-034) ✅
- [x] The bot's license in the bot settings, from a short list (D-136)
- [x] Source code: a standalone Cargo project with a README, `.env.example` and the
      license (D-134)
- [x] Ready build: the release program, `.env.example` and a README (D-135)
- [x] "Export…" on the status bar, progress in the Logs panel (D-137)

## Phase 7 — Hosting on the PC (D-022, D-138–D-143, C-035) ✅
- [x] The headless launcher `rustbot-creator --host <id>`, with the token from the keyring
      (D-138)
- [x] A `systemd --user` service that starts at login and restarts on failure (D-139)
- [x] "Host…" makes a release snapshot; "Update" replaces it, and an out-of-date snapshot
      is shown (D-140)
- [x] Run pauses the hosted bot, and Stop resumes it (D-141)
- [x] The state on the status bar, and the controls in the bot settings (D-142)
- [x] The journal in the Logs panel, and one `data.json` for both (D-143)

## Phase 10 — Public Linux release (D-025, D-123, D-144–D-150)
- [x] The app ID, desktop file, AppStream metainfo and a temporary icon (D-147)
- [x] The RPM spec and Copr's source method, built with network access (D-144, D-148)
- [x] The .deb, built on Ubuntu 24.04 (D-145, D-146, D-148)
- [x] The release workflow: tag → .deb, GitHub release and signed apt repository (D-149),
      with third-party license notices in both packages (C-036)
- [ ] The owner's one-time setup: Copr project and webhook, GPG key, GitHub Pages
- [ ] Release 0.1.0 after the owner's live tests; public screenshots say "pre-alpha"
      (D-150)

---

# After release 1 (D-123)

## Phase 11 — Windows (D-009, D-124, D-151–D-154)
- [~] The workspace builds and passes the gate on `windows-latest` in CI (D-154)
- [x] The private Rust for `x86_64-pc-windows-msvc`, and the Build Tools through winget
      with consent (D-151, C-037)
- [x] Run and Stop without consoles popping up; the token in Credential Manager
- [x] Hosting through Task Scheduler at login, with a log file (D-022, D-138, D-143,
      C-037)
- [~] A per-user Inno Setup installer in the release, and a winget manifest (D-152);
      unsigned in pre-alpha (D-153). The installer job waits for its first run.

## Phase 12 — RustBot Cloud pilot (D-125)
- [x] Architecture (D-156–D-165): a private `rustbot-cloud` repository, a VPS, Rust with
      SQLite, bots as sandboxed systemd units, sign-in with Discord, sources built on
      the server, and the API in `docs/CLOUD_API.md`
- [x] The server in `kotoanidev/rustbot-cloud`: sign-in, deploys, builds, bots, logs,
      backups (D-166–D-170, C-039)
- [x] The app's side: sign-in, "Publish" with the token's consent, the bot's state, logs
      and backups (D-171–D-174)
- [ ] The pilot on a VPS, by invitation (D-158); payments and invoicing after it

## Phase 4 — Advanced mode (D-015, D-030, D-175–D-178)
- [x] "Custom code" node calling the user's functions, with "Create function", and the
      user's `src/` in builds, exports and Cloud (D-175, D-176, C-041)
- [x] gpui-kit code editor for the user's own modules in `src/`, with tree-sitter
      highlighting (D-177, C-042)
- [x] Read-only view of the generated code
- [x] rust-analyzer (LSP) from the private toolchain, with the app's own client (D-178,
      C-043)

## Phase 8 — GitHub (D-021, D-179–D-182)
- [x] `rustbot-github`: device flow sign-in (OAuth App `Ov23liQbIFt9vqboIA0x`, scope
      `repo`), the user's repositories, creating one, and a commit through the Git Data
      API that never overwrites commits the app did not send
- [x] The app's side: connecting with the token in the keyring, linking the project to a
      new or picked repository (kept in the app's data), and "Send"

## Phase 9 — Cloudflare Containers (D-013, D-183–D-187)
- [x] Deploys from GitHub Actions to the user's own account: the workflow, Dockerfile,
      wrangler settings and keep-alive Worker made at every send, and the secrets sealed
      into the repository by the app (C-045)
- [ ] The owner's live check on a real Cloudflare account (Workers Paid)

---

## Phase 13 — WASM plugins (D-016, D-034, D-188–D-195, C-046, C-047)
- [x] The WIT world and `rustbot-plugin-sdk` (wit-bindgen), with an example plugin
- [x] `rustbot-plugin-host`: wasmtime and WASI with no grants; a plugin describes its
      nodes and generates their code (C-046)
- [x] Plugin nodes in the registry and in code generation, with their crates.io
      dependencies only when used (D-194, D-195)
- [x] The app: "Install from file…" in Settings with the warning, the plugins list, and
      the plugins' English and Polish texts (C-047)
- [ ] The owner's live check: install the example plugin and run a bot with its nodes

## Phase 14 — Marketplace (D-196–D-204)
- [x] The template file format (D-201): reading, checking, and "New project" from it
- [x] `market.rs`: the index, downloads only from GitHub with their SHA-256, and
      installing, updating and removing plugins, templates and themes (C-048)
- [x] The "Marketplace" tab (D-202), from the status bar and the welcome screen
- [x] `kotoanidev/rustbot-marketplace` with the index, the authors' guide and CI (D-204)
- [ ] The owner's live check: install the example plugin from the Marketplace tab

## Phase 15 — New templates (D-209–D-213)
- [x] Tickets, verification and suggestions in the marketplace (D-210–D-212, C-052)
- [x] The "Random number" and "Cooldown" core nodes (D-213, C-053)
- [x] Economy: balance, `/pay`, `/give`, `/top`, `/daily` and `/work` (D-210, C-054)
- [ ] The owner's live check: the templates on a test server

## Phase 16 — UI ergonomics (D-214–D-217) ✅
- [x] Layout: properties on the right (D-216); the bottom panel lower and opened on Run
      and problems; the editor tab named after the graph, highlighted in the tree
- [x] Canvas: fit on open and with F, wheel scrolling, Ctrl+wheel zoom, a double click
      to add, "+ Node" (D-215)
- [x] A toolbar above the editor: Run/Stop with the bot's state, Export, Host (D-217)
- [x] "Bot" in the project tree for the token, the test server and the license (D-217)
- [x] Recent projects on the welcome screen (D-217)

## Phase 17 — Canvas controls (D-218–D-220) ✅
- [x] The wheel zooms, a touchpad pans and pinches, the middle button and Space+drag pan
- [x] Several nodes: Shift+click, Shift+drag box, moved and deleted together, Ctrl+A,
      Ctrl+C/V/D
- [x] Zoom controls in a corner; Ctrl+0, Ctrl+=, Ctrl+−; arrow keys
- [x] A dot grid, and nodes snapping to it (Alt turns it off)
- [x] Animated zoom and fit; the canvas scrolls while dragging at its edge

## Phase 18 — Redesign (D-221–D-230) ✅ done in code
- [x] Every screen rendered to PNG without a window (C-057); component icons drawn
- [x] Mock-ups, and the owner's choice: look A, 13 px, four new functions (D-222–D-225)
- [x] Themes: the app's own dark and light themes by default, 13 px (C-058)
- [x] Shell: the toolbar with the project, undo and redo, and the Hosting menu; panel
      headers; the status bar
- [x] Project tree: icons, sections that fold, counts, no overlapping rows
- [x] Canvas: nodes that show their content, pins, wires, the zoom control
- [x] Inspector: sections, a message field with variables, option cards
- [x] The Discord preview (C-063)
- [x] Start page, wizard, Settings, Marketplace, Logs and Problems (C-064, C-065)
- [x] Search with Ctrl+K (C-066)
- [x] Simpler nodes at a low zoom (D-227)
- [x] A new, vivid palette for both themes, and stronger node headers (D-230, C-069)
- [x] Emoji as SVG images in the app's own texts (D-229, C-070); reported upstream
      ([gpui-kit#4267](https://github.com/longbridge/gpui-kit/issues/4267))

## Phase 19 — More Linux packages, and the start on Windows (D-231–D-233)
- [x] openSUSE Tumbleweed and Leap 16.0 from the same spec and Copr project
- [x] A tarball built on Ubuntu 22.04 (glibc 2.35), checked on Debian 12
- [x] `rustbot-creator-bin` in the AUR, from the tarball, pushed by the release workflow
- [x] Debian 13 from the .deb and the apt repository
- [x] A checklist for the owner's live tests on Windows (`docs/WINDOWS-TESTS.md`)
- [x] The release workflow's first full run by hand: every package, and the Windows
      installer's first run (2026-12-11)
- [x] The bot templates build on `windows-latest` in CI (D-154)
- [ ] The owner's one-time setup: Copr's openSUSE chroots, the AUR account and its key

## Phase 20 — The autonomous round (D-234) ⏳
- [x] Hosted bots on Windows really stop (D-206, C-071)
- [x] gpui-kit 1.1.0 on the official GPUI 0.3.0 (C-072)
- [ ] A full review of the code, with the rebuilding it shows is needed
- [ ] The interface, the features and the rest

# Later (order still to be decided)
- Paid marketplace items through RustBot Cloud (D-197); plugin panels and integrations
  with capability grants (D-189)
- Cloudflare Workers (D-013), on djs-rs 0.1.0-alpha.2's `http-interactions` and wasm32
  support ([djs-rs#3](https://github.com/kotoanidev/djs-rs/issues/3), fixed)
- macOS is a prospect only (D-009)
