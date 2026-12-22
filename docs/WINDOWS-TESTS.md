# Live tests on Windows

The owner's checklist for a real Windows 10 or 11 PC (D-154, D-233). CI already builds the
app, runs the tests, builds every bot template with MSVC, round-trips Credential Manager
and a Task Scheduler task, and installs and uninstalls the installer silently. What it
cannot see is below. The labels are the English ones; the Polish ones mean the same.

Note for each step: passed, or what happened instead (a screenshot helps). Problems go to
`PROGRESS.md` or the issues.

## 1. The installer

1. Get it: Actions → Release → the newest run on `main` → the `windows` artifact, a zip
   with `rustbot-creator-…-windows-x86_64-setup.exe`. After a release, it is on the
   release page instead.
2. Run it. SmartScreen warns, because pre-alpha builds are not signed (D-153): "More
   info", then "Run anyway". The warning's wording goes into the README.
3. It must not ask for an administrator. It installs into
   `%LOCALAPPDATA%\Programs\RustBot Creator`, and the Start menu has "RustBot Creator".
4. In Explorer, `rustbot-creator.exe` has the app's icon, and its Properties → Details
   show the name and version (D-155).

## 2. The first start

1. No console window opens with the app.
2. The wizard speaks the system's language: Polish on a Polish Windows, English
   otherwise (D-207).
3. "Tools for building bots" says the Visual Studio Build Tools are missing (on a PC
   without them). "Install" asks first, then Windows' administrator prompt appears, and
   winget installs them (2–5 GB, often 10–20 minutes). Afterwards the step says they are
   installed. If winget is missing, the app says what to install by hand.
4. "Install" for Rust puts the private copy (about 1 GB) in
   `%LOCALAPPDATA%\rustbot-creator`, without an administrator.

## 3. A bot

1. Make a bot from a template, e.g. "Moderation with warnings".
2. Add the token in the bot settings. Control Panel → Credential Manager → Windows
   Credentials lists an entry for it.
3. Run. No console windows pop up during the build or while the bot runs. The bot comes
   online, and its commands answer on the test server. Logs show its lines, each whole.
4. Stop. The bot goes offline at once (Discord shows it within a minute).
5. Hosting → Export the bot…: the folder has the bot's `.exe`, and it starts from there
   with the token given as its instructions say.

## 4. Hosting on this PC

1. Hosting → Host on this computer… → Host. Task Scheduler → Task Scheduler Library →
   "RustBot Creator" has a task `rustbot-<id>`. The status bar says "Hosted: running".
2. Close the app. The bot stays online.
3. Log out and log in again. The bot comes back online without opening the app.
4. End the bot's process in Task Manager. The launcher starts it again, and the app's
   Logs, once opened, show it.
5. Run in the app: the hosted bot pauses ("Hosted: paused for Run"), and only the test
   bot is online. Stop: the hosted bot runs again.
6. After "Stop" or a pause, no bot process is left in Task Manager a second or two later.
   (D-206; checked with a stand-in bot on Windows 11 on 2026-12-22, C-071.)
7. Remove… → Stop hosting. The task is gone from Task Scheduler.
8. With a bot hosted and running, install a newer version of the app over this one. Setup
   finishes without errors, and the bot is online again afterwards.

## 5. The rest of the app

1. The look: both themes, text sharp at 100% and 150% display scaling, emoji in node
   summaries and the Discord preview.
2. Code help in a custom code file (rust-analyzer): hints and errors appear.
3. Marketplace: the list loads, and a template downloads and makes a project.

## 6. Uninstalling

1. Settings → Apps → RustBot Creator → Uninstall. No administrator is asked for.
2. The program folder is gone. Projects stay where they were made, and the private Rust
   and the settings stay in `%LOCALAPPDATA%\rustbot-creator`, as they do on Linux.
3. Uninstall with a bot still hosted: the uninstaller removes its task, so the
   "RustBot Creator" folder in Task Scheduler is empty, and the bot stays offline after
   the next login.
