//! The search of Ctrl+K (D-224): one field that finds commands, events, nodes by what they
//! show, the user's code files, recent projects, templates and the app's own actions.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, Icon, IndexPath, h_flex};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Styled as _, Window, div, px, rems,
};
use rustbot_core::{GraphKind, Node, NodeId};
use serde_json::Value;

use super::start::folder_label;
use super::{Hosting, Workspace, hosting_actions};
use crate::i18n::t;
use crate::panels::{category_color, node_title};
use crate::run::Run;
use crate::state::{AppState, OpenCode};
use crate::summary::{Line, summary};
use crate::ui::{SMALL, hint};

/// The most nodes found at once: more are found by typing more.
const NODES: usize = 40;
/// How much of a node's text is searched, in characters.
const TEXT: usize = 4000;

pub(super) struct Search {
    state: Entity<CommandState>,
    entries: Vec<Entry>,
    /// The entries found, by section, as the list shows them.
    found: Vec<(Section, Vec<usize>)>,
    /// What had the focus before, which gets it back.
    before: Option<FocusHandle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Graphs,
    Nodes,
    Code,
    Projects,
    Templates,
    Actions,
}

impl Section {
    const ALL: [Self; 6] = [
        Self::Graphs,
        Self::Nodes,
        Self::Code,
        Self::Projects,
        Self::Templates,
        Self::Actions,
    ];

    fn name(self) -> String {
        t(match self {
            Self::Graphs => "search-graphs",
            Self::Nodes => "search-nodes",
            Self::Code => "tree-code",
            Self::Projects => "welcome-recent",
            Self::Templates => "start-templates",
            Self::Actions => "search-actions",
        })
    }
}

/// Something to find, and what choosing it does.
struct Entry {
    section: Section,
    icon: IconName,
    /// The icon's colour, if not the usual grey: a node's category.
    color: Option<Hsla>,
    name: String,
    /// Shown after the name, such as a reply's text.
    about: String,
    /// Shown at the end of the row, such as the graph a node is in.
    place: String,
    /// More text that finds it.
    text: String,
    goal: Goal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Goal {
    Show(usize, Option<NodeId>),
    Code(PathBuf),
    Open(PathBuf),
    Template(usize),
    Do(Action),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Run,
    Stop,
    Undo,
    Redo,
    Hosting(Hosting),
    Bot,
    Logs,
    Problems,
    Guide,
    NewProject,
    OpenProject,
    CloseProject,
    Market,
    Settings,
}

impl Action {
    fn entry(self) -> Entry {
        let (icon, name) = match self {
            Self::Run => (IconName::Play, "run"),
            Self::Stop => (IconName::Square, "stop"),
            Self::Undo => (IconName::Undo2, "toolbar-undo"),
            Self::Redo => (IconName::Redo2, "toolbar-redo"),
            Self::Hosting(Hosting::Export) => (IconName::Server, "hosting-export"),
            Self::Hosting(Hosting::Host) => (IconName::Server, "hosting-host"),
            Self::Hosting(Hosting::Publish) => (IconName::Cloud, "hosting-publish"),
            Self::Bot => (IconName::Bot, "bot-settings"),
            Self::Logs => (IconName::Terminal, "panel-logs"),
            Self::Problems => (IconName::TriangleAlert, "panel-problems"),
            Self::Guide => (IconName::ExternalLink, "guide-title"),
            Self::NewProject => (IconName::Plus, "new-project"),
            Self::OpenProject => (IconName::FolderOpen, "open-project"),
            Self::CloseProject => (IconName::Close, "close-project"),
            Self::Market => (IconName::Store, "market"),
            Self::Settings => (IconName::Settings, "settings"),
        };
        Entry {
            section: Section::Actions,
            icon,
            color: None,
            name: t(name),
            about: String::new(),
            place: String::new(),
            text: String::new(),
            goal: Goal::Do(self),
        }
    }
}

/// What can be done now in the open project. As in the menus, what builds the bot or
/// leaves the project waits while the bot runs or builds.
fn actions(app: &AppState) -> Vec<Action> {
    let mut actions = Vec::new();
    let stopped = matches!(app.run, Run::Stopped);
    match app.run {
        Run::Stopped => actions.push(Action::Run),
        Run::Running(_) => actions.push(Action::Stop),
        Run::Busy(_) => {}
    }
    for (redo, action) in [(false, Action::Undo), (true, Action::Redo)] {
        if app.can_undo(redo) {
            actions.push(action);
        }
    }
    if stopped {
        actions.extend(hosting_actions(app).into_iter().map(Action::Hosting));
    }
    actions.extend([
        Action::Bot,
        Action::Guide,
        Action::Logs,
        Action::Problems,
        Action::Market,
        Action::Settings,
    ]);
    if stopped {
        actions.extend([Action::OpenProject, Action::CloseProject]);
    }
    actions
}

/// The project's graphs, and the nodes of each by what they show.
fn project_entries(app: &AppState, cx: &App) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (ix, file) in app.project.graphs.iter().enumerate() {
        let name = crate::panels::graph_label(file);
        let (icon, category) = match file.kind {
            GraphKind::Command => (IconName::SquareSlash, "tree-commands"),
            GraphKind::Event => (IconName::Zap, "tree-events"),
        };
        // A command's own node is the command: its description and options find it.
        let own = |node: &&Node| node.kind == "core.slash_command";
        let lines = file.graph.nodes.values().find(own).and_then(|node| {
            let kind = app.registry.get(&node.kind)?;
            Some((first(summary(node, kind)), text_of(node)))
        });
        let (about, text) = lines.unwrap_or_default();
        entries.push(Entry {
            section: Section::Graphs,
            icon,
            color: None,
            name: name.clone(),
            about,
            place: t(category),
            text,
            goal: Goal::Show(ix, None),
        });
        for (id, node) in &file.graph.nodes {
            if own(&node) {
                continue;
            }
            let kind = app.registry.get(&node.kind);
            let category = kind.map(|kind| kind.category);
            entries.push(Entry {
                section: Section::Nodes,
                icon: crate::summary::icon(&node.kind, category),
                color: Some(category_color(category, cx)),
                name: node_title(node, kind),
                about: kind.map_or_default(|kind| first(summary(node, kind))),
                place: name.clone(),
                text: text_of(node),
                goal: Goal::Show(ix, Some(id.clone())),
            });
        }
    }
    entries
}

/// The files of the user's code, as the project tree names them.
fn code_entries(app: &AppState) -> impl Iterator<Item = Entry> {
    crate::code::files(&app.project)
        .into_iter()
        .map(|(name, path)| Entry {
            section: Section::Code,
            icon: IconName::FileCode,
            color: None,
            name,
            about: String::new(),
            place: String::new(),
            text: String::new(),
            goal: Goal::Code(path),
        })
}

/// The first line of a node's summary as plain text.
fn first(lines: Vec<Line>) -> String {
    match lines.into_iter().next() {
        Some(Line::Text { label: None, text }) => text,
        Some(Line::Text {
            label: Some(label),
            text,
        }) => format!("{label}: {text}"),
        Some(Line::On(name)) => name,
        Some(Line::Names(names)) => names.join(", "),
        None => String::new(),
    }
}

/// Every text `node` holds, such as a message or an option's name.
fn text_of(node: &Node) -> String {
    let mut text = String::new();
    for value in node.props.values() {
        texts(value, &mut text);
    }
    text
}

/// Adds every text in `value` to `to`, up to [`TEXT`].
fn texts(value: &Value, to: &mut String) {
    let left = TEXT.saturating_sub(to.len());
    if left == 0 {
        return;
    }
    match value {
        Value::String(text) => {
            to.extend(text.chars().take(left));
            to.push('\n');
        }
        Value::Array(items) => items.iter().for_each(|item| texts(item, to)),
        Value::Object(map) => map.values().for_each(|item| texts(item, to)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// How well `entry` answers `query` (in lower case); less is better, and `None` is not at
/// all.
fn rank(entry: &Entry, query: &str) -> Option<u8> {
    let name = entry.name.to_lowercase();
    if name.trim_start_matches('/').starts_with(query) || name.starts_with(query) {
        Some(0)
    } else if name.contains(query) {
        Some(1)
    } else if entry.text.to_lowercase().contains(query) {
        Some(2)
    } else {
        // "ban reply" finds a reply in /ban: each word is in its name, place or text.
        let all = format!("{name} {} {}", entry.place, entry.text).to_lowercase();
        let mut words = query.split_whitespace();
        (query.contains(' ') && words.all(|word| all.contains(word))).then_some(3)
    }
}

/// What `query` finds among `entries`, by section. Without a query, everything but the
/// nodes, which are many.
fn find(entries: &[Entry], query: &str) -> Vec<(Section, Vec<usize>)> {
    let query = query.trim().to_lowercase();
    let mut found = Vec::new();
    for section in Section::ALL {
        let mut ranked: Vec<(u8, usize)> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.section == section)
            .filter(|_| !(query.is_empty() && section == Section::Nodes))
            .filter_map(|(ix, entry)| Some((rank(entry, &query)?, ix)))
            .collect();
        ranked.sort_unstable();
        if section == Section::Nodes {
            ranked.truncate(NODES);
        }
        if !ranked.is_empty() {
            found.push((section, ranked.into_iter().map(|(_, ix)| ix).collect()));
        }
    }
    found
}

impl Workspace {
    /// Opens the search, or closes it. The wizard and the guide have their own way out.
    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.search.is_some() {
            return self.close_search(window, cx);
        }
        if self.wizard.is_some() || self.guide.is_some() {
            return;
        }
        let mut entries = Vec::new();
        if let Some((state, _)) = &self.open {
            let app = state.read(cx);
            entries.extend(project_entries(app, cx));
            entries.extend(code_entries(app));
            entries.extend(actions(app).into_iter().map(Action::entry));
        } else {
            entries.extend(self.start_entries());
            let actions = [
                Action::NewProject,
                Action::OpenProject,
                Action::Market,
                Action::Settings,
            ];
            entries.extend(actions.into_iter().map(Action::entry));
        }
        let state = cx.new(|cx| CommandState::new(window, cx));
        let before = window.focused(cx);
        self.search = Some(Search {
            found: find(&entries, ""),
            state: state.clone(),
            entries,
            before,
        });
        state.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(search) = self.search.take() else {
            return;
        };
        if let Some(before) = search.before {
            before.focus(window, cx);
        }
        cx.notify();
    }

    /// The projects and the templates of the start page.
    fn start_entries(&self) -> Vec<Entry> {
        let entry = |section, icon, name, about, goal| Entry {
            section,
            icon,
            color: None,
            name,
            about,
            place: String::new(),
            text: String::new(),
            goal,
        };
        let recent = self.start.iter().flat_map(super::start::Start::roots);
        let recent = recent.map(|root| {
            let (name, path) = folder_label(root);
            let goal = Goal::Open(root.to_owned());
            entry(Section::Projects, IconName::Bot, name, path, goal)
        });
        let templates = self.template_cards().into_iter().enumerate();
        let templates = templates.map(|(ix, (icon, name, about))| {
            entry(Section::Templates, icon, name, about, Goal::Template(ix))
        });
        recent.chain(templates).collect()
    }

    fn choose(&mut self, at: IndexPath, window: &mut Window, cx: &mut Context<'_, Self>) {
        let goal = self.search.as_ref().and_then(|search| {
            let (_, entries) = search.found.get(at.section)?;
            Some(search.entries.get(*entries.get(at.row)?)?.goal.clone())
        });
        self.close_search(window, cx);
        match goal {
            Some(Goal::Show(graph, node)) => {
                if let Some((state, _)) = &self.open {
                    state.update(cx, |state, cx| state.show_node(graph, node, cx));
                }
            }
            Some(Goal::Code(path)) => {
                if let Some((state, _)) = &self.open {
                    state.update(cx, |_, cx| cx.emit(OpenCode { path, line: None }));
                }
            }
            Some(Goal::Open(root)) => self.open_project(&root, window, cx),
            Some(Goal::Template(ix)) => Self::pick_new_folder(ix, window, cx),
            Some(Goal::Do(action)) => self.act(action, window, cx),
            None => {}
        }
    }

    fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<'_, Self>) {
        match action {
            Action::OpenProject => return Self::pick_folder(window, cx),
            Action::CloseProject => return self.close_project(window, cx),
            Action::NewProject => return self.choose_template(cx),
            Action::Market => return self.open_market(window, cx),
            Action::Settings => return self.open_settings(window, cx),
            Action::Guide => return self.open_guide(window, cx),
            _ => {}
        }
        let Some((state, _)) = self.open.clone() else {
            return;
        };
        match action {
            Action::Run => crate::run::start(state, window, cx),
            Action::Stop => crate::run::stop(&state, cx),
            Action::Undo => state.update(cx, |state, cx| state.undo(false, cx)),
            Action::Redo => state.update(cx, |state, cx| state.undo(true, cx)),
            Action::Hosting(hosting) => hosting.start(state, window, cx),
            Action::Bot => super::show_bot(&state, cx),
            Action::Logs | Action::Problems => {
                let Some(bottom) = &self.bottom else { return };
                let panel = if action == Action::Logs {
                    bottom.logs
                } else {
                    bottom.problems
                };
                self.show_bottom(panel, false, window, cx);
            }
            _ => {}
        }
    }

    /// The search over the window, which a click outside it closes.
    pub(super) fn search_overlay(
        &self,
        cx: &mut Context<'_, Self>,
    ) -> Option<impl IntoElement + use<>> {
        let search = self.search.as_ref()?;
        let this = cx.entity().downgrade();
        let (confirm, cancel) = (this.clone(), this.clone());
        let groups = search.found.iter().map(|(section, found)| {
            let items = found.iter().map(|&ix| item(&search.entries[ix], cx));
            CommandGroup::new().label(section.name()).items(items)
        });
        let mut command = Command::new(&search.state)
            .filterable(false)
            .placeholder(t("search-placeholder"))
            .max_h(px(420.))
            .w(px(620.))
            .shadow_lg()
            .empty(|_, _, cx| div().p(px(12.)).child(hint(t("search-empty"), cx)))
            .on_query(move |query, _, cx| {
                let query = query.to_owned();
                let _ = this.update(cx, |this, cx| {
                    if let Some(search) = &mut this.search {
                        search.found = find(&search.entries, &query);
                    }
                    cx.notify();
                });
            })
            .on_confirm(move |at, window, cx| {
                let _ = confirm.update(cx, |this, cx| this.choose(at, window, cx));
            })
            .on_cancel(move |window, cx| {
                let _ = cancel.update(cx, |this, cx| this.close_search(window, cx));
            });
        for group in groups {
            command = command.group(group);
        }
        let shade = gpui_kit::black().opacity(if cx.theme().mode.is_dark() { 0.4 } else { 0.15 });
        Some(
            div()
                .id("search-shade")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_start()
                .justify_center()
                .pt(px(64.))
                .bg(shade)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_search(window, cx)),
                )
                .child(
                    div()
                        .id("search")
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(command),
                ),
        )
    }
}

/// A row of the search.
fn item(entry: &Entry, cx: &App) -> CommandItem {
    let muted = cx.theme().muted_foreground;
    let (icon, color) = (entry.icon, entry.color.unwrap_or(muted));
    let (name, about) = (entry.name.clone(), entry.about.clone());
    let place = entry.place.clone();
    CommandItem::new().label(name.clone()).child(move |_, _| {
        h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .text_size(rems(1.))
            .child(Icon::new(icon).size(px(16.)).text_color(color))
            .child(div().flex_shrink_0().child(name.clone()))
            .child(
                crate::emoji::text(about.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(SMALL)
                    .text_color(muted),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(SMALL)
                    .text_color(muted)
                    .child(place.clone()),
            )
    })
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use rustbot_core::NodeId;

    use super::{Action, Entry, Goal, Section, find};

    fn entry(section: Section, name: &str, text: &str) -> Entry {
        Entry {
            section,
            name: name.to_owned(),
            text: text.to_owned(),
            place: "/ban".to_owned(),
            ..Action::Run.entry()
        }
    }

    /// A name that starts with the query comes first, then one that has it, then the text
    /// shown on Discord; several words may be in different places.
    #[test]
    fn the_best_answers_come_first() {
        let entries = [
            entry(Section::Nodes, "Reply", "You cannot ban yourself"),
            entry(Section::Nodes, "Unban", ""),
            entry(Section::Nodes, "Ban", ""),
            entry(Section::Nodes, "Wait", ""),
            entry(Section::Graphs, "/ban", ""),
        ];
        let nodes = |query: &str| {
            find(&entries, query)
                .into_iter()
                .find(|(section, _)| *section == Section::Nodes)
                .map_or_else(Vec::new, |(_, found)| found)
        };
        assert_eq!(nodes("BAN "), [2, 1, 0]);
        assert_eq!(nodes("reply ban"), [0]);
        assert_eq!(nodes("nothing"), [0; 0]);
        // Without a query the nodes wait, and the commands are there.
        let all = find(&entries, "");
        assert_eq!(all, [(Section::Graphs, vec![4])]);
    }

    /// A file of the user's code is found by its name, and opens in a tab.
    #[gpui_kit::test]
    fn ctrl_k_opens_a_code_file(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        crate::workspace::new_project(&root).unwrap();
        std::fs::create_dir_all(root.join("src/shop")).unwrap();
        std::fs::write(root.join("src/shop/prices.rs"), "pub fn prices() {}\n").unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root), window, cx));
        // Nothing here may start the real rust-analyzer.
        workspace.update(cx, |workspace, cx| {
            let (state, _) = workspace.open.as_ref().unwrap();
            state.update(cx, |state, _| state.toolchain = None);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press("ctrl-k", cx);
            window.render_frame(cx);
        });
        cx.simulate_input("shop/pri");
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let open: Vec<_> = workspace.read(cx).code.keys().cloned().collect();
            assert_eq!(open, [std::path::PathBuf::from("src/shop/prices.rs")]);
        });
    }

    /// A node's text is searched to a limit, since a project may hold any text.
    #[test]
    fn a_huge_text_is_cut() {
        let mut text = String::new();
        let huge = serde_json::json!(["x".repeat(9000), {"a": "y"}]);
        super::texts(&huge, &mut text);
        assert!(text.len() <= super::TEXT + 1, "{}", text.len());
    }

    /// Ctrl+K, words of a reply and Enter show that reply in its graph; Escape closes the
    /// search and changes nothing.
    #[gpui_kit::test]
    fn ctrl_k_finds_a_node_by_its_text(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        let moderation = &crate::templates::TEMPLATES[1];
        let project = crate::templates::create(&root, moderation).unwrap();
        let (ix, id) = (2, "n4");
        let wanted = &project.graphs[ix].graph.nodes[&NodeId(id.to_owned())];
        assert_eq!(wanted.kind, "core.reply");
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press("ctrl-k", cx);
            window.render_frame(cx);
        });
        let found = cx.read(|cx| {
            let search = workspace.read(cx).search.as_ref().unwrap();
            let goal = Goal::Show(ix, Some(NodeId(id.to_owned())));
            let entry = search.entries.iter().find(|entry| entry.goal == goal);
            entry.unwrap().about.clone()
        });
        assert_ne!(found, "");
        // Escape closes it at once, also with something typed.
        cx.simulate_input("reply");
        cx.update(|window, cx| window.press("escape", cx));
        cx.run_until_parked();
        cx.read(|cx| assert!(workspace.read(cx).search.is_none()));

        let place = format!("/{}", project.graphs[ix].name);
        cx.update(|window, cx| {
            window.press("ctrl-k", cx);
            window.render_frame(cx);
        });
        cx.simulate_input(&place);
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let workspace = workspace.read(cx);
            assert!(workspace.search.is_none());
            let (state, _) = workspace.open.as_ref().unwrap();
            assert_eq!(state.read(cx).open_graph, Some(ix));
        });
    }
}
