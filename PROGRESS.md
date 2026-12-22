# Progress — resume point

> Updated at the end of every significant change. A fresh session must be able to continue
> from this file alone. Read `CLAUDE.md` and `docs/DECISIONS.md` first.

## Current phase
**Phase 0 — Initialization: ✅ done 2026-11-17.**
**Phase 1 — Detailed planning: ✅ done 2026-11-17** for everything Phase 2 needs (D-011 to
D-046). Later phases are planned in detail when each one starts (D-043).
**Phase 2 — Vertical slice: ✅ done 2026-11-23.** The owner ran `/ping` live on a test server.
**Phase 3 — Easy mode: ✅ done in code 2026-11-23; the owner's live test is pending.**
**Phase 5 — First run + themes: ✅ done in code 2026-11-24.**
**Phase 6 — Export: ✅ done in code 2026-11-24.**
**Phase 7 — Hosting on the PC: ✅ done in code 2026-11-24.**
**Phase 4 — Advanced mode: ✅ done in code 2026-11-24** (D-175–D-178, C-041–C-043).
**Phase 8 — GitHub: ✅ done in code 2026-11-29** (D-179–D-182, D-187, C-044); not yet
tried against the real GitHub.
**Phase 9 — Cloudflare Containers: ✅ done in code 2026-11-29** (D-183–D-187, C-045);
not yet tried on a real Cloudflare account.
**Phase 13 — WASM plugins: ✅ done in code 2026-11-29** (D-188–D-195, C-046, C-047);
not yet tried live.
**Phase 14 — Marketplace: ✅ done in code 2026-11-29** (D-196–D-204, C-048); the index
repository is live, and the app's tab is not yet tried live.
**Phase 15 — New templates: ✅ done in code** (D-209–D-213, C-052–C-054); the owner's
check on a test server is pending.
**Phase 16 — UI ergonomics: ✅ done** (D-214–D-217).
**Phase 17 — Canvas controls: ✅ done** (D-218–D-220).
**Phase 18 — Redesign: ✅ done in code 2026-12-10** (D-221–D-230, C-057–C-070).
**Phase 19 — More Linux packages, and the start on Windows: ✅ done in code 2026-12-11**
(D-231–D-233); the owner's one-time setup and Windows tests are pending.
**Phase 20 — The autonomous round (D-234): in progress, on Windows 11.** Its order:
hosting on Windows, the newest stable gpui-kit, the full review and rebuild, then the
interface and features. Its state is in "Phase 20" below.
**Phase 10 — Public Linux release: packaging ready 2026-11-24; publishing waits for the
owner's live tests and one-time setup (D-150).** The phase order changed after phase 3 to
follow the incubation timeline (D-123–D-125): 5 → 6 → 7 → a public Linux release →
Windows → RustBot Cloud pilot → 4 → 8 → 9. The README describes the pre-alpha honestly
now.

Phase 3 was planned 2026-11-23 (D-073–D-075). Step 1, the console (D-075, C-014), is ✅ done: lines select and copy with Ctrl+C, errors are red and warnings yellow, build output is muted, and "Clear" sits in the panel's toolbar. Step 1 (workspace skeleton + CI) is ✅ done.
The six crates of D-036 and the lints of D-046 are in place, and `cargo run -p
rustbot-creator` opens an empty "RustBot Creator" window (gpui-kit 0.10.0). The first CI
run was green: rustfmt 15 s, Ubuntu 280 s, Fedora 44 297 s.
Step 2 (project format v0, D-047–D-051, C-003) is ✅ done. `rustbot-core` has `Manifest`,
`Graph`, `Layout`, `GraphFile` and `Project::{create, open, save_manifest, save_graph}`,
with 12 tests: the round trip, byte-exact deterministic files, refusing to overwrite, the
schema check, unknown fields, graph names that would escape the folder, and symlinks
(refused on read and write, and a planted temporary file is never followed, from the
security review fix `f92e0e2`).

Step 3 (node registry, D-052–D-054) is ✅ done. `rustbot_core::registry` has `NodeType`,
`Pin`, `Prop`, `Variable` and `DataType`, all serde data for the future WASM plugins, plus
`Registry::{with_core, register, get, iter, validate}` and `Problem`/`ProblemKind` for the
"Problems" panel. `rustbot_core::template` parses `{path}` and `{{`/`}}`. The core nodes
are `core.slash_command` (out `then`; props `name` and `description`; provides `user`,
`channel` and `server`) and `core.reply` (in `run`, out `then`; prop `content` with
templates). 24 tests pass in `rustbot-core`.

Step 4 (code generation, D-056–D-059, C-004) is ✅ done. `rustbot_codegen::{generate,
write}` turn a validated project into `generated/` (`Cargo.toml`, `src/main.rs`,
`src/settings.rs`, `src/commands/{mod,<name>}.rs`), using tokens and prettyplease, with
snapshot tests (`insta`), injection tests, and the `generated_bot_compiles` test. That test
builds the bot against djs-rs 0.1.0-alpha.2 (D-069) with `clippy -D warnings` and runs as its own CI
job. 501 nodes generate in 7.6 ms (`docs/PERFORMANCE.md`). `rustbot-core` gained
`Project::{write_file, remove_file, files_under}`, which are symlink-safe.

Security review fix `fix(codegen)`: `write` owns all of `generated/` (it removes planted
`build.rs` and `.cargo/`), the bot's `Cargo.toml` sets `build = false` and turns off
`auto*`, and `generated/rust-toolchain.toml` pins Rust (D-062).

Step 5 (private toolchain, D-061–D-064, C-005) is ✅ done. `rustbot_toolchain::Toolchain`
has `locate`, `install`, `is_installed`, `build` and `target_dir`, plus `c_compiler()` and
`install_c_compiler_command()`. The real end-to-end test (`--ignored install`) installs
in 29 s, builds `/ping` in 42 s, and rebuilds in 1.1 s (`docs/PERFORMANCE.md`). Project
trust (D-064) is decided and belongs to the app shell step.

Step 6 (bot token in the keyring, C-006) is ✅ done. `rustbot_secrets::{bot_token,
set_bot_token, delete_bot_token}` are keyed by the project id, and the round trip passes
against KDE Wallet. Fix `4c7b764`: cargo runs in the cache folder with `--manifest-path`,
so `.cargo/config.toml` in or above a project is never read (security review).

Step 7 (runner, D-065, C-007) is ✅ done. `rustbot_runner::Bot::{start, exit_status,
stop}` runs a built bot with the token and test server in its environment, streams its
output as `LogLine`s, and stops it with SIGINT, then a kill after a grace period.
`rustbot_runner::{test_server, set_test_server}` keep the test server per user.
`Toolchain::bot_dir` is the project's folder in the app's data. The runner has not been
tried on a real built bot with a real token yet: that is the live test of step 9.

Step 8 (app shell, D-066–D-068, C-008, C-009) is in progress.
- 8a ✅ The window has a welcome screen (New/Open project through the system dialogs) and
  the dock: the project tree and Properties on the left, the editor in the centre, Logs
  and Problems below, and a status bar. All text is in Fluent, English and Polish.
- 8b ✅ The graph canvas (`src/panels/editor.rs`, `src/canvas.rs`) draws nodes, pins and
  wires. You can drag nodes, select one, wire pins by dragging, delete with Delete or
  Backspace, add nodes from a searchable list (right-click, "+", or a wire dropped on
  empty canvas, D-067), pan, and undo and redo with Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y.
  Changes are autosaved (D-068). Seen on screen; dragging and autosave were tried in the
  real window. Headless UI tests (D-070) drag a node, drop a wire to add a wired node,
  delete and then undo and redo, and search the right-click list. They found that a
  right-click took the focus back from the list's search, so the list now opens on
  release.

- 8c ✅ Properties (C-011): the selected node's fields, with translated labels and the
  template variables, edited with undo. With nothing selected, the bot settings: the
  masked token saved to the keyring and the test server. A headless test checks that
  typing edits the node and that undo restores the field. The form was seen on screen.

- 8d ✅ Run/Stop in the status bar (D-071, C-012), in `src/run.rs` and `src/trust.rs`:
  save → problems → trust (D-064) → gcc and Rust with consent → codegen → build →
  token and test server → start, with every line in Logs; Stop stops the bot. A
  headless test clicks Run on a project from elsewhere and checks that the trust
  question comes first and that Cancel builds nothing.

Step 8 (app shell) is ✅ done.

Step 9 (budgets) is measured, and every budget is met (`docs/PERFORMANCE.md`): warm
startup 150–280 ms, memory 108–130 MB, frame time with 500 nodes p99 6.8–10 ms, codegen
7.6 ms, rebuild 1.1 s. The canvas draws only what is on screen, with one path per wire
colour, and skips drawing in the first frame. Only a cold first start after a build is
slower (1.09 s).

The owner's first live run (2026-11-23) worked up to Run, then failed with 403. Discord
refuses to register commands in a server the bot is not on (`50001 Missing Access`).
The fixes:
- The generated bot checks the Ready server list (D-072). When the test server is
  missing, it prints a plain message and an invite link on its own line. The Logs panel
  opens such a line in the browser.
- The runner sets `NO_COLOR=1`, so tracing's colour codes no longer clutter the Logs.

After these fixes the owner's live test passed (2026-11-23): Run built the bot, and
`/ping` answered on the test server. Step 9 and Phase 2 are ✅ done.

The owner finds the console hard to read. Colour codes are gone, and selecting and
copying, level colours and "Clear" came with the console step (D-075, C-014); wrapping
is still open.

## Exact next step
**Phase 19 is done in code. Next, for the owner: the one-time setup in
`docs/RELEASING.md` (now with Copr's openSUSE chroots and the AUR key), the Windows
checklist in `docs/WINDOWS-TESTS.md`, and the live tests under "Still open from earlier
phases" at the end of this section. Then the owner picks the next phase from "Later" in
`ROADMAP.md`.**
What is done in phase 19:
- The Release workflow, run by hand on 2026-12-11 (run 48721429664), passed every job on
  its first try: the .deb on Ubuntu 24.04 and Debian 13; the RPM on Fedora 43 and 44 and
  openSUSE Tumbleweed and Leap 16.0; the tarball (it needs `GLIBC_2.35`) on Debian 12;
  the AUR package on Arch; and the Windows installer's first run, which installs, starts
  the launcher and uninstalls. CI's Windows job builds every bot template with MSVC.
- The spec builds for openSUSE too. Its build requirements use names both distributions
  provide, so a SRPM made on Fedora (as Copr does) builds on openSUSE. Checked in
  containers: zypper resolves them on Tumbleweed and Leap 16.0.
- `packaging/tarball/build-tarball.sh` makes the tarball on Ubuntu 22.04. Its layout is a
  prefix (`bin/`, `share/`), so `INSTALL.txt` copies it to `~/.local` and the AUR package
  to `/usr`.
- `packaging/aur/make-pkgbuild.sh` writes the PKGBUILD. Tried in an Arch container with a
  local tarball: makepkg builds it, pacman installs its dependencies, and the launcher
  starts. The release workflow pushes it to AUR over SSH, with AUR's host key pinned.
- `docs/WINDOWS-TESTS.md` is the owner's checklist for a real Windows PC.
- The owner's one-time setup grew: Copr's openSUSE chroots, and the AUR account with the
  `AUR_SSH_KEY` secret (`docs/RELEASING.md`).
Step 2 (the `/ban` example of D-014, D-073) is ✅ done in code:
- 2a, the command options (D-076);
- 2b, the variable picker: {x} and typed pickers, with "Role with ID…" (D-078, D-080);
- 2c, the conditions "Has permission?", "Has role?" and "Compare" (D-077, D-081), with
  branching codegen (C-017);
- 2d, the moderation actions "Ban", "Kick", "Time out", "Add role" and "Remove role", with
  "then" and "error" outputs (D-082–D-084, C-018). Moderation commands are gated by
  Discord's default member permissions, and Problems warns in yellow when an action is
  not behind "Has permission?" (D-085, C-019);
- 2e, the messages: "Reply" with "Only the command author sees it" (D-086), "Send to a
  channel" with "Channel with ID…" (D-088), the folding "Embed" section (D-079, D-087),
  follow-ups for later replies, and a warning when a command may not reply (D-089, C-020).

Step 3, problems on the graph (D-090, C-021), is ✅ done. Nodes with a problem have a
red border, and those with a warning a yellow one. Clicking a line in Problems opens the
graph, selects the node and centres it.

Step 4, the first part of the node catalog, the events (D-091–D-095, C-022, C-023), is ✅
done in code:
- six event triggers ("Member joined", "Member left", "New message", "Bot is ready",
  "Reaction added", "Reaction removed"), each a graph in `graphs/events/` and a module in
  `generated/src/events/`, with their variables and intents;
- "New message" skips bots unless "Also messages from bots" is on, and never answers
  itself; "Reply" answers the message; a new "Delete message" node;
- nodes that do not work under a trigger are a problem ("Reply" outside commands and
  messages, "Has permission?" outside commands), and the palette offers only those that
  work, without triggers;
- forms of events that need privileged intents explain how to switch them on, and a bot
  Discord refuses for them says so in Logs;
- "+" by Commands and Events in the project tree adds a graph; right-click → "Delete"
  removes one after asking.

Step 5, buttons and select menus (D-096–D-100, C-024), is ✅ done in code:
- "Reply" and "Send to a channel" have a folding "Buttons and menu" section: up to 5
  buttons (a colour, or a link) and a menu of up to 25 options. Each button and option
  is an output of the node, drawn on the canvas with its label.
- Clicks always work by default, through djs-rs component routes, also after a restart;
  after such a click, `user` is the clicker. With "Wait for a click (minutes)" the bot
  waits in the same handler, every variable stays, and "time ran out" follows if nobody
  clicks.
- "Only the user who started it can click" limits clicks, and others get a private
  answer.

A security review of step 5 found that the author's "Has permission?" was carried over
clicks, which Discord's gate does not cover. Fixed in `15faff4`: an action that needs a
permission after a click anyone may make is now a warning (C-024).

Step 6, more actions (D-101–D-103, C-025), is ✅ done in code: "Send a DM" (with the full
message form), "Add a reaction", "Pin", "Unpin", "Edit message", "Change nickname" and
"Wait". Message actions work on "Last sent by the bot" or "The event's message", and the
ones that can fail have an "error" output.

Step 7, the bot's memory (D-104–D-109, C-026), is ✅ done in code.
- The owner found the first design bad and unused: a "+" in the tree and a separate form.
  So variables are now made in the node (D-109). "New variable…" in a memory node's
  "Variable" list asks for a name.
- The variable's type (number or text), scope (global, server, user, user on a server)
  and starting value are edited under that list, for every node that uses it. They are
  kept in `project.toml`.
- The tree's "Memory" branch lists each variable with the nodes that use it; clicking one
  opens it, and right-clicking renames or deletes the variable.

The owner tested steps 2 and 4–6 live: everything works except typing a channel or role
ID, which closed the field after the first digit (fixed in `222a11e`). The nodes are "Set memory", "Change memory by" and "Reset memory",
and templates read `{memory.name}` or `{memory.name.option.target}`. The bot keeps
values in `data.json` in its folder. The `--ignored compiles` tests also build the
memory module and run it twice, checking that values last and that a damaged file is
never overwritten.

Step 8, modals (D-110–D-114, C-027), is ✅ done in code:
- "Show form" opens a form with 1–5 text fields, edited in its Properties. Each field has
  a name, a label, a hint, "long", "required" and lengths.
- It goes right after a command or click, with only conditions before it. Validation
  checks that.
- It waits up to 15 minutes. "then" goes on with `{field.<name>}`, and "Reply" answers
  the form. "time ran out" runs if nobody sent it.

Step 9, bot templates (D-115–D-118, C-028), is ✅ done in code. "New project" shows
cards, and the folder dialog follows:
- "Empty" (`/ping`);
- "Moderation with warnings" (`/ban`, `/kick`, `/timeout`, `/warn`);
- "Welcome" (join, leave, DM);
- "Roles from a menu" (`/roles`);
- "Reports by form" (`/report`).

Texts are in the app's language, and channels and roles are left empty for Problems to
point at. Building them found two generator bugs, fixed in the commit before.

Step 10, the rest of the catalog (D-119–D-122, C-029), is ✅ done in code, and with it
the node catalog of phase 3:
- "Create channel" (text, in a category, or private to a user, a role and the bot) and
  "Delete channel";
- "Create thread" (from the last or the event's message, or in a channel) and "Add to
  thread";
- "Create role" (name, colour) and "Delete role";
- "Ranking", whose `{ranking}` lists the top users of a number variable;
- the "Levels" template: XP for messages, `/level` and `/top`.

What a node creates is a variable after its "then": `{created_channel.mention}`, and
"Created channel" in the channel lists. Building the test bots found an older bug: an
action on "the last message" with "error" wired did not build. It is fixed (C-029).

A security review then tightened which of them need a permission check (C-030).

Every generated bot builds against djs-rs with `clippy -D warnings` (the `compiles`
test, and `template_bots_compile` for the templates). Memory, forms, templates and the
new nodes have not run live yet. Next:
Phase 5, step 1 (Settings and themes, D-127, D-130, C-031) is ✅ done in code:
- "⚙ Settings" in the status bar, or "Settings" on the welcome screen, has the language
  (it changes at once), the theme ("Follow the system", the built-in light and dark, and
  the user's own from `~/.config/rustbot-creator/themes`), the font size, and the state
  of the private Rust.
- Everything is kept in `~/.config/rustbot-creator/settings.toml`.
- The warm start is still about 130 ms.

Phase 5, step 2 (the first-run wizard, D-128, C-032) is ✅ done in code:
- Started without a project, the app first shows a wizard: language and look, then gcc
  and the private Rust (checked, and installed after asking, with the progress shown),
  then "Choose a template" or "Later".
- Each step can be skipped. Finishing or skipping it is remembered in `settings.toml`,
  and Settings can open it again.
- Run, the wizard and Settings share one installer (`src/install.rs`).

Phase 5, step 3 (the Developer Portal guide, D-129, D-131–D-133, C-033) is ✅ done in
code, and with it phase 5:
- After the wizard's "Choose a template" and the new project, or from "Connect to
  Discord…" in the bot settings, a guide walks through the portal.
- The token is checked with Discord before the keyring keeps it. The privileged intents
  the project needs are checked against the portal.
- The invite asks for the permissions the nodes need, and the test server is picked from
  the servers the bot is on.
- It has not talked to the real Discord yet: that needs the owner's token, which only the
  owner types.

Phase 6 (export, D-134–D-137, C-034) is ✅ done in code:
- "Export…" on the status bar writes the source code as a standalone Cargo project, or a
  ready build made with `cargo build --release`, to a new folder.
- Both come with a README, `.env.example` and the license the bot settings now offer
  (D-136).
- An earlier export is replaced only after asking; any other folder is never touched.
- A release export of a template bot was built with the private Rust and started from
  its folder (the ignored test `the_ready_build_runs`).

Phase 7 (hosting on the PC, D-138–D-143, C-035) is ✅ done in code:
- "Host…" builds a release snapshot into the bot's folder of the app's data and installs
  `rustbot-<id>.service` for `systemd --user`. The service starts at every login,
  restarts after a crash, and runs `rustbot-creator --host <id> <package>`, which takes
  the token from the keyring and becomes the bot.
- The status bar and the bot settings show its state and an out-of-date snapshot. The
  settings have Update, Stop/Start and Remove. Its journal shows in the Logs panel.
- Run pauses it and Stop resumes it, and both use one `data.json`.
- Checked for real: a unit round trip through `systemctl --user` (the ignored test
  `a_service_installs_fails_without_restarts_and_is_removed`), and the launcher stopping
  with 78 for a project without a token. A hosted bot with a real token has not run yet:
  only the owner types the token.

Phase 10 (the public Linux release, D-144–D-150, C-036) has its packaging ready, and
nothing is published:
- The app ID `io.github.kotoanidev.RustBotCreator`, with the desktop file, the metainfo
  and a temporary icon in `packaging/linux/`. The window sets the same `app_id`.
- The RPM spec with Copr's "make srpm" method, a .deb script, the apt repository script,
  and the third-party license notices.
- `.github/workflows/release.yml`: a run by hand builds, installs and starts both
  packages; a `vX.Y.Z` tag also publishes.
- `docs/RELEASING.md` lists the owner's one-time setup (Copr, the GPG key, GitHub Pages)
  and the release steps.
- A run by hand of the release workflow passed: the .deb on Ubuntu 24.04 and the RPM on
  Fedora 43 and 44 build, install and start their launcher.

Phase 11 (Windows, D-151–D-154) has begun:
- The code builds for Windows: the toolchain uses `x86_64-pc-windows-msvc` and `.exe`
  names. It finds the Build Tools with `vswhere`, and installs them through winget after
  asking, with Windows texts.
- No console windows pop up. Stop ends the bot at once on Windows. Export names the
  system and the `.exe`.
- CI has a `windows-latest` job. It passed the gate, the tests and a real round trip
  through Credential Manager.
- Hosting works on Windows through Task Scheduler (C-037). A task starts the launcher at
  login, and the launcher restarts the bot after a crash and writes `bot.log`, which the
  app follows. CI runs a real task round trip.
- On Windows the app's data, the private Rust and the caches live in
  `%LOCALAPPDATA%\rustbot-creator` (C-038).
- The release builds a per-user Inno Setup installer (`packaging/windows/`), installs
  it silently, starts its launcher and uninstalls it. A tag attaches it to the GitHub
  release and makes the winget manifests for the owner's pull request (C-038).
- The `.exe` carries its icon and file details, embedded with `winresource` (D-155).
- Still open in phase 11: the owner's tests on a real Windows (the Build Tools install,
  Run and Stop, hosting across a log out, the installer and SmartScreen).

Phase 12 (the RustBot Cloud pilot) is in progress (D-156–D-170). Its server lives in the
private `kotoanidev/rustbot-cloud` (D-157), cloned next to this repository as
`../rustbot-cloud`. That repository's `PROGRESS.md` and `CLAUDE.md` say where it stands.
Its decisions are numbered here, and the API is `docs/CLOUD_API.md` (D-163).
- The server is done in code (D-166–D-170, C-039): sign-in with Discord, bots and
  encrypted tokens, deploys and builds (a missing `Cargo.lock` is resolved by the
  fetch), running bots, logs, backups, and the systemd sandbox with a CI job that builds
  and starts a real bot. `docs/VPS.md` there is the owner's guide to put it online.
- The app's side is done (D-171–D-174): `cloud.rs` (the API client: HTTPS only, except
  a local server; no pooled connections) and `publish.rs` (signing in through the
  browser with the session in the keyring, "Publish" with the token's consent, Start,
  Stop, Delete, the state and memory, logs in the console every 2 s, backups with
  Restore and Download, and Run pausing the Cloud bot). A bot runs in one place at a
  time: publishing removes local hosting and hosting deletes the Cloud copy, after
  asking. All of it stays hidden without `RUSTBOT_CLOUD_URL`. Tested against a stand-in
  server and headless, and the client's whole round (a lock-less deploy, build, token,
  start, logs, stop, delete) against the real server in local-unsafe mode
  (`a_real_cloud…`, ignored). Not yet with a real Discord sign-in or on the VPS.
- Owner-side before the pilot: a VPS and a domain (after the name and trademark check),
  and a Discord application for sign-in.

Phase 4 (advanced mode) started 2026-11-24, planned in D-175–D-178:
- Step 1 is ✅ done (C-041): the "Custom code" node. Its form names the function, its
  inputs (text, number, user, channel, role, server) and its result, which is
  `{code.<function>}` after it. "Create function" appends the matching stub to
  `src/lib.rs`. `generated/src/main.rs` includes `src/lib.rs` as `mod user` through
  `#[path]`. The source export and Cloud get the same layout, with a root
  `Cargo.toml` that builds `generated/src/main.rs`. The generated bot with every kind
  of input, and the export layout, build with the real djs-rs (`--ignored compiles`).
- Step 2 is ✅ done in code (D-177, C-042): gpui-kit's `Editor` with tree-sitter Rust
  and TOML highlighting. It has "Code (src/)" and "Generated code" in the project tree,
  closable tabs that save 0.4 s after typing and stop when the file changes elsewhere,
  "+" for a new module file, and a read-only view of the generated code that follows
  the graphs. "Create function" opens `src/lib.rs` at the new function. Tested
  headless; not yet looked at in the real window.
- Step 3 is ✅ done in code (D-178, C-043). `lsp.rs` is the app's own JSON-RPC client
  over stdio. It is started on a copy of the project laid out as the source export, so
  `src/` belongs to the bot. The first `src/` file opened asks to install the
  rust-analyzer component into the private Rust. Code tabs then get completion, hover,
  go to definition (into other project files too) and diagnostics. The client was
  checked against a real rust-analyzer (`--ignored a_real_rust_analyzer`): hover on a
  function in `src/lib.rs` after 22 s, and `cargo check`'s error there after 45 s.
  Not yet looked at in the real window.

Phase 8 (GitHub) started 2026-11-24, planned in D-179–D-182: commits through the REST
API (no git needed), the `repo` scope, a new or picked repository, sending that refuses
to overwrite commits the app did not send, and the link kept in the app's data.
- Step 1 is ✅ done: the `rustbot-github` crate. It has the device flow
  (`start_sign_in`, then `poll_sign_in` with `slow_down`), `user`, `repositories`
  (those the token can push to, recently changed first, up to 300) and
  `create_repository` (with `auto_init`). `head` reads the branch, and `send` makes one
  commit: it refuses when the branch is not at the commit sent last. It builds the
  whole tree with inline UTF-8 contents and a base64 blob for anything else, and
  reports `Unchanged` when the tree is the same. It makes the commit and moves the
  branch with `force: false`, so a commit sent from elsewhere meanwhile is never lost.
  An empty repository first gets `.gitignore` through the contents API. All of it is
  tested against a TcpListener stand-in, but not yet against the real GitHub.
- Step 2 is ✅ done in code (C-044): `github.rs` and the "GitHub" section in the bot
  settings (`panels/github.rs`), with the token in the keyring (`github/token`) and the
  link in `github.json`. It covers Connect, Disconnect, Create, Pick, Send and Unlink.
  Tested headless (what a send holds, the section's three states, the link file), but
  not yet with the real GitHub: the owner can run `a_real_github` with a token and a
  test repository, then try Connect in the app.

Phase 9 (Cloudflare Containers) was planned and done in code 2026-11-29 (D-183–D-187,
C-045). When the project is linked, the GitHub section has a "Cloudflare" part:
- The user pastes a Cloudflare API token. The app reads the account and asks before the
  bot token leaves the PC. It then seals three Actions secrets for the repository's key
  with `crypto_box` (`Github::set_secret`).
- Every send then carries the workflow, a root `Dockerfile`, `wrangler.jsonc` and
  `deploy/cloudflare/worker.js`, all made from the project (`cloudflare.rs`).
- The device flow now asks for `repo workflow` (D-187), since a send must be allowed to
  carry the workflow.

All of it is tested headless: the files, sealing for the repository's key, and the
section. What only a live account can show:
- that wrangler builds the root Dockerfile with the repository as its context;
- that `ctx.container.start` with `enableInternet` and `env` starts the bot;
- whether the container stays up between the minute alarms, given that
  `setInactivityTimeout` is only called when the runtime has it;
- that the gateway WebSocket holds.


Phase 13 (WASM plugins) was planned 2026-11-29 (D-188–D-193):
- a plugin is one `wasm32-wasip2` component that adds nodes and returns their Rust code;
- it gets WASI with no grants;
- the interface is a WIT world;
- a node may add pinned crates.io dependencies, shown at install;
- it is installed from a file in Settings.
- Step 1 is ✅ done:
  - `crates/rustbot-plugin-sdk/wit/plugin.wit` defines the world `plugin` with
    `describe() -> about` and `generate(node) -> result<string, string>`;
  - per D-052, node types cross the boundary as rustbot-core `NodeType` JSON;
  - a plugin node is an action with `run`, `then` and `error`, and its `provides` names
    the variable it gives;
  - `generate` returns a Rust future expression with the output
    `Result<String | f64 | (), djs_rs::HandlerError>`, built from props that code
    generation has already made into Rust expressions;
  - the SDK puts the bindings in `bindings` (`export!(Example)` works);
  - `examples/plugins/example` ("Shout", and "Roll" with `fastrand`) builds with
    `cargo build --release --target wasm32-wasip2` to a 161 KB component;
  - `rust-toolchain.toml` now lists the `wasm32-wasip2` target.
- Step 2 is ✅ done (C-046). `rustbot-plugin-host` provides:
  - `Host::new()`, then `load(&wasm)`, which checks `describe`;
  - a `Plugin` with `id`, `nodes` (as `NodeType`), `texts` and `crates`;
  - `generate(&plugin, kind, &props)`, which returns the node's Rust expression.

  Its tests build the example and `tests/hostile` (both with `--locked`) into
  `target/tmp/plugins`.
- Step 3 is ✅ done (D-194, D-195). In `rustbot-codegen`:
  - `generate_with(project, registry, &dyn Plugins)` asks the `Plugins` trait for a
    plugin node's code and crates; `generate` is `generate_with` with `NoPlugins`;
  - a plugin node's props become `prop_<name>` locals, and its future runs like
    "Custom code", with the "error" branch;
  - what it gives is `plugin_<id>_<name>`, readable as `{<id>.<name>}` in later
    templates;
  - the crates of used plugin nodes go into `generated/Cargo.toml` as plain caret
    requirements (D-195), and into `Output::crates` for `export_manifest`;
  - a crate the bot has already, or two different asks for one crate, is a
    `CrateClash`.

  The ignored `generated_bot_compiles` builds the example plugin's nodes, with
  `fastrand`, against real djs-rs under `clippy -D warnings`, and it passes.
- Step 4 is ✅ done (C-047). `plugins.rs`:
  - loads `<data dir>/plugins/*.wasm` in the background into a gpui global;
  - `Plugins::registry` and the codegen `Plugins` trait, with answers kept;
  - `install`, `remove` and `inspect`.

  `AppState` has `plugins` and `generate()`, and the workspace hands it new plugins
  whenever they change. Settings has the "Plugins" section with "Install from file…",
  and Problems names a missing plugin (D-194). The plugins' texts live in `i18n.rs`,
  kept to their own keys. The test `installed_plugins_reach_the_project` builds the
  example and goes through load, the project's registry, texts, Remove and Install.
- **Phase 13 is done in code.** The owner's live check:
  1. `cargo build --release --target wasm32-wasip2` in `examples/plugins/example`;
  2. Settings → Plugins → "Install from file…" with
     `target/wasm32-wasip2/release/rustbot_example_plugin.wasm`;
  3. add "Shout" and "Roll a die" to a command, then run the bot.

Phase 14 (marketplace) was planned 2026-11-29 (D-196–D-204):
- free plugins, templates and themes, from `kotoanidev/rustbot-marketplace`'s
  `index.json`, reviewed through pull requests;
- files only from GitHub, each with its SHA-256;
- the index is fetched only when the "Marketplace" tab is opened or refreshed;
- a template is one JSON file.
- Step 1 is ✅ done. `templates::TemplateFile` is the D-201 file:
  - its fields are `schema` 1, `id`, `version`, `texts` (`en`, and optionally `pl`),
    `memory` (as in `project.toml`), and `commands` and `events` maps of graphs;
  - its own texts only are used: `template-<id>`, `template-<id>-about` and
    `tpl-<id>-…`;
  - `parse` checks the id, languages, memory names, graph names and that every
    `$tpl-…` exists in English;
  - `downloaded()` reads `<data dir>/templates/*.json`, and "New project" shows them
    after the built-in cards, made with `create_from_file`.
- Steps 2 and 3 are ✅ done (C-048).
  - `market.rs` has `parse_index`, `on_github`, `download` (size and SHA-256),
    `Folders` (templates, themes, `market.json`) and `status`.
  - `panels/market.rs` is the tab, with a stand-in source in its test.
  - The workspace opens it from the status bar ("status-market") and the welcome screen
    ("open-market"). Settings and the marketplace share one `over_welcome` screen.
- Step 4 is ✅ done. https://github.com/kotoanidev/rustbot-marketplace is public, and
  its local clone is `../rustbot-marketplace`. It has:
  - `index.json` with the example plugin, its file in `items/plugins/example/0.1.0/`;
  - `scripts/check.py`, which follows C-048's rules, reads this repository's own files
    from the checkout, and refuses unnamed files under `items/`;
  - a CI workflow with checkout pinned by SHA, green on its first run;
  - the README and `CONTRIBUTING.md`, the authors' guide.

  The ignored `the_real_marketplace_reads` test fetched the real index, downloaded the
  example with its SHA-256, and loaded it in the plugin host.
- **Phase 14 is done in code.** The owner's checks:
  - open "Marketplace" in the app and install "Example";
  - review the pull requests to the index from now on. Its branch rules are
    repository settings, so they are the owner's to choose (D-006).

### Review and clean-up round (D-205), in progress
- **Round 1 is ✅ done (C-049).** A `/code-review high` of `6072f96..HEAD` (phases 8–14)
  gave 9 findings, and all were checked against the code and fixed with tests where they
  are logic:
  - Send read `src/` before the code tabs saved;
  - a send to an empty repository that failed partway stuck its link;
  - a new repository could start without its first commit;
  - `--locked` broke Cloudflare deploys after a plugin added a crate;
  - the marketplace could replace or remove the user's own theme or plugin;
  - Cloudflare's errors went through GitHub's;
  - two Cloudflare messages bypassed Fluent;
  - the install warning named a new plugin's nodes by id;
  - "plugin-no-host" came up for installs right after start.

  On top of the review: opening a project now refuses a `bot.package` that is not a
  package name, since export used it in paths.
- **Round 2 is ✅ done (C-050).** A `/code-review high` of phase 4 (`7c831e2..6072f96`)
  gave 10 findings, and all were checked against the code. Fixed:
  - a code tab saved over a file it could not read;
  - "Create function" raced the open tab;
  - "Custom code" inputs skipped the "error" branch;
  - code help never retried;
  - one function called two ways reached rustc;
  - Run with no `src/lib.rs` reached rustc;
  - rust-analyzer kept old text after reloads;
  - English error texts.

  Not changed: binary files for Cloud are an open question.

  `generated_bot_compiles` passed against real djs-rs with the new "Custom code" call.
  The automated security review's finding was fixed too: plugin texts in the install
  warning are one short line, with the node id.
  The README now lists the advanced mode, GitHub, Cloudflare, plugins and the
  marketplace.
- **Round 3, step 1 is ✅ done.** Generating the D-038 project (501 nodes) takes 25 ms in
  release. A node drag edits the layout on every mouse move, and the project tree and
  each generated tab made the code again each time. `AppState::generated` now keeps the
  output until the graphs, the manifest or the plugins change (C-050).
- **Round 3, step 2 is ✅ done (C-051).** A `/code-review high` of phases 5–7, 10 and 11
  (`c653c34~1..90afcdf`) gave 10 findings, and all were checked against the code. Fixed:
  - after Stop, the hosted bot started before the test bot had exited;
  - hosting's "Start" worked during Run;
  - a quit during Stop could put two bots online;
  - ` (deleted)` in the service's path after an upgrade;
  - `args()` panicked on a non-UTF-8 path;
  - settings landed in the current folder without a home;
  - the license "None" was saved translated;
  - the 5 s hosted check generated code each time;
  - Windows log lines were split.

  Open for the owner (in "Open questions"):
  - `schtasks /End` and the child bot, on a real Windows PC (answered, C-071);
  - the Windows system language, which needs `sys-locale` as a direct dependency.
- **The review round (D-205) is ✅ done in code.** The owner answered:
  - D-206: check `schtasks /End` on a real PC first (done 2026-12-22: it leaves the bot
    running, so a job object ends it, C-071);
  - D-207: `sys-locale` reads the system language (done);
  - D-208: Cloud takes text only for the pilot;
  - D-209: new bot templates come next.

### Phase 15 — New templates (D-209–D-213), in progress
- The owner chose:
  - tickets, verification, economy and suggestions (D-210), simple and free, with
    richer versions kept for the paid shelf (D-211);
  - published in the marketplace (D-212);
  - "Random number" and "Cooldown" core nodes before the economy (D-213).
- **Step 1 is ✅ done (C-052).** `tickets`, `verification` and `suggestions` 1.0.0 are
  in the marketplace index (commit `21a83c3` there). `marketplace_templates_compile`
  built all three against djs-rs with clippy. The only warning is the ticket's "Close",
  on purpose.
- **Step 2 is ✅ done (C-053).** The `core.random` and `core.cooldown` nodes have:
  - their definitions, checks and code, with the Fluent texts;
  - `fastrand` only when used;
  - the `memory_work` snapshot and the validation test.

  `generated_bot_compiles` built them with clippy, beside the example plugin's own
  `fastrand`.
- **Step 3 is ✅ done (C-054).** `economy` 1.0.0 is in the marketplace (commit
  `cb5a913` there), and builds with the three others.
  - Its `/top` text showed a gap: a Fluent message's second line must be indented, and
    the app dropped a broken one quietly. Templates with texts Fluent cannot fully read
    are now refused.
  - The generator of the four templates is a one-off script, not kept. The JSON files
    in the marketplace are the source now.
- **Phase 15 is done in code.** The owner's check: install each template from the
  Marketplace tab, fill in the IDs, and run it on a test server.

### Phase 16 — UI ergonomics (D-214–D-217) ✅
- The owner found the UI unpleasant. The fix is ergonomics on the existing look, not a
  redesign (D-214).
- Screenshots of the app's own window: `spectacle -a -b -n -o <file>` right after
  starting `target/debug/rustbot-creator <project>`, while its new window has focus.
  Look at each before keeping it. Start it with `XDG_CONFIG_HOME=<scratch folder>`, so
  the test project does not land in the owner's recent projects.
- **Step 1 is ✅ done:**
  - the tree on the left, the properties on the right at full height (D-216);
  - the bottom dock is 180 px, starts closed, and opens on an error, on Run, an export
    or hosting, and on Problems when Run refuses. The status bar has "Logs" and
    "Problems: N", which toggle it (`show_logs` and `show_problems` in `AppState`);
  - the editor's tab is the graph's name ("/ban"), commands read "/ban" in the tree, and
    the open graph is highlighted there.
- **Step 2 is ✅ done, the canvas (D-215):**
  - `Editor.zoom` (30–200%) scales node positions, sizes, text and wires, and
    `graph_point` divides by it;
  - the wheel and touchpad scroll, and Ctrl+wheel zooms around the pointer;
  - a graph opened for the first time is fitted if it does not fit at 100%;
  - F and "Fit" show the whole graph;
  - a double click on empty canvas opens the node list there, on release as the right
    click does;
  - "+ Node" in the corner.
- **Step 3 is ✅ done:** `toolbar` in `workspace.rs` spans the window above the dock.
  It holds Run (primary) or Stop (danger), then Export, Host and Publish (outlined), then
  the bot's state (C-055). The status bar keeps Logs, Problems, Rust, the language, the
  Marketplace and Settings.
- **Step 4 is ✅ done:** "Bot" heads the project tree. Selecting it sets
  `AppState::bot_selected`, and Properties then shows the bot's settings while no node is
  selected. Selecting a node or a graph clears it. With nothing selected, Properties says
  where to look.
- **Step 5 is ✅ done:**
  - `recent` in `settings.toml` keeps the last 8 project folders, canonical and newest
    first (`settings::remember`, called from `Workspace::show`);
  - the welcome screen lists those that exist, each opening with a click.

### Phase 17 — Canvas controls (D-218–D-220) ✅
- The owner asked for canvas controls like professional editors, and chose every
  recommended option (D-218–D-220).
- **Step 1 is ✅ done:** in `Editor::scroll`, a wheel notch (`ScrollDelta::Lines`) zooms by
  15% around the pointer, Ctrl+wheel zooms, and a touchpad (`Pixels`) pans. A pinch
  (`on_pinch`) zooms. The middle button and Space+left drag pan, with a hand cursor.
- **Step 2 is ✅ done, several nodes (D-220, C-056):**
  - `Editor.selection` follows `AppState::selected_node`, which is the node Properties
    shows, through `Editor::follow` and `seen`;
  - Shift+click toggles a node, and Shift+drag draws a box (`Drag::Box`,
    `canvas::in_box`);
  - `Drag::Nodes` moves the selection as one undo step, and Delete removes it;
  - Ctrl+A selects all;
  - Ctrl+C, Ctrl+V and Ctrl+D use `canvas::copy` and `canvas::paste` with the in-app
    `Copied` global.
- **Step 3 is ✅ done:**
  - `render_zoom` puts −, the zoom, + and Fit in the bottom right corner;
  - Ctrl+=, Ctrl+− (by 25%) and Ctrl+0 zoom around the middle (`zoom_centre`);
  - the arrow keys move the selected nodes by a grid step (20), or the view by 60 px.
    Shift moves five times as far (`Editor::arrow`).
- **Step 4 is ✅ done:**
  - `paint_grid` paints faint dots every `GRID` (20) under the wires, at least 18 px
    apart, which costs about 2 ms in a maximized window (docs/PERFORMANCE.md);
  - a dragged node snaps to the grid, with the rest of the selection following it, and
    Alt turns this off;
  - nodes added from the list or pasted at the pointer land on the grid.
- **Step 5 is ✅ done:**
  - a `Glide` animates wheel notches, the zoom buttons and shortcuts, and Fit over 180 ms
    in `render` (`step_glide`, eased out, zoom in log scale). Notches in a row build on
    the target;
  - pinch and touchpad zoom stay immediate, and any press stops a glide;
  - a node, a wire or a box dragged within 40 px of the canvas's edge scrolls it by up to
    14 px a frame, from a 16 ms timer task (`scroll_at_edge`);
  - tests see glides end at once (`GLIDE` is zero under `cfg(test)`).
- **Phase 18, the redesign (D-221), is ✅ done in code.** The owner finds the look still not
  satisfying. `shots.rs` renders every screen to PNG (C-057), and the component icons are
  drawn now. The owner chose from HTML mock-ups (kept only in the session's scratchpad):
  look A, cool graphite with one blue accent (D-222); 13 px text (D-223); the Discord
  preview, content on nodes, Ctrl+K search and a Hosting menu (D-224); and emoji reported
  upstream with a workaround to try (D-225).
  - **Step 1 is ✅ done:** "RustBot Dark" and "RustBot Light" (C-058) are the default
    themes, and text is 13 px by default.
  - **Emoji** are blank on Fedora because its only emoji font is COLRv1. This is reported
    as [gpui-kit#4267](https://github.com/longbridge/gpui-kit/issues/4267), and the
    sources of gpui-kit 0.12.0 still have it. It is fixed in GPUI Fast's `main`
    (gpui-fast#205, merged on 2026-12-01), but no release has it, so the app works
    around it in its own texts (D-229).
  - **Step 2 is ✅ done, the shell (C-059):**
    - the toolbar has the project's menu (open, recent, close), undo and redo, the save
      state, the bot's state, Run or Stop, the Hosting menu, the marketplace and
      Settings;
    - the status bar has the problems, Logs and the Rust version;
    - the tree and Properties draw their own headers, a closed bottom panel takes no
      space, and tabs that close show ×;
    - text is 13 px, with 12 px secondary text and 11 px labels (`ui.rs`);
    - the search field joins the toolbar with Ctrl+K (step 8).
  - **Step 3 is ✅ done, the project tree (C-060):** section icons, fold arrows that
    stay as set, counts, a variable's type, 26 px rows that end long names in "…", and
    a warning on "Bot" while no token is saved (`AppState::token_saved`).
  - **Step 4 is ✅ done, the canvas (C-061):**
    - nodes show up to three lines of what they do (`summary.rs`), under a title with an
      icon for their kind;
    - the "run" input and a lone output sit in the title, and the other pins in named
      rows (`canvas::shape`, `canvas::in_title`);
    - pins fill when wired, and wires are grey except the selected nodes', which are
      blue;
    - a ring marks the selection;
    - the zoom control is one pill, and "Add node" has a plus;
    - the node picker stays inside the canvas.
  - **Step 5 is ✅ done, the inspector (C-062):**
    - a header with the node's icon, title and what it does (`about-core-*`);
    - muted labels, switches, and sections with "none" or a count;
    - lists with "+ Add", and cards with a bin;
    - "Choose…" in selects, and a form that scrolls;
    - a message's text over several lines, with `{…}` as chips in every field that
      takes variables (`Editor`, `variable_spans`, gpui-kit's inline tokens);
    - the bot settings in titled parts, with "Save" beside the token;
    - Problems that name the node and the field ("/ban › Reply").
  - **Step 6 is ✅ done, the Discord preview (C-063):** `preview.rs` draws a message node
    or a command as Discord does, with examples in place of the variables. It stays in
    view while the form scrolls. Template layouts now leave room for tall nodes.
  - **Step 7 is ✅ done:** the start page (`workspace/start.rs`, C-064), and Settings, the
    marketplace, the wizard, the guide, Problems and the status bar (C-065), on the page
    parts of `ui.rs`.
  - **Step 8 is ✅ done, the Ctrl+K search (C-066):** `workspace/search.rs`.
  - **Screenshots in the README (C-068):** `docs/screenshots/`, rendered by the
    `showcase` shots group. Render them again when the look changes.
  - **Measured after the redesign (2026-12-06):** startup is within budget. A 501-node
    graph was over the frame budget, with p99 21–22 ms. It is p99 10–12.5 ms now that problem
    marks are kept between frames (C-067). With all 500 nodes on screen a frame still takes
    about 20 ms. Below 50% zoom, nodes are now painted by one canvas without their text,
    with bars for the lines (D-227). The same frame takes p50 10.5 ms, p99 15.5–16.7 ms.
  - **Emoji are drawn as SVG images (D-229, which replaces D-226)**, and "Zmień w
    pamięci" stays (D-228).
  - **Next, in this order (owner, 2026-12-06):**
    1. ✅ The far-out nodes (D-227) were checked for visual defects with the `far`
       shots group (`RUSTBOT_SHOTS_ONLY=far`). Fixed: the line under the header, the
       rounded bottom of a node that is only a header, and "…" at the end of a long title.
    2. ✅ A new, vivid palette (D-230) for both themes, and stronger node headers, approved
       by the owner from screenshots before and after (C-069). The README's screenshots
       are rendered again.
    3. ✅ Emoji as SVG images in the app's own texts (D-229, C-070): node summaries, the
       Discord preview, template cards and search, from `emoji.rs`. Checked on the
       `editor`, `message`, `search` and `templates` shots. Text inputs stay blank until
       gpui-kit#4267 is released.

### Phase 20 — The autonomous round (D-234), in progress
1. ✅ Hosting on Windows: Stop, a pause, Update and Remove end the bot (C-071).
2. ✅ gpui-kit 1.1.0 on the official GPUI 0.3.0 (C-072). The real app can be driven and
   looked at on Windows (the commands are in `CLAUDE.md`).
3. ✅ The full review: every crate is read, and what it found is fixed (C-073, C-074).
   ✅ The largest files are split into modules, code moves only: the registry, Properties,
   the graph editor and the command generator. After it, the generated bots and every
   template built against djs-rs on Windows.
   ✅ A second, independent review by area ran on commit `2be0fae` and made 52 findings. All
   are fixed (C-076, C-077). The Release workflow, run by hand on 2026-12-22 on `44c5a36`
   (run 50977415268), passed every package, the changed installer included. It published
   nothing.
   ✅ `rustbot-core` and `rustbot-codegen` had no second reviewer. They were read once more,
   and a test compiles a bot of random graphs; what both found is fixed (C-078).
4. ⏳ The interface, the features and the rest. Done: Discord's markdown and links in the
   preview, "Clear" for the build cache (C-075), a warning for a reply after a long wait
   (C-078), Logs that stay quick when long, and Windows measurements (C-079). The main
   screens were looked at in the running app on Windows, in both themes and languages.
   Also there: the keyboard in the tree, a language switch, a plugin's nodes, and code help
   with a real rust-analyzer, which starts again after a crash (C-080), and buttons on
   clickable rows (C-081). Nodes have a menu under the right button (C-082). Wires switch
   to another node when dragged there, and can be selected (C-083, after the owner's
   feedback). System dialogs ("Install", "Remove") are the one thing the driver cannot
   answer, so they need a person.

Left for the owner, because it cannot be undone or needs their accounts: releases and
tags, the one-time setup in `docs/RELEASING.md`, and the live tests below.

Still open from earlier phases, mostly the owner's live tests:

1. The owner tries memory (e.g. `/warn` counting warnings with "Change memory" and
   `{memory.warnings.option.target}`), forms, the templates (e.g. "Reports by form" with
   the channel filled in, or "Levels") and the new nodes (e.g. a private ticket channel)
   on the test server; fix what they find.
2. Measure the memory (RSS) of generated template bots (moderation, levels) connected to
   Discord, idle and on a few servers, and how many fit in 4 GB. Record it in
   `docs/PERFORMANCE.md`, and tell the owner if it is far from about 7 MB per idle bot.
   The owner starts the bot in the app; measuring its process needs no token.
3. The owner tries phases 5 and 6 live:
   - Settings (language, theme, font size);
   - the wizard, which appears once on a start without a project;
   - the guide with a real bot;
   - both exports, and running the ready build from its folder with a `.env`;
   - hosting a bot: "Host…", a log out and in, Run pausing it, Update and Remove.
   Then the owner's one-time setup in `docs/RELEASING.md`, and release 0.1.0 (D-150).
4. GitHub live (phase 8): `a_real_github` with a token and a test repository, then
   Connect, Create or Pick, and Send in the app.
5. Cloudflare live (phase 9), on a Workers Paid account: set up deploys on a linked
   test bot, send, then watch the Actions run and whether the bot stays online for a
   day. Fix the Worker and `wrangler.jsonc` from what it shows (C-045).

## Blocked on the owner
- The open questions in `docs/DECISIONS.md` belong to later phases.

## Blocked on djs-rs
Nothing. [djs-rs#3](https://github.com/kotoanidev/djs-rs/issues/3) (HTTP interactions +
wasm32) was fixed in djs-rs 0.1.0-alpha.2 (2026-11-22), which new projects use (D-069), so
the Cloudflare Workers phase is no longer blocked.
