//! What the panels show: the open project and what is selected in it. Every panel observes
//! one `Entity<AppState>` and redraws when it changes.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui_kit::{Context, Task};
use rustbot_core::{
    Graph, GraphFile, GraphKind, Layout, MemoryScope, MemoryType, MemoryVar, NodeId, Project,
    Registry,
};

use crate::i18n::t_with;

/// How long autosave waits after the last change (D-068).
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How many changes can be undone.
const UNDO_LIMIT: usize = 200;
/// How many log lines are kept; older ones are dropped.
const LOG_LIMIT: usize = 5000;

/// Where a line in the Logs panel comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// The app itself: steps, results and errors.
    App,
    /// The output of installing the toolchain or building the bot.
    Build,
    /// What the running bot prints.
    Bot,
}

/// How serious a line is, which sets its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Info,
    Warn,
    Error,
}

/// A line in the Logs panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) source: Source,
    pub(crate) level: Level,
    pub(crate) text: String,
}

impl Line {
    /// A line of the build's or the bot's output. Its level is read from the text: cargo's
    /// `error:`/`warning:` and tracing's `ERROR`/`WARN`. Anything else the bot writes to
    /// stderr is an error: a panic, or the error it exits with.
    pub(crate) fn output(source: Source, text: String, stderr: bool) -> Self {
        let level = level_of(&text).unwrap_or(if stderr && source == Source::Bot {
            Level::Error
        } else {
            Level::Info
        });
        Self {
            source,
            level,
            text,
        }
    }
}

fn level_of(text: &str) -> Option<Level> {
    let start = text.trim_start();
    if start.starts_with("error:") || start.starts_with("error[") {
        return Some(Level::Error);
    }
    if start.starts_with("warning:") {
        return Some(Level::Warn);
    }
    // tracing: "2026-11-23T10:00:00.000000Z  WARN target: message"
    text.split_whitespace().take(2).find_map(|word| match word {
        "ERROR" => Some(Level::Error),
        "WARN" => Some(Level::Warn),
        "INFO" | "DEBUG" | "TRACE" => Some(Level::Info),
        _ => None,
    })
}

pub(crate) struct AppState {
    pub(crate) project: Project,
    /// The built-in node types and the installed plugins'.
    pub(crate) registry: Registry,
    /// The installed plugins, which make their nodes' code (D-189).
    pub(crate) plugins: std::sync::Arc<crate::plugins::Plugins>,
    /// The graph in the editor, as an index into `project.graphs`.
    pub(crate) open_graph: Option<usize>,
    /// The node whose form the properties panel shows.
    pub(crate) selected_node: Option<NodeId>,
    /// "Bot" is selected in the project tree, so Properties shows the bot's settings
    /// while no node is selected (D-217).
    pub(crate) bot_selected: bool,
    /// Whether the bot's token is in the keyring, once the bot settings have looked;
    /// `None` while unknown, or when the keyring cannot be read.
    pub(crate) token_saved: Option<bool>,
    /// Requests for the editor to bring the selected node into view, counted (D-090).
    pub(crate) reveal: u64,
    /// Counted up when Logs should open (an error, or Run or an export starting), and
    /// Problems (Run refused for them), so the bottom panel can start closed (D-217).
    pub(crate) show_logs: u64,
    pub(crate) show_problems: u64,
    /// What the app, the build and the bot printed, oldest first.
    pub(crate) logs: Vec<Line>,
    /// How many lines were dropped from the start of `logs`.
    pub(crate) logs_dropped: usize,
    /// The private toolchain, or `None` when the home folder is unknown.
    pub(crate) toolchain: Option<rustbot_toolchain::Toolchain>,
    /// What the bot is doing (D-071).
    pub(crate) run: crate::run::Run,
    /// The bot hosted on this PC, if it is (D-022).
    pub(crate) hosted: crate::host::Hosted,
    /// The bot published to RustBot Cloud, if it is (D-171).
    pub(crate) published: crate::publish::Published,
    /// Code help from rust-analyzer (D-178).
    pub(crate) analyzer: crate::lsp::Analyzer,
    /// GitHub, and the project's repository there (D-179–D-182).
    pub(crate) github: crate::github::GitHub,
    /// Earlier versions of graphs, newest last: `(index in project.graphs, file)`.
    undo: Vec<(usize, GraphFile)>,
    redo: Vec<(usize, GraphFile)>,
    /// Graphs changed since they were last saved.
    unsaved: BTreeSet<usize>,
    /// The last save left a graph unsaved, and nothing has changed since.
    save_failed: bool,
    save: Option<Task<()>>,
    /// The code made last, for [`Self::generated`].
    generated: std::cell::RefCell<Option<Generated>>,
}

/// Generated code and what it was made from.
struct Generated {
    graphs: Vec<(rustbot_core::GraphKind, String, rustbot_core::Graph)>,
    manifest: rustbot_core::Manifest,
    plugins: std::sync::Arc<crate::plugins::Plugins>,
    output: Option<std::sync::Arc<rustbot_codegen::Output>>,
}

/// Whether the graphs are on disk (D-224).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Save {
    Saved,
    /// Changed, and saved after a short pause.
    Pending,
    /// The last save failed: the logs say why, and the next change tries again.
    Failed,
}

/// The bot settings ask for the Developer Portal guide (D-133).
pub(crate) struct OpenGuide;

impl gpui_kit::EventEmitter<OpenGuide> for AppState {}

/// The guide kept a token or a test server, so the bot settings read them again.
pub(crate) struct BotKept;

impl gpui_kit::EventEmitter<BotKept> for AppState {}

/// Opens a code tab (D-177): `src/…`, or `generated/…` to view, at a 0-based line.
pub(crate) struct OpenCode {
    pub(crate) path: std::path::PathBuf,
    pub(crate) line: Option<u32>,
}

impl gpui_kit::EventEmitter<OpenCode> for AppState {}

/// Code tabs save what was typed now, before a build.
pub(crate) struct SaveCode;

impl gpui_kit::EventEmitter<SaveCode> for AppState {}

/// Code help started, or rust-analyzer sent new diagnostics (D-178).
pub(crate) struct CodeHelp;

impl gpui_kit::EventEmitter<CodeHelp> for AppState {}

impl AppState {
    pub(crate) fn new(project: Project, cx: &mut Context<'_, Self>) -> Self {
        // Whatever is still waiting for autosave is written when the app quits. The bot that
        // Run started stops here: its task holds this state, and Windows ends the app for an
        // update without dropping either.
        cx.on_app_quit(|this, _| {
            this.save_now();
            if matches!(this.run, crate::run::Run::Running(_)) {
                this.run = crate::run::Run::Stopped;
            }
            crate::host::resume_on_quit(this);
            crate::publish::resume_on_quit(this);
            async {}
        })
        .detach();
        crate::host::watch(cx);
        crate::publish::watch(cx);
        // The first command is open, so a new project starts on its /ping graph.
        let open_graph = (!project.graphs.is_empty()).then_some(0);
        let plugins = crate::plugins::current(cx);
        let registry = plugins.registry(project.manifest.memory.clone());
        Self {
            project,
            registry,
            plugins,
            open_graph,
            selected_node: None,
            bot_selected: false,
            token_saved: None,
            reveal: 0,
            show_logs: 0,
            show_problems: 0,
            logs: Vec::new(),
            logs_dropped: 0,
            toolchain: rustbot_toolchain::Toolchain::locate().ok(),
            run: crate::run::Run::Stopped,
            hosted: crate::host::Hosted::default(),
            published: crate::publish::Published::default(),
            analyzer: crate::lsp::Analyzer::default(),
            github: crate::github::GitHub::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            unsaved: BTreeSet::new(),
            save_failed: false,
            save: None,
            generated: std::cell::RefCell::default(),
        }
    }

    /// Uses the plugins as they are now: their node types, and their code.
    pub(crate) fn set_plugins(&mut self, plugins: std::sync::Arc<crate::plugins::Plugins>) {
        self.registry = plugins.registry(self.project.manifest.memory.clone());
        self.plugins = plugins;
    }

    /// `generated/` for the project, with the plugins' nodes.
    pub(crate) fn generate(&self) -> Result<rustbot_codegen::Output, rustbot_codegen::Error> {
        rustbot_codegen::generate_with(&self.project, &self.registry, &*self.plugins)
    }

    /// [`Self::generate`] for showing, `None` when it fails. It is made again only when
    /// the graphs, the manifest or the plugins changed: dragging a node moves it on every
    /// frame but changes no code, and a large project takes longer than a frame (D-038).
    pub(crate) fn generated(&self) -> Option<std::sync::Arc<rustbot_codegen::Output>> {
        let same = |made: &Generated| {
            std::sync::Arc::ptr_eq(&made.plugins, &self.plugins)
                && made.manifest == self.project.manifest
                && made.graphs.len() == self.project.graphs.len()
                && self.project.graphs.iter().zip(&made.graphs).all(
                    |(file, (kind, name, graph))| {
                        file.kind == *kind && file.name == *name && file.graph == *graph
                    },
                )
        };
        if let Some(made) = self.generated.borrow().as_ref().filter(|made| same(made)) {
            return made.output.clone();
        }
        let output = self.generate().ok().map(std::sync::Arc::new);
        *self.generated.borrow_mut() = Some(Generated {
            graphs: self
                .project
                .graphs
                .iter()
                .map(|file| (file.kind, file.name.clone(), file.graph.clone()))
                .collect(),
            manifest: self.project.manifest.clone(),
            plugins: self.plugins.clone(),
            output: output.clone(),
        });
        output
    }

    /// Adds a line to the Logs panel.
    pub(crate) fn push(&mut self, line: Line) {
        if self.logs.len() >= LOG_LIMIT {
            self.logs.drain(..LOG_LIMIT / 10);
            self.logs_dropped += LOG_LIMIT / 10;
        }
        self.logs.push(line);
    }

    /// Adds a message of the app to the Logs panel.
    pub(crate) fn log(&mut self, text: String) {
        self.push(Line {
            source: Source::App,
            level: Level::Info,
            text,
        });
    }

    /// Adds an error of the app to the Logs panel.
    pub(crate) fn log_error(&mut self, text: String) {
        self.show_logs += 1;
        self.push(Line {
            source: Source::App,
            level: Level::Error,
            text,
        });
    }

    /// Opens graph `graph` with `node` selected, and has the editor show it (D-090).
    pub(crate) fn show_node(
        &mut self,
        graph: usize,
        node: Option<NodeId>,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_graph = Some(graph);
        self.selected_node = node;
        self.bot_selected = false;
        self.reveal += 1;
        cx.notify();
    }

    /// The graph in the editor.
    pub(crate) fn open_file(&self) -> Option<&GraphFile> {
        self.project.graphs.get(self.open_graph?)
    }

    /// Changes the open graph with `change`, which `undoable` lets Ctrl+Z take back. A drag
    /// is one undoable step followed by plain ones. After an undo, any change is a step of
    /// its own, or a redo would lose it. It is saved after a short pause.
    pub(crate) fn edit(
        &mut self,
        undoable: bool,
        cx: &mut Context<'_, Self>,
        change: impl FnOnce(&mut GraphFile, &Registry),
    ) {
        let Some(ix) = self.open_graph else { return };
        let Some(file) = self.project.graphs.get_mut(ix) else {
            return;
        };
        if undoable || !self.redo.is_empty() {
            self.undo.push((ix, file.clone()));
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        change(file, &self.registry);
        self.changed(ix, cx);
    }

    /// Whether there is a change to take back, or with `redo`, one to redo.
    pub(crate) fn can_undo(&self, redo: bool) -> bool {
        !if redo { &self.redo } else { &self.undo }.is_empty()
    }

    /// Whether the graphs are on disk, for the toolbar (D-224).
    pub(crate) fn save_state(&self) -> Save {
        match (self.unsaved.is_empty(), self.save_failed) {
            (true, _) => Save::Saved,
            (false, false) => Save::Pending,
            (false, true) => Save::Failed,
        }
    }

    /// Takes back the last undoable change, or redoes the last undone one.
    pub(crate) fn undo(&mut self, redo: bool, cx: &mut Context<'_, Self>) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some((ix, file)) = from.pop() else { return };
        let Some(current) = self.project.graphs.get_mut(ix) else {
            return;
        };
        to.push((ix, std::mem::replace(current, file)));
        if self.open_graph != Some(ix) {
            self.bot_selected = false;
        }
        self.open_graph = Some(ix);
        let selected_gone = self
            .selected_node
            .as_ref()
            .is_some_and(|node| !self.project.graphs[ix].graph.nodes.contains_key(node));
        if selected_gone {
            self.selected_node = None;
        }
        self.changed(ix, cx);
    }

    fn changed(&mut self, ix: usize, cx: &mut Context<'_, Self>) {
        self.unsaved.insert(ix);
        self.save_failed = false;
        self.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.save_now();
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Adds a graph of `kind` called `name`, started by a `trigger` node, and opens it
    /// (D-092). A command's name is also the command's. The file of `/aux` is another, since
    /// Windows has no `aux.json`.
    pub(crate) fn add_graph(
        &mut self,
        kind: GraphKind,
        name: &str,
        trigger: &str,
        cx: &mut Context<'_, Self>,
    ) -> Result<(), rustbot_core::Error> {
        let file_name = if rustbot_core::is_device_name(name) {
            self.free_name(kind, &format!("{name}_command"))
        } else {
            name.to_owned()
        };
        let mut file = GraphFile {
            kind,
            name: file_name,
            graph: Graph::default(),
            layout: Layout::default(),
        };
        let id = crate::canvas::add_node(&mut file, &self.registry, trigger, [80., 80.]);
        if kind == GraphKind::Command
            && let Some(node) = file.graph.nodes.get_mut(&id)
        {
            node.props.insert("name".to_owned(), name.into());
        }
        self.project.save_graph(&file)?;
        self.project.graphs.push(file);
        self.open_graph = Some(self.project.graphs.len() - 1);
        self.selected_node = None;
        self.bot_selected = false;
        cx.notify();
        Ok(())
    }

    /// `base` if no graph of `kind` has that name, else `base_2`, `base_3`, …
    pub(crate) fn free_name(&self, kind: GraphKind, base: &str) -> String {
        let taken = |name: &str| {
            self.project
                .graphs
                .iter()
                .any(|file| file.kind == kind && file.name == name)
        };
        (1..=self.project.graphs.len() + 1)
            .map(|n| {
                if n == 1 {
                    base.to_owned()
                } else {
                    format!("{base}_{n}")
                }
            })
            .find(|name| !taken(name))
            .unwrap_or_else(|| base.to_owned())
    }

    /// Deletes graph `ix` and its files (D-092). Its undo steps go, and the others follow
    /// the graphs' new places.
    pub(crate) fn delete_graph(&mut self, ix: usize, cx: &mut Context<'_, Self>) {
        self.save_now();
        if let Err(e) = self.project.delete_graph(ix) {
            self.log_error(e.to_string());
            cx.notify();
            return;
        }
        let shift = |i: usize| (i != ix).then(|| if i > ix { i - 1 } else { i });
        for steps in [&mut self.undo, &mut self.redo] {
            *steps = std::mem::take(steps)
                .into_iter()
                .filter_map(|(i, file)| Some((shift(i)?, file)))
                .collect();
        }
        self.unsaved = std::mem::take(&mut self.unsaved)
            .into_iter()
            .filter_map(shift)
            .collect();
        self.open_graph = match self.open_graph.map(shift) {
            Some(Some(open)) => Some(open),
            // The open graph went: open the first one left.
            _ => (!self.project.graphs.is_empty()).then_some(0),
        };
        self.selected_node = None;
        cx.notify();
    }

    /// Adds the memory variable `name` of type `ty` (D-109), kept per user on each server,
    /// the most common kind (warnings, XP).
    pub(crate) fn add_memory(&mut self, name: &str, ty: MemoryType, cx: &mut Context<'_, Self>) {
        self.project.manifest.memory.push(MemoryVar {
            name: name.to_owned(),
            ty,
            scope: MemoryScope::Member,
            initial: String::new(),
        });
        self.manifest_changed(cx);
    }

    /// Renames memory variable `ix` to `name`, in every node and template too (D-109).
    // shortcut: undo steps taken before keep the old name; clear or rewrite them if it
    // confuses people.
    pub(crate) fn rename_memory(&mut self, ix: usize, name: &str, cx: &mut Context<'_, Self>) {
        let Some(old) = self
            .project
            .manifest
            .memory
            .get(ix)
            .map(|var| var.name.clone())
        else {
            return;
        };
        for (graph, file) in self.project.graphs.iter_mut().enumerate() {
            for node in file.graph.nodes.values_mut() {
                if self.registry.rename_memory(node, &old, name) {
                    self.unsaved.insert(graph);
                }
            }
        }
        name.clone_into(&mut self.project.manifest.memory[ix].name);
        self.save_now();
        self.manifest_changed(cx);
    }

    /// Changes memory variable `ix`.
    pub(crate) fn change_memory(
        &mut self,
        ix: usize,
        change: impl FnOnce(&mut MemoryVar),
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(var) = self.project.manifest.memory.get_mut(ix) {
            change(var);
            self.manifest_changed(cx);
        }
    }

    /// Deletes memory variable `ix`. The values the bot kept stay in its `data.json`, and
    /// nodes that use it show a problem.
    pub(crate) fn delete_memory(&mut self, ix: usize, cx: &mut Context<'_, Self>) {
        if ix >= self.project.manifest.memory.len() {
            return;
        }
        self.project.manifest.memory.remove(ix);
        self.manifest_changed(cx);
    }

    /// Sets the bot's license (D-136) and writes `project.toml`.
    pub(crate) fn set_license(&mut self, license: &str, cx: &mut Context<'_, Self>) {
        license.clone_into(&mut self.project.manifest.bot.license);
        self.manifest_changed(cx);
    }

    /// Checks graphs against the memory and writes `project.toml`.
    // shortcut: memory and license changes have no undo, unlike graphs; add it if people ask.
    fn manifest_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.registry
            .set_memory(self.project.manifest.memory.clone());
        if let Err(e) = self.project.save_manifest() {
            let error = e.to_string();
            self.log_error(t_with(
                "error-save",
                &[("file", "project.toml"), ("error", &error)],
            ));
        }
        crate::lsp::sync(self);
        cx.notify();
    }

    /// Writes every graph changed since the last save. A failure goes to the logs and the
    /// graph stays unsaved, so the next change tries again.
    pub(crate) fn save_now(&mut self) {
        for ix in std::mem::take(&mut self.unsaved) {
            let Some(file) = self.project.graphs.get(ix) else {
                continue;
            };
            if let Err(e) = self.project.save_graph(file) {
                let error = e.to_string();
                let text = t_with("error-save", &[("file", &file.name), ("error", &error)]);
                self.log_error(text);
                self.unsaved.insert(ix);
            }
        }
        self.save_failed = !self.unsaved.is_empty();
        crate::lsp::sync(self);
    }
}

/// The nodes that use memory variable `name`, picked or in a template: `(graph, node)`.
pub(crate) fn memory_uses(
    project: &Project,
    registry: &Registry,
    name: &str,
) -> Vec<(usize, NodeId)> {
    let mut uses = Vec::new();
    for (graph, file) in project.graphs.iter().enumerate() {
        for (id, node) in &file.graph.nodes {
            if registry.uses_memory(node, name) {
                uses.push((graph, id.clone()));
            }
        }
    }
    uses
}

#[cfg(test)]
mod tests {
    use super::{Level, Line, Source};

    /// A node moved changes no code, so the code is not made again; an edit makes it.
    #[gpui_kit::test]
    fn code_is_made_again_only_when_it_can_change(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext as _;
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let state = cx.new(|cx| {
            let mut state = super::AppState::new(project, cx);
            state.toolchain = None;
            state
        });
        cx.update(|cx| {
            state.update(cx, |state, _| {
                let first = state.generated().unwrap();
                let file = &mut state.project.graphs[0];
                let node = file.graph.nodes.keys().next().unwrap().clone();
                file.layout.nodes.insert(node.clone(), [500.0, 500.0]);
                assert!(std::sync::Arc::ptr_eq(&first, &state.generated().unwrap()));
                state.project.graphs[0].name.push_str("_two");
                assert!(!std::sync::Arc::ptr_eq(&first, &state.generated().unwrap()));
            });
        });
    }

    /// The bot stops when the app quits, although Run's own task still holds the state.
    #[gpui_kit::test]
    fn the_bot_stops_when_the_app_quits(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext as _;
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        // It says that it runs, and would go on for a minute.
        let bot = dir.path().join("bot.cmd");
        let lines = if cfg!(windows) {
            "@echo ready\r\n@ping -n 60 127.0.0.1 > nul\r\n"
        } else {
            "#!/bin/sh\necho ready\nexec sleep 60\n"
        };
        std::fs::write(&bot, lines).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&bot, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let (logs, printed) = std::sync::mpsc::channel();
        let bot = rustbot_runner::Bot::start(&bot, "t0k3n", None, &logs).unwrap();
        drop(logs);
        assert_eq!(printed.recv().unwrap().text, "ready");
        let state = cx.new(|cx| {
            let mut state = super::AppState::new(project, cx);
            state.run = crate::run::Run::Running(bot);
            state
        });
        cx.quit();
        // Its output ends with it.
        let minute = std::time::Duration::from_secs(20);
        assert!(matches!(
            printed.recv_timeout(minute),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ));
        drop(state);
    }

    fn level(source: Source, text: &str, stderr: bool) -> Level {
        Line::output(source, text.to_owned(), stderr).level
    }

    #[test]
    fn levels_come_from_cargo_tracing_and_stderr() {
        let build = |text| level(Source::Build, text, true);
        assert_eq!(build("error[E0425]: cannot find value `x`"), Level::Error);
        assert_eq!(build("warning: unused variable: `y`"), Level::Warn);
        assert_eq!(build("   Compiling djs-rs v0.1.0-alpha.2"), Level::Info);
        let bot = |text, stderr| level(Source::Bot, text, stderr);
        assert_eq!(
            bot("2026-11-23T10:00:00.1Z  WARN djs_rs: slow", false),
            Level::Warn
        );
        assert_eq!(
            bot("2026-11-23T10:00:00.1Z ERROR djs_rs: failed", false),
            Level::Error
        );
        assert_eq!(
            bot("2026-11-23T10:00:00.1Z  INFO djs_rs: ready", true),
            Level::Info
        );
        assert_eq!(bot("Ready as bot#0001", false), Level::Info);
        assert_eq!(bot("Error: Rest(...)", true), Level::Error);
        assert_eq!(bot("errors are fine here", false), Level::Info);
    }
}
