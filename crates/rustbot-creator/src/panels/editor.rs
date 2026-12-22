//! The centre: the open graph on a canvas (D-042). Nodes are dragged, wired by dragging
//! from a pin to a node (`editor/wire.rs`), and added from a searchable list (D-067,
//! `editor/picker.rs`); Delete removes what is selected, Ctrl+Z and Ctrl+Shift+Z undo and
//! redo, and every change is autosaved (D-068).

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Bounds, Context, CursorStyle, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ModifiersChangedEvent, MouseButton, ParentElement as _, PinchEvent, Pixels, Point, Render,
    StatefulInteractiveElement as _, Styled, Window, div, point,
};
use rustbot_core::NodeId;
use rustbot_core::registry::{Category, NodeType};

use crate::canvas::{self};
use crate::i18n::{t, t_or};
use crate::state::AppState;

mod draw;
mod input;
mod menu;
mod picker;
mod view;
mod wire;

use draw::Marked;
use input::Drag;
use menu::NodeMenu;
use picker::Picker;
use view::Glide;
use wire::Spot;

pub(crate) struct Editor {
    focus: FocusHandle,
    state: Entity<AppState>,
    /// How far the view is scrolled: graph `[0, 0]` is drawn at the canvas origin + `pan`.
    pan: Point<Pixels>,
    /// How large the graph is drawn: a graph point `p` is at origin + `pan` + `p * zoom`.
    zoom: f32,
    /// The graph the view was last set up for, so a newly opened one is fitted (D-215).
    fitted: Opened,
    /// The last of `AppState::reveal` handled.
    revealed: u64,
    /// Where the canvas is in the window, from the last frame.
    view: Rc<Cell<Bounds<Pixels>>>,
    drag: Drag,
    /// The button that holds the drag: the left, or the middle for panning (D-219).
    button: MouseButton,
    /// Space is held, so a left drag pans (D-219).
    space: bool,
    /// The selected nodes (D-220). `AppState::selected_node` is the one Properties shows.
    selection: BTreeSet<NodeId>,
    /// The selected wire, when no node is (C-083).
    wire: Option<rustbot_core::Edge>,
    /// The pin or the wire under the pointer (C-083).
    hover: Option<Spot>,
    /// The open graph and selected node last seen in the state, to follow changes made
    /// elsewhere.
    seen: (Opened, Option<NodeId>),
    /// Where the pointer last was in the window, for pasting there.
    pointer: Option<Point<Pixels>>,
    /// Alt was held at the last pointer move, so dragged nodes do not snap (D-220).
    alt: bool,
    /// Shift is held, so a wire being pulled leaves the old one too (C-083).
    shift: bool,
    /// A zoom or fit in progress (D-220).
    glide: Option<Glide>,
    /// The canvas scrolls by itself while a drag holds near its edge (D-220).
    edge_scroll: Option<gpui_kit::Task<()>>,
    picker: Option<Picker>,
    /// The menu of the selected nodes or wire, after a right click on one (C-082).
    menu: Option<NodeMenu>,
    /// The open graph's problem marks, made again only when they can change.
    marked: std::cell::RefCell<Option<Marked>>,
}

/// The open graph by its kind and file name: its index goes to another graph when one is
/// deleted.
type Opened = Option<(rustbot_core::GraphKind, String)>;

fn opened(state: &AppState) -> Opened {
    state.open_file().map(|file| (file.kind, file.name.clone()))
}

/// The nodes Ctrl+C copied, for Ctrl+V in any graph (D-220).
struct Copied(canvas::Fragment);

impl gpui_kit::Global for Copied {}

super::dock_panel!(Editor, "Editor", fn tab_text);

impl Editor {
    /// The open graph, as the tree names it: `/ban`, or an event's name (D-215).
    fn tab_text(&self, cx: &gpui_kit::App) -> String {
        self.state
            .read(cx)
            .open_file()
            .map_or_else(|| crate::i18n::t("panel-editor"), graph_label)
    }
}

/// A graph's name as the tree and the editor's tab show it: `/ban`, or an event's name. A
/// command goes by the name in its node, as in Discord, which may differ from its file's.
pub(crate) fn graph_label(file: &rustbot_core::GraphFile) -> String {
    match file.kind {
        rustbot_core::GraphKind::Command => {
            let name = file
                .graph
                .nodes
                .values()
                .find(|node| node.kind == "core.slash_command")
                .and_then(|node| node.props.get("name")?.as_str())
                .filter(|name| !name.trim().is_empty());
            format!("/{}", name.unwrap_or(&file.name))
        }
        rustbot_core::GraphKind::Event => file.name.clone(),
    }
}

impl Editor {
    pub(crate) fn new(state: Entity<AppState>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&state, |this: &mut Self, state, cx| {
            this.follow(state.read(cx));
            cx.notify();
        })
        .detach();
        let seen = (opened(state.read(cx)), state.read(cx).selected_node.clone());
        Self {
            focus: cx.focus_handle(),
            selection: seen.1.iter().cloned().collect(),
            wire: None,
            hover: None,
            seen,
            state,
            pan: Point::default(),
            zoom: 1.,
            fitted: None,
            marked: std::cell::RefCell::default(),
            revealed: 0,
            view: Rc::default(),
            drag: Drag::None,
            button: MouseButton::Left,
            space: false,
            pointer: None,
            alt: false,
            shift: false,
            glide: None,
            edge_scroll: None,
            picker: None,
            menu: None,
        }
    }

    /// Follows a node selected elsewhere, e.g. from Problems or the tree, and drops nodes
    /// that are gone, e.g. after an undo (D-220). What was started in another graph, a
    /// drag or the node list, ends.
    fn follow(&mut self, state: &AppState) {
        let now = (opened(state), state.selected_node.clone());
        if now.0 != self.seen.0 {
            self.picker = None;
            self.menu = None;
            self.drag = Drag::None;
        }
        if now != self.seen {
            self.selection = now.1.iter().cloned().collect();
            self.wire = None;
            self.hover = None;
            self.seen = now;
        }
        if let Some(file) = state.open_file() {
            self.selection
                .retain(|id| file.graph.nodes.contains_key(id));
            self.wire.take_if(|wire| !file.graph.edges.contains(wire));
        }
    }
}

/// A node type's name in the app's language; a plugin's node without one shows its id.
pub(crate) fn node_name(id: &str) -> String {
    t_or(&format!("node-{}", id.replace('.', "-")), id)
}

/// A node's title: a command by its name, as in Discord, else its type's name.
pub(crate) fn node_title(node: &rustbot_core::Node, kind: Option<&NodeType>) -> String {
    match node.props.get("name").and_then(serde_json::Value::as_str) {
        Some(name) if node.kind == "core.slash_command" => format!("/{name}"),
        _ => kind.map_or_else(|| node.kind.clone(), |kind| node_name(&kind.id)),
    }
}

/// A category's colour (D-222). Blue is the accent, so it marks no category.
pub(crate) fn category_color(category: Option<Category>, cx: &gpui_kit::App) -> Hsla {
    let theme = cx.theme();
    match category {
        Some(Category::Trigger) => theme.yellow,
        Some(Category::Action) => theme.green,
        Some(Category::Logic) => theme.cyan,
        Some(Category::Data) => theme.magenta,
        None => theme.danger,
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        crate::measure::keep_drawing(window);
        self.step_glide(window);
        if self.visible().is_some() {
            self.fit_new_graph(cx);
        }
        let state = self.state.read(cx);
        let Some(file) = state.open_file() else {
            return super::placeholder(t("editor-empty"), cx).into_any_element();
        };
        let wire_layer = self.render_wires(file, &state.registry, cx);

        // A problem clicked in Problems: centre its node (D-090). It waits for the canvas's
        // size.
        if state.reveal != self.revealed && self.visible().is_some() {
            self.revealed = state.reveal;
            if let Some(id) = state.selected_node.as_ref()
                && let Some(node) = file.graph.nodes.get(id)
            {
                let [x, y] = canvas::position(file, id);
                let (pins, lines) = canvas::shape(node, &state.registry);
                let [w, h] = canvas::size(&pins, lines);
                let size = self.view.get().size;
                self.pan = point(
                    size.width / 2. - self.scaled(x + w / 2.),
                    size.height / 2. - self.scaled(y + h / 2.),
                );
            }
        }
        if self.visible().is_none() {
            // The first frame only learns the canvas's size; the next one draws.
            window.request_animation_frame();
        }
        let nodes = self.render_nodes(cx);
        let picker = self
            .picker
            .as_ref()
            .map(|picker| self.render_picker(picker, cx).into_any_element());
        let add = Self::render_corner(cx);
        let zoom = self.render_zoom(cx);
        let selecting = match &self.drag {
            Drag::Box { start, end, .. } => Some(self.render_box(*start, *end, cx)),
            _ => None,
        };

        // Space held offers a hand, and panning holds it (D-219).
        if !self.focus.is_focused(window) {
            self.space = false;
        }
        let cursor = match self.drag {
            Drag::Pan { .. } => Some(CursorStyle::ClosedHand),
            _ if self.space => Some(CursorStyle::OpenHand),
            Drag::Wire { .. } => Some(CursorStyle::PointingHand),
            Drag::None if self.hover.is_some() => Some(CursorStyle::PointingHand),
            _ => None,
        };
        let theme = cx.theme();
        div()
            .id("graph-canvas")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(canvas_color(theme))
            .when_some(cursor, Styled::cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            // On release: a press moves the focus to the canvas, away from the list's search.
            .on_mouse_up(MouseButton::Right, cx.listener(Self::right_click))
            .on_action(cx.listener(|this, _: &ShowContextMenu, window, cx| {
                this.open_menu_by_key(window, cx);
            }))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.hover(None, cx);
                }
            }))
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                this.shift = event.modifiers.shift;
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom_at(1. + event.delta, event.position);
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .child(wire_layer)
            .children(nodes)
            .children(selecting)
            .child(add)
            .child(zoom)
            .children(self.render_wire_hint(cx))
            .children(picker)
            .children(self.menu.as_ref().map(NodeMenu::render))
            .into_any_element()
    }
}

/// The canvas: darker than the panels around it, so nodes stand above it (D-222). The
/// app's themes give the active tab the same colour (`themes/rustbot.json`).
pub(crate) fn canvas_color(theme: &gpui_kit::component::Theme) -> Hsla {
    let mut color = theme.background;
    color.l *= if theme.mode.is_dark() { 0.78 } else { 0.96 };
    color
}

#[cfg(test)]
mod tests;
