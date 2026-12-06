//! Renders the app's screens to PNG files, without a display, to look at the UI (C-057):
//! `DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null RUSTBOT_SHOTS=<folder> cargo test
//! -p rustbot-creator -- --ignored shots`. `RUSTBOT_SHOTS_ONLY=editor,settings` renders
//! only the screens whose names start so.
//!
//! The Bot form looks for a GitHub token in the keyring and asks GitHub about it, so this
//! runs only with no session bus, where there is no keyring. Projects, settings and the
//! marketplace live in a temporary folder.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, ElementId, Entity, HeadlessAppContext,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window,
    point, px, size,
};
use rustbot_core::NodeId;

use crate::state::{AppState, Level, Line, Source};
use crate::workspace::Workspace;

/// How a screen is shown.
#[derive(Clone, Copy)]
struct Look {
    theme: &'static str,
    language: &'static str,
    size: (f32, f32),
}

const DARK: Look = Look {
    theme: "RustBot Dark",
    language: "pl",
    size: (1280., 800.),
};
const LIGHT: Look = Look {
    theme: "RustBot Light",
    ..DARK
};
const ENGLISH: Look = Look {
    language: "en",
    ..DARK
};
const LARGE: Look = Look {
    size: (1920., 1080.),
    ..DARK
};
const SMALL: Look = Look {
    size: (1000., 640.),
    ..DARK
};

struct Shots {
    cx: HeadlessAppContext,
    out: PathBuf,
    dir: tempfile::TempDir,
    only: Vec<String>,
    made: usize,
}

/// A window with the app in it.
struct Shot {
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
}

impl Shots {
    fn new() -> Self {
        assert_eq!(
            std::env::var("DBUS_SESSION_BUS_ADDRESS").as_deref(),
            Ok("unix:path=/dev/null"),
            "the keyring must be out of reach"
        );
        let out = PathBuf::from(std::env::var_os("RUSTBOT_SHOTS").expect("set RUSTBOT_SHOTS"));
        std::fs::create_dir_all(&out).unwrap();
        let only = std::env::var("RUSTBOT_SHOTS_ONLY").unwrap_or_default();
        let platform = gpui_kit::platform::current_platform(true);
        let mut cx = HeadlessAppContext::with_platform(
            platform.text_system(),
            Arc::new(crate::ui::Assets),
            gpui_kit::platform::current_headless_renderer,
        );
        cx.allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::settings::init(Some(dir.path().join("settings.toml")), cx);
            crate::settings::change(cx, |settings| settings.first_run_done = true);
        });
        Self {
            cx,
            out,
            dir,
            only: only
                .split(',')
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
            made: 0,
        }
    }

    fn wants(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|only| name.starts_with(only))
    }

    /// A project made from the built-in template `id`.
    fn project(&mut self, id: &str) -> PathBuf {
        self.made += 1;
        let root = self.dir.path().join(format!("{}", self.made)).join(id);
        let template = crate::templates::TEMPLATES
            .iter()
            .find(|template| template.id == id)
            .unwrap();
        crate::templates::create(&root, template).unwrap();
        root
    }

    /// Opens the app on the project at `root`, or on the welcome screen.
    fn open(&mut self, look: Look, root: Option<PathBuf>) -> Shot {
        self.cx.update(|cx| {
            crate::settings::change(cx, |settings| {
                look.theme.clone_into(&mut settings.theme);
                look.language.clone_into(&mut settings.language);
            });
        });
        let mut workspace = None;
        let (width, height) = look.size;
        let window = self
            .cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let view = cx.new(|cx| Workspace::new(root, window, cx));
                workspace = Some(view.clone());
                cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
            })
            .unwrap();
        let shot = Shot {
            window: window.into(),
            workspace: workspace.unwrap(),
        };
        self.settle(&shot);
        shot
    }

    /// Draws frames until nothing is waiting.
    fn settle(&mut self, shot: &Shot) {
        for _ in 0..3 {
            self.window(shot, TestWindowExt::render_frame);
            self.cx.run_until_parked();
        }
    }

    fn window(&mut self, shot: &Shot, change: impl FnOnce(&mut Window, &mut App)) {
        self.cx
            .update_window(shot.window, |_, window, cx| change(window, cx))
            .unwrap();
    }

    /// Changes the open project's state, then draws.
    fn state(
        &mut self,
        shot: &Shot,
        change: impl FnOnce(&mut AppState, &mut Context<'_, AppState>),
    ) {
        let workspace = shot.workspace.clone();
        self.window(shot, |_, cx| {
            let state = workspace.read(cx).open.as_ref().unwrap().0.clone();
            state.update(cx, |state, cx| {
                change(state, cx);
                cx.notify();
            });
        });
        self.settle(shot);
    }

    fn click(&mut self, shot: &Shot, id: impl Into<ElementId>) {
        let id = id.into();
        self.window(shot, |window, cx| window.click(id, cx));
        self.settle(shot);
    }

    fn press(&mut self, shot: &Shot, key: &str) {
        self.window(shot, |window, cx| window.press(key, cx));
        self.settle(shot);
    }

    fn send(&mut self, shot: &Shot, event: impl gpui_kit::InputEvent) {
        let event = event.to_platform_input();
        self.window(shot, |window, cx| {
            window.dispatch_event(event, cx);
        });
        self.settle(shot);
    }

    /// A left press at `from`, moved to `to` and still held.
    fn drag(&mut self, shot: &Shot, from: Point<Pixels>, to: Point<Pixels>, shift: bool) {
        let modifiers = Modifiers {
            shift,
            ..Default::default()
        };
        self.send(
            shot,
            MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers,
                click_count: 1,
                first_mouse: false,
            },
        );
        self.send(
            shot,
            MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers,
            },
        );
    }

    fn release(&mut self, shot: &Shot, at: Point<Pixels>) {
        self.send(
            shot,
            MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
            },
        );
    }

    fn right_click(&mut self, shot: &Shot, at: Point<Pixels>) {
        for down in [true, false] {
            if down {
                self.send(
                    shot,
                    MouseDownEvent {
                        button: MouseButton::Right,
                        position: at,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    },
                );
            } else {
                self.send(
                    shot,
                    MouseUpEvent {
                        button: MouseButton::Right,
                        position: at,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                    },
                );
            }
        }
    }

    /// Writes the window to `<name>.png`, two pixels to a logical one.
    fn save(&mut self, shot: &Shot, name: &str) {
        self.settle(shot);
        let image = self.cx.capture_screenshot(shot.window).unwrap();
        image.save(self.out.join(format!("{name}.png"))).unwrap();
        println!("{name}");
    }
}

/// The first node of type `kind` in graph `graph`.
fn find(state: &AppState, graph: usize, kind: &str) -> Option<NodeId> {
    state.project.graphs[graph]
        .graph
        .nodes
        .iter()
        .find(|(_, node)| node.kind == kind)
        .map(|(id, _)| id.clone())
}

fn select_kind(
    graph: usize,
    kind: &'static str,
) -> impl FnOnce(&mut AppState, &mut Context<'_, AppState>) {
    move |state, cx| {
        let node = find(state, graph, kind);
        state.show_node(graph, node, cx);
    }
}

fn welcome_screens(shots: &mut Shots) {
    if shots.wants("welcome") {
        let shot = shots.open(DARK, None);
        shots.save(&shot, "welcome-empty");
        for id in ["moderation", "levels", "welcome", "report"] {
            let root = shots.project(id);
            shots.cx.update(|cx| crate::settings::remember(&root, cx));
        }
        let shot = shots.open(DARK, None);
        shots.save(&shot, "welcome-recent");
        for (look, name) in [(LIGHT, "light"), (SMALL, "small"), (LARGE, "large")] {
            let shot = shots.open(look, None);
            shots.save(&shot, &format!("welcome-{name}"));
        }
    }
    if shots.wants("templates") {
        let shot = shots.open(DARK, None);
        shots.click(&shot, "new-project");
        shots.save(&shot, "templates");
    }
    if shots.wants("welcome-settings") {
        for (look, name) in [(DARK, "settings"), (LIGHT, "settings-light")] {
            let shot = shots.open(look, None);
            shots.click(&shot, "open-settings");
            shots.save(&shot, &format!("welcome-{name}"));
        }
    }
    if shots.wants("wizard") {
        shots
            .cx
            .update(|cx| crate::settings::change(cx, |s| s.first_run_done = false));
        let shot = shots.open(DARK, None);
        shots.save(&shot, "wizard-1-appearance");
        shots.click(&shot, "wizard-next");
        shots.save(&shot, "wizard-2-toolchain");
        shots.click(&shot, "wizard-next");
        shots.save(&shot, "wizard-3-project");
        shots
            .cx
            .update(|cx| crate::settings::change(cx, |s| s.first_run_done = true));
    }
}

/// The screens shown in the README, in English: `RUSTBOT_SHOTS_ONLY=showcase`, then copy
/// them to `docs/screenshots/`.
fn showcase_screens(shots: &mut Shots) {
    if !shots.wants("showcase") {
        return;
    }
    let shot = shots.open(ENGLISH, None);
    shots.save(&shot, "showcase-start");
    let shot = shots.open(ENGLISH, None);
    shots.click(&shot, "open-settings");
    shots.save(&shot, "showcase-settings");
    let root = shots.project("moderation");
    let shot = shots.open(ENGLISH, Some(root.clone()));
    shots.state(&shot, |state, cx| {
        let graph = state
            .project
            .graphs
            .iter()
            .position(|file| file.name == "warn");
        let found = graph.and_then(|graph| {
            let nodes = &state.project.graphs[graph].graph.nodes;
            let (id, _) = nodes.iter().find(|(_, node)| node.kind == "core.reply")?;
            Some((graph, id.clone()))
        });
        // Selected without centring it, so the whole graph stays fitted in view.
        if let Some((graph, node)) = found {
            state.open_graph = Some(graph);
            state.selected_node = Some(node);
            cx.notify();
        }
    });
    shots.save(&shot, "showcase-editor");
    let shot = shots.open(ENGLISH, Some(root));
    shots.window(&shot, |window, cx| {
        window.press("ctrl-k", cx);
        window.render_frame(cx);
        for key in "warn".chars() {
            window.press(&key.to_string(), cx);
        }
    });
    shots.settle(&shot);
    shots.save(&shot, "showcase-search");
}

fn search_screens(shots: &mut Shots) {
    if !shots.wants("search") {
        return;
    }
    let root = shots.project("moderation");
    for (look, query, name) in [
        (DARK, "", "search"),
        (DARK, "nie", "search-text"),
        (DARK, "xyz", "search-empty"),
        (LIGHT, "ban", "search-light"),
        (SMALL, "ban", "search-small"),
    ] {
        let shot = shots.open(look, Some(root.clone()));
        shots.window(&shot, |window, cx| {
            window.press("ctrl-k", cx);
            window.render_frame(cx);
            for key in query.chars() {
                window.press(&key.to_string(), cx);
            }
        });
        shots.settle(&shot);
        shots.save(&shot, name);
    }
    let shot = shots.open(DARK, None);
    shots.window(&shot, |window, cx| window.press("ctrl-k", cx));
    shots.settle(&shot);
    shots.save(&shot, "search-start");
}

fn editor_screens(shots: &mut Shots) {
    if !shots.wants("editor") {
        return;
    }
    node_screens(shots);
    bottom_screens(shots);
    // Looks and sizes.
    for (look, name) in [
        (LIGHT, "editor-light"),
        (ENGLISH, "editor-english"),
        (LARGE, "editor-large"),
        (SMALL, "editor-small"),
    ] {
        let root = shots.project("moderation");
        let shot = shots.open(look, Some(root));
        shots.state(&shot, select_kind(0, "core.reply"));
        shots.save(&shot, name);
    }
    let root = shots.project("empty");
    let shot = shots.open(DARK, Some(root));
    shots.save(&shot, "editor-ping");
}

/// Nodes far out (D-227): below 50% zoom, frames and bars instead of their text.
fn far_screens(shots: &mut Shots) {
    if !shots.wants("far") {
        return;
    }
    for (look, template, steps, name) in [
        (DARK, "moderation", 1, "far-45"),
        (DARK, "moderation", 3, "far-30"),
        (LIGHT, "moderation", 1, "far-light"),
        (DARK, "welcome", 3, "far-problems"),
    ] {
        let root = shots.project(template);
        let shot = shots.open(look, Some(root));
        shots.state(&shot, select_kind(0, "core.reply"));
        for _ in 0..steps {
            shots.click(&shot, "zoom-out");
        }
        // The zoom glides; let it end.
        std::thread::sleep(std::time::Duration::from_millis(400));
        shots.settle(&shot);
        shots.save(&shot, name);
    }
}

fn node_screens(shots: &mut Shots) {
    let root = shots.project("moderation");
    let shot = shots.open(DARK, Some(root));
    // The rig has no keyring, so the bot settings cannot tell; a new bot has no token.
    shots.state(&shot, |state, _| state.token_saved = Some(false));
    shots.save(&shot, "editor");
    shots.press(&shot, "escape");
    shots.state(&shot, select_kind(0, "core.slash_command"));
    shots.save(&shot, "editor-slash-command");
    shots.state(&shot, select_kind(0, "core.has_permission"));
    shots.save(&shot, "editor-condition");
    shots.state(&shot, select_kind(0, "core.reply"));
    shots.save(&shot, "editor-reply");
    shots.state(&shot, select_kind(3, "core.memory_change"));
    shots.save(&shot, "editor-memory");

    // Zoomed to 100%, several nodes selected, a context.
    let root = shots.project("moderation");
    let shot = shots.open(DARK, Some(root));
    shots.click(&shot, "zoom-reset");
    shots.save(&shot, "editor-100");
    shots.drag(
        &shot,
        point(px(330.), px(200.)),
        point(px(800.), px(700.)),
        true,
    );
    shots.save(&shot, "editor-box");
    shots.release(&shot, point(px(800.), px(700.)));
    shots.save(&shot, "editor-many");
    shots.right_click(&shot, point(px(500.), px(650.)));
    shots.save(&shot, "editor-picker");
}

/// Problems and Logs, and a build under way.
fn bottom_screens(shots: &mut Shots) {
    // Problems: an empty reply, and an action without its permission check.
    let root = shots.project("moderation");
    let shot = shots.open(DARK, Some(root));
    shots.state(&shot, |state, cx| {
        let id = find(state, 0, "core.reply").unwrap();
        state.edit(true, cx, |file, _| {
            file.graph
                .nodes
                .get_mut(&id)
                .unwrap()
                .props
                .insert("content".to_owned(), "".into());
            file.graph.edges.clear();
        });
        state.show_problems += 1;
    });
    shots.save(&shot, "editor-problems");
    shots.state(&shot, |state, _| {
        let line = |source, level, text: &str| Line {
            source,
            level,
            text: text.to_owned(),
        };
        for at in [
            line(Source::App, Level::Info, "Sprawdzanie projektu…"),
            line(
                Source::Build,
                Level::Info,
                "   Compiling djs-rs v0.1.0-alpha.3",
            ),
            line(Source::Build, Level::Info, "   Compiling moderation v0.1.0"),
            line(
                Source::Build,
                Level::Warn,
                "warning: unused variable: `member`",
            ),
            line(
                Source::Build,
                Level::Info,
                "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.31s",
            ),
            line(
                Source::Bot,
                Level::Info,
                "2026-11-30T20:15:01.120311Z  INFO moderation: logged in as Moderator#1204",
            ),
            line(
                Source::Bot,
                Level::Info,
                "2026-11-30T20:15:01.402117Z  INFO moderation: 4 commands registered on 1 server",
            ),
            line(
                Source::Bot,
                Level::Warn,
                "2026-11-30T20:16:44.881034Z  WARN djs_rs::rest: rate limited, retrying in 512ms",
            ),
            line(
                Source::Bot,
                Level::Error,
                "2026-11-30T20:17:02.004771Z ERROR moderation: /ban: Missing Permissions (50013)",
            ),
        ] {
            state.push(at);
        }
        state.show_logs += 1;
    });
    shots.save(&shot, "editor-logs");
    shots.state(&shot, |state, _| {
        state.run = crate::run::Run::Busy("Kompilowanie bota…".to_owned());
    });
    shots.save(&shot, "editor-busy");
}

fn message_screens(shots: &mut Shots) {
    if !shots.wants("message") {
        return;
    }
    // The node of a type, and with a field filled in when one is named.
    for (template, kind, filled, name) in [
        ("welcome", "core.send_message", "", "message-welcome"),
        ("roles", "core.reply", "", "message-roles"),
        ("roles", "core.reply", "menu", "message-roles-menu"),
        ("report", "core.form", "", "message-report-form"),
        ("report", "core.reply", "", "message-report-reply"),
        ("levels", "core.memory_change", "", "message-levels-memory"),
        (
            "levels",
            "core.reply",
            "embed_title",
            "message-levels-embed",
        ),
    ] {
        let root = shots.project(template);
        let shot = shots.open(DARK, Some(root));
        let mut found = false;
        shots.state(&shot, |state, cx| {
            for graph in 0..state.project.graphs.len() {
                let node = state.project.graphs[graph]
                    .graph
                    .nodes
                    .iter()
                    .find(|(_, node)| {
                        node.kind == kind && (filled.is_empty() || node.props.contains_key(filled))
                    })
                    .map(|(id, _)| id.clone());
                if let Some(node) = node {
                    state.show_node(graph, Some(node), cx);
                    found = true;
                    break;
                }
            }
        });
        if found {
            shots.save(&shot, name);
        }
    }
}

fn bot_screens(shots: &mut Shots) {
    if !shots.wants("bot") {
        return;
    }
    let root = shots.project("moderation");
    let shot = shots.open(DARK, Some(root));
    shots.state(&shot, |state, _| state.bot_selected = true);
    shots.save(&shot, "bot-settings");
    shots.click(&shot, "connect-discord");
    shots.save(&shot, "bot-guide");
}

fn tab_screens(shots: &mut Shots) {
    if shots.wants("settings") {
        let root = shots.project("moderation");
        let shot = shots.open(DARK, Some(root));
        shots.click(&shot, "toolbar-settings");
        shots.save(&shot, "settings");
    }
    if shots.wants("code") {
        let root = shots.project("moderation");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/lib.rs"),
            "//! The bot's own code.\n\n/// Adds two numbers.\npub async fn add(a: f64, b: f64) -> f64 {\n    a + b\n}\n",
        )
        .unwrap();
        let shot = shots.open(DARK, Some(root));
        shots.state(&shot, |_, cx| {
            cx.emit(crate::state::OpenCode {
                path: Path::new("src/lib.rs").to_owned(),
                line: None,
            });
        });
        shots.save(&shot, "code-src");
        shots.state(&shot, |state, cx| {
            let path = state
                .generated()
                .and_then(|output| output.files.keys().find(|p| p.ends_with("ban.rs")).cloned());
            if let Some(path) = path {
                cx.emit(crate::state::OpenCode { path, line: None });
            }
        });
        shots.save(&shot, "code-generated");
    }
}

fn market_screens(shots: &mut Shots) {
    if !shots.wants("market") {
        return;
    }
    let item = |kind: &str, id: &str, name: &str, about: &str| {
        serde_json::json!({
            "kind": kind, "id": id, "name": name, "author": "kotoanidev", "version": "1.0.0",
            "description": { "en": about, "pl": about },
            "url": format!("https://raw.githubusercontent.com/kotoanidev/rustbot-marketplace/main/items/{id}.json"),
            "sha256": "0".repeat(64), "size": 4096
        })
    };
    let index = serde_json::to_vec(&serde_json::json!({ "schema": 1, "items": [
        item("plugin", "example", "Example plugin", "Adds a node that shouts a text."),
        item("template", "tickets", "Tickets", "Private ticket channels opened with a button."),
        item("template", "verification", "Verification", "New members get a role after a click."),
        item("template", "suggestions", "Suggestions", "Members send ideas with a form."),
        item("template", "economy", "Economy", "Coins, daily rewards, work and a ranking."),
        item("theme", "nord", "Nord", "An arctic, north-bluish theme."),
    ] }))
    .unwrap();
    for (name, works) in [("market", true), ("market-failed", false)] {
        let index = index.clone();
        let source: Arc<crate::market::Fetch> = Arc::new(move |asked: &str, _| {
            if works && asked == crate::market::INDEX {
                Ok(index.clone())
            } else {
                Err("no network".to_owned())
            }
        });
        let folders = crate::market::Folders {
            record: shots.dir.path().join("market.json"),
            templates: shots.dir.path().join("templates"),
            themes: shots.dir.path().join("themes"),
        };
        let shot = shots.open(DARK, None);
        let mut panel = None;
        let window = shots
            .cx
            .open_window(size(px(1280.), px(800.)), |window, cx| {
                let view = cx
                    .new(|cx| crate::panels::MarketPanel::with(source, Some(folders), window, cx));
                panel = Some(view.clone());
                cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
            })
            .unwrap();
        let shot = Shot {
            window: window.into(),
            workspace: shot.workspace,
        };
        shots.save(&shot, name);
    }
}

#[test]
#[ignore = "writes PNGs to the folder in RUSTBOT_SHOTS"]
fn shots() {
    let _texts = crate::i18n::TEXT_LOCK.lock();
    let mut shots = Shots::new();
    welcome_screens(&mut shots);
    showcase_screens(&mut shots);
    far_screens(&mut shots);
    search_screens(&mut shots);
    editor_screens(&mut shots);
    message_screens(&mut shots);
    bot_screens(&mut shots);
    tab_screens(&mut shots);
    market_screens(&mut shots);
}
