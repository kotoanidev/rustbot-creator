//! The project tree in the side bar: the project's commands, events and memory, its own
//! code in `src/` and the code generated from the graphs (D-177).

use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::tree::{TreeEntry, TreeEvent, TreeItem, TreeState, tree};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, PromptLevel, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use rustbot_core::registry::{Category, valid_command_name, valid_memory_name};
use rustbot_core::{GraphKind, MemoryType, NodeId};

use crate::i18n::{t, t_with};
use crate::panels::editor::node_name;
use crate::state::AppState;
use crate::ui::{SMALL, on_row};

pub(crate) struct ProjectTree {
    focus: FocusHandle,
    state: Entity<AppState>,
    tree: Entity<TreeState>,
    /// The item that was open when the tree was last made.
    open: Option<String>,
    /// The name field of a command being added (D-092) or a memory variable being renamed
    /// (D-109).
    adding: Option<(Adding, Entity<InputState>, Subscription)>,
    error: Option<String>,
    /// The folders opened or closed by hand, kept while the tree is made again.
    expanded: BTreeMap<SharedString, bool>,
}

super::dock_panel!(
    ProjectTree,
    "ProjectTree",
    "panel-project",
    // It draws its own header (D-222).
    fn title_bar(&self, _: &gpui_kit::App) -> bool {
        false
    }
);

/// What a name typed in the tree is for.
#[derive(Clone, PartialEq, Eq)]
enum Adding {
    Command,
    /// A new name for the memory variable called so now.
    Rename(String),
    /// A new file of the user's code (D-177).
    File,
}

/// The tree's folders of the user's code and of the generated code (D-177). A file's id is
/// `file:<path in the project>`.
const CODE: &str = "code";
const GENERATED: &str = "generated";
const FILE: &str = "file:";

/// The bot's settings: token, test server, license, hosting and GitHub (D-217).
const BOT: &str = "bot";

/// The tree's folder of memory variables (D-109). A variable's id is `memory:<index>`, and
/// a node using it is `use:<index>:<graph>:<node>`.
const MEMORY: &str = "memory";

impl ProjectTree {
    pub(crate) fn new(state: Entity<AppState>, cx: &mut Context<'_, Self>) -> Self {
        let initial = items(state.read(cx), &BTreeMap::new());
        let tree = cx.new(|cx| TreeState::new(cx).items(initial));
        let open = selected(state.read(cx));
        tree.update(cx, |tree, cx| select(tree, open.as_deref(), cx));
        cx.subscribe(&tree, |this, _, event: &TreeEvent, _| {
            let (id, open) = match event {
                TreeEvent::Expanded(id) => (id, true),
                TreeEvent::Collapsed(id) => (id, false),
            };
            this.expanded.insert(id.clone(), open);
        })
        .detach();
        cx.observe(&state, |this, state, cx| {
            let items = items(state.read(cx), &this.expanded);
            let open = selected(state.read(cx));
            // The row the arrow keys went to stays, until something else opens.
            let moved = (open == this.open)
                .then(|| this.tree.read(cx).selected_item())
                .flatten()
                .map(|item| item.id.to_string());
            this.tree.update(cx, |tree, cx| {
                tree.set_items(items, cx);
                select(tree, moved.or_else(|| open.clone()).as_deref(), cx);
            });
            this.open = open;
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            state,
            tree,
            open,
            adding: None,
            error: None,
            expanded: BTreeMap::new(),
        }
    }

    /// Shows the name field for a new command or a memory variable's new name.
    fn start_adding(&mut self, what: Adding, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (placeholder, name) = match &what {
            Adding::Command => (t("new-command-placeholder"), String::new()),
            Adding::File => (t("new-file-placeholder"), String::new()),
            Adding::Rename(old) => (t("new-memory-placeholder"), old.clone()),
        };
        let kind = what.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(name)
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let changes = cx.subscribe_in(
            &input,
            window,
            move |this, input, event, _, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let name = input.read(cx).value().trim().to_owned();
                    match &kind {
                        Adding::Command => this.add_command(&name, cx),
                        Adding::Rename(old) => this.rename_memory(old, &name, cx),
                        Adding::File => this.add_file(&name, cx),
                    }
                }
                // Leaving an empty field gives up.
                InputEvent::Blur if input.read(cx).value().trim().is_empty() => {
                    this.adding = None;
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        self.adding = Some((what, input, changes));
        self.error = None;
        cx.notify();
    }

    /// Escape in the name field gives up.
    fn cancel_adding(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.adding = None;
        self.error = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn add_command(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        let state = self.state.read(cx);
        self.error = if !valid_command_name(name) {
            Some(t("new-command-invalid"))
        } else if state.free_name(GraphKind::Command, name) != name {
            Some(t("new-command-taken"))
        } else {
            self.state
                .update(cx, |state, cx| {
                    state.add_graph(GraphKind::Command, name, "core.slash_command", cx)
                })
                .err()
                .map(|e| e.to_string())
        };
        if self.error.is_none() {
            self.adding = None;
        }
        cx.notify();
    }
}

impl ProjectTree {
    /// Makes `src/<name>` and opens it (D-177).
    fn add_file(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        self.error = if crate::code::valid_file_name(name) {
            let root = self.state.read(cx).project.root.clone();
            match crate::code::create_file(&root, name) {
                Ok(path) => {
                    self.state.update(cx, |_, cx| {
                        cx.emit(crate::state::OpenCode { path, line: None });
                        cx.notify();
                    });
                    None
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    Some(t("new-file-taken"))
                }
                Err(e) => Some(t_with("new-file-failed", &[("error", &e.to_string())])),
            }
        } else {
            Some(t("new-file-invalid"))
        };
        if self.error.is_none() {
            self.adding = None;
        }
        cx.notify();
    }

    /// Renames the memory variable `old`, unless it was deleted while its name was typed.
    fn rename_memory(&mut self, old: &str, name: &str, cx: &mut Context<'_, Self>) {
        let memory = &self.state.read(cx).project.manifest.memory;
        let found = memory.iter().position(|var| var.name == old);
        let taken = memory.iter().any(|var| var.name == name);
        self.error = match found.filter(|_| old != name) {
            None => None,
            Some(_) if !valid_memory_name(name) => Some(t("new-memory-invalid")),
            Some(_) if taken => Some(t("new-memory-taken")),
            Some(ix) => {
                self.state
                    .update(cx, |state, cx| state.rename_memory(ix, name, cx));
                None
            }
        };
        if self.error.is_none() {
            self.adding = None;
        }
        cx.notify();
    }
}

/// Adds a graph for the event `trigger`, named after it (D-092).
fn add_event(state: &Entity<AppState>, trigger: &str, cx: &mut App) {
    state.update(cx, |state, cx| {
        let name = state.free_name(GraphKind::Event, trigger.trim_start_matches("core."));
        if let Err(e) = state.add_graph(GraphKind::Event, &name, trigger, cx) {
            state.log_error(e.to_string());
        }
    });
}

/// Asks before deleting `name`, which cannot be undone (D-092): a graph, whose file goes,
/// or a memory variable (`detail` says which), then runs `delete`.
fn confirm_delete(
    state: &Entity<AppState>,
    name: &str,
    detail: &str,
    delete: impl FnOnce(&mut AppState, &mut Context<'_, AppState>) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (yes, cancel) = (t("delete"), t("cancel"));
    let answer = window.prompt(
        PromptLevel::Warning,
        &t_with("delete-graph-title", &[("name", name)]),
        Some(&t(detail)),
        &[yes.as_str(), cancel.as_str()],
        cx,
    );
    let state = state.clone();
    window
        .spawn(cx, async move |cx| {
            if answer.await == Ok(0) {
                let _ = cx.update(|_, cx| state.update(cx, delete));
            }
        })
        .detach();
}

/// A folder per graph kind, where a graph's id is its index in `project.graphs`, the
/// memory variables with the nodes that use them (D-109), the user's code in `src/`, and
/// the code the graphs generate now (D-177). A folder opened or closed by hand stays so;
/// a variable's uses and the generated code start closed (C-060).
fn items(state: &AppState, expanded: &BTreeMap<SharedString, bool>) -> Vec<TreeItem> {
    let open = |id: &str, default: bool| expanded.get(id).copied().unwrap_or(default);
    let project = &state.project;
    let mut items = vec![TreeItem::new(BOT, t("tree-bot"))];
    items.extend(graph_items(state, &open));
    let file = |path: &std::path::Path| {
        let label = crate::code::file_label(path);
        TreeItem::new(format!("{FILE}{}", path.display()), label)
    };
    let own = crate::code::files(project);
    items.push(
        TreeItem::new(CODE, t("tree-code"))
            .expanded(open(CODE, true))
            .children(own.iter().map(|(_, path)| file(path))),
    );
    let generated: Vec<std::path::PathBuf> = state
        .generated()
        .map_or_else(Vec::new, |output| output.files.keys().cloned().collect());
    items.push(
        TreeItem::new(GENERATED, t("tree-generated"))
            .expanded(open(GENERATED, false))
            .children(
                generated
                    .iter()
                    .filter(|path| path.starts_with("generated/src"))
                    .map(|path| {
                        let mut item = file(path);
                        item.label = path.strip_prefix("generated/src").map_or_else(
                            |_| item.label.clone(),
                            |p| p.display().to_string().replace('\\', "/").into(),
                        );
                        item
                    }),
            ),
    );
    items
}

/// The graphs' folders and the memory variables.
fn graph_items(state: &AppState, open: &dyn Fn(&str, bool) -> bool) -> Vec<TreeItem> {
    let project = &state.project;
    let mut items: Vec<TreeItem> = [
        (GraphKind::Command, "tree-commands"),
        (GraphKind::Event, "tree-events"),
    ]
    .into_iter()
    .map(|(kind, label)| {
        let graphs = project.graphs.iter().enumerate();
        TreeItem::new(kind.dir(), t(label))
            .expanded(open(kind.dir(), true))
            .children(
                graphs
                    .filter(|(_, file)| file.kind == kind)
                    .map(|(ix, file)| {
                        TreeItem::new(ix.to_string(), crate::panels::editor::graph_label(file))
                    }),
            )
    })
    .collect();
    let memory = project.manifest.memory.iter().enumerate().map(|(ix, var)| {
        let uses = crate::state::memory_uses(project, &state.registry, &var.name);
        let uses = uses.into_iter().map(|(graph, node)| {
            let file = &project.graphs[graph];
            let place = crate::panels::editor::graph_label(file);
            let label = format!("{place} › {}", node_name(&file.graph.nodes[&node].kind));
            TreeItem::new(format!("use:{ix}:{graph}:{}", node.0), label)
        });
        let id = format!("{MEMORY}:{ix}");
        TreeItem::new(id.clone(), var.name.clone())
            .expanded(open(&id, false))
            .children(uses)
    });
    items.push(
        TreeItem::new(MEMORY, t("tree-memory"))
            .expanded(open(MEMORY, true))
            .children(memory),
    );
    items
}

/// The tree id to highlight: "Bot" while it is selected, else the open graph, whose id
/// is its index (D-215, D-217).
fn selected(state: &AppState) -> Option<String> {
    if state.bot_selected {
        Some(BOT.to_owned())
    } else {
        state.open_graph.map(|ix| ix.to_string())
    }
}

/// Highlights the item `id`.
fn select(tree: &mut TreeState, id: Option<&str>, cx: &mut Context<'_, TreeState>) {
    let index = (0..)
        .map_while(|ix| tree.entry(ix).map(|entry| (ix, entry.item().id.clone())))
        .find(|(_, item)| id == Some(item.as_ref()))
        .map(|(ix, _)| ix);
    tree.set_selected_index(index, cx);
}

/// The index of the memory variable a tree id names.
fn memory_ix(id: &str) -> Option<usize> {
    id.strip_prefix(MEMORY)?.strip_prefix(':')?.parse().ok()
}

/// The graph and node a memory variable's use names.
fn memory_use(id: &str) -> Option<(usize, NodeId)> {
    let mut parts = id.strip_prefix("use:")?.splitn(3, ':').skip(1);
    let graph = parts.next()?.parse().ok()?;
    Some((graph, NodeId(parts.next()?.to_owned())))
}

/// The events "+" by Events offers, by name (D-092).
fn event_menu(state: &Entity<AppState>, mut menu: PopupMenu, cx: &App) -> PopupMenu {
    let mut events: Vec<(String, String)> = state
        .read(cx)
        .registry
        .iter()
        .filter(|t| t.category == Category::Trigger && t.id != "core.slash_command")
        .map(|t| (node_name(&t.id), t.id.clone()))
        .collect();
    events.sort();
    for (name, id) in events {
        let state = state.clone();
        menu = menu
            .item(PopupMenuItem::new(name).on_click(move |_, _, cx| add_event(&state, &id, cx)));
    }
    menu
}

/// The right-click menu of a graph, "Delete" after asking, or of a memory variable,
/// "Rename" and "Delete" (D-109).
fn item_menu(
    state: &Entity<AppState>,
    this: &WeakEntity<ProjectTree>,
    item: &TreeItem,
    menu: PopupMenu,
) -> PopupMenu {
    let (state, name) = (state.clone(), item.label.to_string());
    if let Ok(graph) = item.id.parse::<usize>() {
        return menu.item(
            PopupMenuItem::new(t("delete")).on_click(move |_, window, cx| {
                let delete = move |state: &mut AppState, cx: &mut Context<'_, AppState>| {
                    state.delete_graph(graph, cx);
                };
                confirm_delete(&state, &name, "delete-graph-detail", delete, window, cx);
            }),
        );
    }
    let Some(var) = memory_ix(&item.id) else {
        return menu;
    };
    let (this, old) = (this.clone(), name.clone());
    menu.item(
        PopupMenuItem::new(t("rename")).on_click(move |_, window, cx| {
            let old = Adding::Rename(old.clone());
            let _ = this.update(cx, |this, cx| this.start_adding(old, window, cx));
        }),
    )
    .item(
        PopupMenuItem::new(t("delete")).on_click(move |_, window, cx| {
            let delete = move |state: &mut AppState, cx: &mut Context<'_, AppState>| {
                state.delete_memory(var, cx);
            };
            confirm_delete(&state, &name, "delete-memory-detail", delete, window, cx);
        }),
    )
}

/// The icon of a section of the tree (D-222).
fn section_icon(id: &str) -> Option<IconName> {
    Some(match id {
        BOT => IconName::Bot,
        MEMORY => IconName::Database,
        CODE => IconName::FileCode,
        GENERATED => IconName::Lock,
        _ if id == GraphKind::Command.dir() => IconName::SquareSlash,
        _ if id == GraphKind::Event.dir() => IconName::Zap,
        _ => return None,
    })
}

/// What a row shows at its end: how many a section holds, a variable's type, or that the
/// bot has no token yet (D-222).
fn meta(id: &str, state: &AppState, cx: &App) -> Option<AnyElement> {
    let theme = cx.theme();
    let text = |text: String| {
        div()
            .flex_shrink_0()
            .text_size(SMALL)
            .text_color(theme.muted_foreground)
            .child(text)
            .into_any_element()
    };
    let project = &state.project;
    let graphs = |kind: GraphKind| {
        project
            .graphs
            .iter()
            .filter(|file| file.kind == kind)
            .count()
    };
    match id {
        BOT => (state.token_saved == Some(false)).then(|| {
            let tip = t("bot-token-missing");
            div()
                .id("bot-no-token")
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(Icon::new(IconName::TriangleAlert).text_color(theme.warning))
                .into_any_element()
        }),
        MEMORY => Some(text(project.manifest.memory.len().to_string())),
        _ if id == GraphKind::Command.dir() => Some(text(graphs(GraphKind::Command).to_string())),
        _ if id == GraphKind::Event.dir() => Some(text(graphs(GraphKind::Event).to_string())),
        _ => {
            let var = project.manifest.memory.get(memory_ix(id)?)?;
            Some(text(t(match var.ty {
                MemoryType::Number => "type-number",
                MemoryType::Text => "type-text",
            })))
        }
    }
}

/// The "+" at the end of a section's row, quieter than the names.
fn add_button(id: &'static str, tip: &str, cx: &App) -> Button {
    let muted = cx.theme().muted_foreground;
    Button::new(id)
        .ghost()
        .with_size(px(20.))
        .icon(Icon::new(IconName::Plus).text_color(muted))
        .tooltip(t(tip))
}

/// Whether a click on the item `id`, or Enter on it, opens something.
fn opens(id: &str) -> bool {
    id == BOT || id.parse::<usize>().is_ok() || id.starts_with(FILE) || memory_use(id).is_some()
}

/// Opens what the item `id` stands for: a graph, the bot's settings, a file, or a node
/// that uses a memory variable.
fn open(state: &Entity<AppState>, id: &str, cx: &mut App) {
    state.update(cx, |state, cx| {
        if let Ok(graph) = id.parse::<usize>() {
            state.open_graph = Some(graph);
            state.selected_node = None;
            state.bot_selected = false;
        } else if id == BOT {
            state.selected_node = None;
            state.bot_selected = true;
        } else if let Some(path) = id.strip_prefix(FILE) {
            let path = std::path::PathBuf::from(path);
            cx.emit(crate::state::OpenCode { path, line: None });
        } else if let Some((graph, node)) = memory_use(id) {
            state.show_node(graph, Some(node), cx);
        }
        cx.notify();
    });
}

/// A row of the tree, 26 px high (D-222): a section with its fold arrow, icon and count,
/// or an item under it. A long name ends in "…". With what clicking it does and its "+".
fn tree_row(
    ix: usize,
    entry: &TreeEntry,
    selected: bool,
    state: &Entity<AppState>,
    this: &WeakEntity<ProjectTree>,
    cx: &App,
) -> ListItem {
    let item = entry.item();
    let muted = cx.theme().muted_foreground;
    let mut content = h_flex().gap(px(6.)).min_w_0();
    if entry.depth() == 0 {
        let arrow = entry.is_folder().then(|| {
            let icon = if entry.is_expanded() {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            Icon::new(icon).with_size(px(14.)).text_color(muted)
        });
        content = content
            .child(div().w(px(14.)).flex_shrink_0().children(arrow))
            .children(section_icon(&item.id).map(|icon| Icon::new(icon).text_color(muted)));
    }
    let content = content
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(item.label.clone()),
        )
        .children(meta(&item.id, state.read(cx), cx));
    // Items sit under their section's name, past the arrow and the icon.
    let indent = match entry.depth() {
        0 => 8.,
        1 => 42.,
        _ => 56.,
    };
    let mut row = ListItem::new(ix)
        .selected(selected)
        .h(px(26.))
        .py_0()
        .pl(px(indent))
        .pr(px(6.))
        .child(content);
    if opens(&item.id) {
        let (state, id) = (state.clone(), item.id.clone());
        row = row.on_click(move |_, _, cx| open(&state, &id, cx));
    } else if item.id.as_ref() == CODE {
        let this = this.clone();
        row = row.suffix(move |_, cx| {
            let this = this.clone();
            on_row(
                add_button("add-file", "tree-add-file", cx).on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.start_adding(Adding::File, window, cx);
                    });
                }),
            )
        });
    } else if item.id.as_ref() == GraphKind::Command.dir() {
        let this = this.clone();
        row = row.suffix(move |_, cx| {
            let this = this.clone();
            on_row(add_button("add-command", "tree-add-command", cx).on_click(
                move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.start_adding(Adding::Command, window, cx);
                    });
                },
            ))
        });
    } else if item.id.as_ref() == GraphKind::Event.dir() {
        let state = state.clone();
        row = row.suffix(move |_, cx| {
            let state = state.clone();
            on_row(
                add_button("add-event", "tree-add-event", cx)
                    .dropdown_menu(move |menu, _, cx| event_menu(&state, menu, cx)),
            )
        });
    }
    row
}

impl Render for ProjectTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = self.state.clone();
        let this = cx.entity().downgrade();
        let tree = tree(&self.tree, move |ix, entry, selected, _, cx| {
            tree_row(ix, entry, selected, &state, &this, cx)
        })
        .context_menu({
            let (state, this) = (self.state.clone(), cx.entity().downgrade());
            move |_, entry, menu, _, _| item_menu(&state, &this, entry.item(), menu)
        })
        .size_full();
        let adding = self.adding.as_ref().map(|(_, input, _)| {
            v_flex()
                .p(px(6.))
                .gap(px(4.))
                .on_action(cx.listener(Self::cancel_adding))
                .child(Input::new(input).small())
                .children(self.error.clone().map(|error| {
                    div()
                        .text_size(SMALL)
                        .text_color(cx.theme().danger)
                        .child(error)
                }))
        });
        v_flex()
            .size_full()
            .child(crate::ui::panel_header(&t("panel-project"), cx))
            .children(adding)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    // The tree itself takes only the arrow keys.
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        let key = &event.keystroke;
                        if key.key != "enter" || key.modifiers.modified() {
                            return;
                        }
                        let item = this.tree.read(cx).selected_item();
                        if let Some(id) = item.map(|item| item.id.clone()).filter(|id| opens(id)) {
                            open(&this.state, &id, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(tree),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    use rustbot_core::{GraphKind, NodeId};

    use super::{Adding, ProjectTree};
    use crate::state::AppState;

    /// "+" by Commands asks for a name, refuses a bad or taken one, and adds and opens the
    /// command (D-092).
    #[gpui_kit::test]
    fn plus_adds_a_named_command(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let root = project.root.clone();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (tree, cx) = cx.add_window_view(|_, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            state = Some(app.clone());
            ProjectTree::new(app, cx)
        });
        let state = state.unwrap();
        for (name, error) in [("Ban", true), ("ping", true), ("ban", false)] {
            cx.update(|window, cx| window.click("add-command", cx));
            cx.update(|window, cx| {
                window.input(name, cx);
                window.press("enter", cx);
            });
            let shown = cx.read(|cx| tree.read(cx).error.is_some());
            assert_eq!(shown, error, "{name}");
            if error {
                cx.update(|_, cx| tree.update(cx, |tree, _| tree.adding = None));
            }
        }
        cx.read(|cx| {
            let state = state.read(cx);
            let file = state.open_file().unwrap();
            assert_eq!((file.kind, file.name.as_str()), (GraphKind::Command, "ban"));
            let trigger = &file.graph.nodes[&NodeId("n1".to_owned())];
            assert_eq!(
                (trigger.kind.as_str(), &trigger.props["name"]),
                ("core.slash_command", &"ban".into())
            );
        });
        assert!(root.join("graphs/commands/ban.json").exists());
        // "+" is not a click on its row, which would fold it.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("add-event", cx);
        });
        cx.run_until_parked();
        cx.read(|cx| assert!(tree.read(cx).expanded.is_empty()));
    }

    /// Events are named after themselves; deleting a graph keeps the others' undo (D-092).
    #[gpui_kit::test]
    fn events_get_free_names_and_deleting_keeps_undo(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let root = project.root.clone();
        let state = cx.new(|cx| AppState::new(project, cx));
        cx.update(|cx| {
            super::add_event(&state, "core.member_join", cx);
            super::add_event(&state, "core.member_join", cx);
            state.update(cx, |state, cx| {
                let names: Vec<_> = state
                    .project
                    .graphs
                    .iter()
                    .map(|f| f.name.clone())
                    .collect();
                assert_eq!(names, ["ping", "member_join", "member_join_2"]);
                // An undoable change to member_join_2, then ping goes.
                state.edit(true, cx, |file, registry| {
                    crate::canvas::add_node(file, registry, "core.delete_message", [0., 0.]);
                });
                state.delete_graph(0, cx);
                assert_eq!(state.project.graphs.len(), 2);
                assert_eq!(state.project.graphs[1].graph.nodes.len(), 2);
                state.undo(false, cx);
                assert_eq!(state.project.graphs[1].graph.nodes.len(), 1);
                assert_eq!(state.open_graph, Some(1));
            });
        });
        assert!(!root.join("graphs/commands/ping.json").exists());
        assert!(root.join("graphs/events/member_join_2.json").exists());
    }

    /// The tree lists each memory variable with the nodes that use it, and renaming it
    /// fixes them, saved (D-109).
    #[gpui_kit::test]
    fn memory_lists_its_uses_and_renames_them(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let root = project.root.clone();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (tree, cx) = cx.add_window_view(|_, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, cx| {
                app.add_memory("warnings", rustbot_core::MemoryType::Number, cx);
                app.add_memory("other", rustbot_core::MemoryType::Number, cx);
                app.edit(false, cx, |file, registry| {
                    let id =
                        crate::canvas::add_node(file, registry, "core.memory_change", [0., 0.]);
                    let change = file.graph.nodes.get_mut(&id).unwrap();
                    change
                        .props
                        .insert("variable".to_owned(), "warnings".into());
                    let reply = file.graph.nodes.get_mut(&NodeId("n2".to_owned())).unwrap();
                    reply.props.insert(
                        "content".to_owned(),
                        "{{memory.warnings}} {memory.warnings.option.x} {memory.other}".into(),
                    );
                });
                app.save_now();
            });
            state = Some(app.clone());
            ProjectTree::new(app, cx)
        });
        let state = state.unwrap();
        let ids = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                super::items(state.read(cx), &std::collections::BTreeMap::new())[3]
                    .children
                    .iter()
                    .map(|var| (var.id.to_string(), var.children.len()))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            ids(cx),
            [("memory:0".to_owned(), 2), ("memory:1".to_owned(), 1)]
        );
        assert_eq!(
            super::memory_use("use:0:0:n3"),
            Some((0, NodeId("n3".to_owned())))
        );

        // Escape gives up a new name.
        let warnings = || Adding::Rename("warnings".to_owned());
        cx.update(|window, cx| {
            tree.update(cx, |tree, cx| {
                tree.start_adding(warnings(), window, cx);
            });
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.press("escape", cx));
        assert!(cx.read(|cx| tree.read(cx).adding.is_none()));

        for (name, error) in [("other", true), ("Strikes", true), ("strikes", false)] {
            cx.update(|window, cx| {
                tree.update(cx, |tree, cx| {
                    tree.start_adding(warnings(), window, cx);
                });
                let input = tree.read(cx).adding.as_ref().unwrap().1.clone();
                input.update(cx, |input, cx| input.set_value(name, window, cx));
                window.press("enter", cx);
            });
            assert_eq!(cx.read(|cx| tree.read(cx).error.is_some()), error, "{name}");
        }
        cx.read(|cx| {
            let file = &state.read(cx).project.graphs[0];
            let node = |id: &str| &file.graph.nodes[&NodeId(id.to_owned())].props;
            assert_eq!(node("n3")["variable"], "strikes");
            assert_eq!(
                node("n2")["content"],
                "{{memory.warnings}} {memory.strikes.option.x} {memory.other}"
            );
        });
        let saved = std::fs::read_to_string(root.join("graphs/commands/ping.json")).unwrap();
        assert!(saved.contains("memory.strikes"), "{saved}");
        let toml = std::fs::read_to_string(root.join("project.toml")).unwrap();
        assert!(toml.contains("name = \"strikes\""), "{toml}");

        // A variable deleted while its new name is typed gives it to no other.
        cx.update(|window, cx| {
            tree.update(cx, |tree, cx| {
                tree.start_adding(Adding::Rename("strikes".to_owned()), window, cx);
            });
            state.update(cx, |state, cx| state.delete_memory(0, cx));
            let input = tree.read(cx).adding.as_ref().unwrap().1.clone();
            input.update(cx, |input, cx| input.set_value("points", window, cx));
            window.press("enter", cx);
        });
        assert_eq!(ids(cx), [("memory:0".to_owned(), 1)]);
        cx.read(|cx| {
            assert_eq!(state.read(cx).project.manifest.memory[0].name, "other");
            assert!(tree.read(cx).adding.is_none());
        });
    }

    /// Windows has no file `aux.json`, so the graph of `/aux` is in another.
    #[gpui_kit::test]
    fn a_command_named_as_a_device_has_a_file(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let state = cx.new(|cx| AppState::new(project, cx));
        state.update(cx, |app, cx| {
            let command = GraphKind::Command;
            app.add_graph(command, "aux", "core.slash_command", cx)
                .unwrap();
            let file = app.project.graphs.last().unwrap();
            assert_eq!(file.name, "aux_command");
            let mut nodes = file.graph.nodes.values();
            assert!(nodes.any(|node| node.props.get("name") == Some(&"aux".into())));
        });
    }

    /// The arrow keys go from row to row, also while the bot's output comes, and Enter
    /// opens the one they are at.
    #[gpui_kit::test]
    fn enter_opens_a_row(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (tree, cx) = cx.add_window_view(|_, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, cx| {
                let command = GraphKind::Command;
                app.add_graph(command, "ban", "core.slash_command", cx)
                    .unwrap();
                app.show_node(0, None, cx);
            });
            state = Some(app.clone());
            ProjectTree::new(app, cx)
        });
        let state = state.unwrap();
        cx.update(|window, cx| {
            let focus = gpui_kit::Focusable::focus_handle(tree.read(cx).tree.read(cx), cx);
            focus.focus(window, cx);
            window.render_frame(cx);
        });
        cx.simulate_keystrokes("down");
        state.update(cx, |state, cx| {
            state.log("the bot said something".to_owned());
            cx.notify();
        });
        cx.read(|cx| assert_eq!(state.read(cx).open_graph, Some(0)));
        cx.simulate_keystrokes("enter");
        cx.read(|cx| assert_eq!(state.read(cx).open_graph, Some(1)));
    }
}
