//! The centre: the open graph on a canvas (D-042). Nodes are dragged, wired pin to pin,
//! and added from a searchable list (D-067); Delete removes the selected node, Ctrl+Z and
//! Ctrl+Shift+Z undo and redo, and every change is autosaved (D-068).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::v_flex;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Bounds, Context, CursorStyle, Entity, FocusHandle, FontWeight,
    Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder, PinchEvent,
    Pixels, Point, Render, ScrollDelta, ScrollEvent, ScrollSource, StatefulInteractiveElement as _,
    Styled, Subscription, Window, canvas, div, point, px,
};
use rustbot_core::registry::{Category, DataType, Direction, NodeType, Pin, PinKind};
use rustbot_core::template::Segment;
use rustbot_core::{Graph, GraphFile, NodeId, PinRef, Registry};

use crate::canvas::{self, Hit};
use crate::i18n::{t, t_or};
use crate::state::AppState;
use crate::summary::Line;
use crate::ui::SMALL;

pub(crate) struct Editor {
    focus: FocusHandle,
    state: Entity<AppState>,
    /// How far the view is scrolled: graph `[0, 0]` is drawn at the canvas origin + `pan`.
    pan: Point<Pixels>,
    /// How large the graph is drawn: a graph point `p` is at origin + `pan` + `p * zoom`.
    zoom: f32,
    /// The graph the view was last set up for, so a newly opened one is fitted (D-215).
    fitted: Option<usize>,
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
    /// The open graph and selected node last seen in the state, to follow changes made
    /// elsewhere.
    seen: (Option<usize>, Option<NodeId>),
    /// Where the pointer last was in the window, for pasting there.
    pointer: Option<Point<Pixels>>,
    /// Alt was held at the last pointer move, so dragged nodes do not snap (D-220).
    alt: bool,
    /// A zoom or fit in progress (D-220).
    glide: Option<Glide>,
    /// The canvas scrolls by itself while a drag holds near its edge (D-220).
    edge_scroll: Option<gpui_kit::Task<()>>,
    picker: Option<Picker>,
    /// The open graph's problem marks, made again only when they can change.
    marked: std::cell::RefCell<Option<Marked>>,
}

/// What [`marks`] found, and what it depends on: the graph, and the registry, which comes
/// from the plugins and the memory (D-038).
struct Marked {
    graph: Graph,
    memory: Vec<rustbot_core::MemoryVar>,
    plugins: std::sync::Arc<crate::plugins::Plugins>,
    marks: BTreeMap<NodeId, bool>,
}

/// A zoom or fit in progress (D-220): the zoom goes from `zoom.0` to `zoom.1`, while the
/// graph point shown at `on`, a point of the canvas, slides from `at.0` to `at.1`.
struct Glide {
    start: Instant,
    zoom: (f32, f32),
    at: ([f32; 2], [f32; 2]),
    on: Point<Pixels>,
}

impl Glide {
    /// The zoom and the pan at `progress`, from 0 to 1, eased out.
    fn at(&self, progress: f32) -> (f32, Point<Pixels>) {
        let eased = 1. - (1. - progress.clamp(0., 1.)).powi(3);
        let zoom = (self.zoom.0.ln() + (self.zoom.1.ln() - self.zoom.0.ln()) * eased).exp();
        let shown = [
            self.at.0[0] + (self.at.1[0] - self.at.0[0]) * eased,
            self.at.0[1] + (self.at.1[1] - self.at.0[1]) * eased,
        ];
        let pan = self.on - point(px(shown[0] * zoom), px(shown[1] * zoom));
        (zoom, pan)
    }
}

/// How long a zoom or fit takes. Tests see the end at once.
const GLIDE: Duration = if cfg!(test) {
    Duration::ZERO
} else {
    Duration::from_millis(180)
};

/// The nodes Ctrl+C copied, for Ctrl+V in any graph (D-220).
struct Copied(canvas::Fragment);

impl gpui_kit::Global for Copied {}

/// The one node of `nodes`, if there is exactly one.
fn single(nodes: &BTreeSet<NodeId>) -> Option<NodeId> {
    (nodes.len() == 1).then(|| nodes.first().cloned()).flatten()
}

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

enum Drag {
    None,
    /// Moving the selected nodes, from where they were when `grabbed` was pressed at
    /// `start` (D-220). With `shift`, the press added the node to the selection.
    Nodes {
        start: [f32; 2],
        from: Vec<(NodeId, [f32; 2])>,
        grabbed: NodeId,
        moved: bool,
        shift: bool,
    },
    /// A selection box from `start` to `end`, adding to the nodes in `base` (D-219).
    Box {
        start: [f32; 2],
        end: [f32; 2],
        base: BTreeSet<NodeId>,
    },
    Pan {
        last: Point<Pixels>,
    },
    /// A wire being pulled out of `from`; `to` is the pointer in graph coordinates.
    Wire {
        from: PinRef,
        pin: Pin,
        to: [f32; 2],
    },
}

/// The searchable node list (D-067). With `wire`, it lists only nodes that fit that pin
/// and wires the new node to it.
struct Picker {
    at: [f32; 2],
    query: Entity<InputState>,
    wire: Option<(PinRef, Pin)>,
    _changes: Subscription,
}

impl Editor {
    pub(crate) fn new(state: Entity<AppState>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&state, |this: &mut Self, state, cx| {
            this.follow(state.read(cx));
            cx.notify();
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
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
            selection: BTreeSet::new(),
            seen: (None, None),
            pointer: None,
            alt: false,
            glide: None,
            edge_scroll: None,
            picker: None,
        }
    }

    /// Follows a node selected elsewhere, e.g. from Problems or the tree, and drops nodes
    /// that are gone, e.g. after an undo (D-220).
    fn follow(&mut self, state: &AppState) {
        let now = (state.open_graph, state.selected_node.clone());
        if now != self.seen {
            self.selection = now.1.iter().cloned().collect();
            self.seen = now;
        }
        if let Some(file) = state.open_file() {
            self.selection
                .retain(|id| file.graph.nodes.contains_key(id));
        }
    }

    /// A window position in graph coordinates.
    fn graph_point(&self, position: Point<Pixels>) -> [f32; 2] {
        let at = position - self.view.get().origin - self.pan;
        [f32::from(at.x) / self.zoom, f32::from(at.y) / self.zoom]
    }

    /// Graph length `value` on screen.
    fn scaled(&self, value: f32) -> Pixels {
        px(value * self.zoom)
    }

    /// Zooms by `factor` keeping the graph point under `anchor`, a window position, still.
    fn zoom_at(&mut self, factor: f32, anchor: Point<Pixels>) {
        self.glide = None;
        let before = self.graph_point(anchor);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let origin = self.view.get().origin;
        self.pan = anchor - origin - point(self.scaled(before[0]), self.scaled(before[1]));
    }

    /// Zooms smoothly by `factor`, keeping the graph point under `anchor`, a window
    /// position, still. Notches in quick succession build on where the glide is going
    /// (D-220).
    fn glide_zoom(&mut self, factor: f32, anchor: Point<Pixels>) {
        let target = self.glide.as_ref().map_or(self.zoom, |glide| glide.zoom.1);
        let at = self.graph_point(anchor);
        self.glide = Some(Glide {
            start: Instant::now(),
            zoom: (self.zoom, (target * factor).clamp(MIN_ZOOM, MAX_ZOOM)),
            at: (at, at),
            on: anchor - self.view.get().origin,
        });
    }

    /// Zooms smoothly by `factor` around the middle of the canvas.
    fn zoom_centre(&mut self, factor: f32) {
        let middle = self.view.get().center();
        self.glide_zoom(factor, middle);
    }

    /// Glides to show the whole graph (D-220).
    fn glide_fit(&mut self, cx: &Context<'_, Self>) {
        let Some((zoom, centre)) = self.fit_target(cx) else {
            return;
        };
        let view = self.view.get();
        let middle = view.center();
        self.glide = Some(Glide {
            start: Instant::now(),
            zoom: (self.zoom, zoom),
            at: (self.graph_point(middle), centre),
            on: middle - view.origin,
        });
    }

    /// Moves a glide on, asking for the next frame until it ends.
    fn step_glide(&mut self, window: &mut Window) {
        let Some(glide) = &self.glide else {
            return;
        };
        let progress = if GLIDE.is_zero() {
            1.
        } else {
            glide.start.elapsed().as_secs_f32() / GLIDE.as_secs_f32()
        };
        (self.zoom, self.pan) = glide.at(progress);
        if progress < 1. {
            window.request_animation_frame();
        } else {
            self.glide = None;
        }
    }

    /// The arrow keys move the selected nodes by a grid step, or with nothing selected the
    /// view; Shift moves five times as far (D-220).
    fn arrow(&mut self, [x, y]: [f32; 2], shift: bool, cx: &mut Context<'_, Self>) {
        let step = if shift { 5. } else { 1. };
        let nodes = self.selected(cx);
        if nodes.is_empty() {
            self.pan -= point(px(x * step * 60.), px(y * step * 60.));
            return cx.notify();
        }
        let (dx, dy) = (x * step * GRID, y * step * GRID);
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| {
                for node in &nodes {
                    let [left, top] = canvas::position(file, node);
                    file.layout
                        .nodes
                        .insert(node.clone(), [left + dx, top + dy]);
                }
            });
        });
    }

    /// Shows the whole graph: zoomed out as far as it needs, never in past 100%, and
    /// centred (D-215). Nothing happens before the canvas has a size.
    fn fit(&mut self, cx: &Context<'_, Self>) {
        let Some((zoom, [x, y])) = self.fit_target(cx) else {
            return;
        };
        let size = self.view.get().size;
        self.glide = None;
        self.zoom = zoom;
        self.pan = point(
            size.width / 2. - px(x * zoom),
            size.height / 2. - px(y * zoom),
        );
    }

    /// The zoom that shows the whole graph and the graph point to centre: the middle of
    /// the canvas at 100% for an empty graph. `None` before the canvas has a size.
    fn fit_target(&self, cx: &Context<'_, Self>) -> Option<(f32, [f32; 2])> {
        let size = self.view.get().size;
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        if width <= 0. || height <= 0. {
            return None;
        }
        let state = self.state.read(cx);
        let file = state.open_file()?;
        let Some([left, top, right, bottom]) = bounds(file, &state.registry) else {
            return Some((1., [width / 2., height / 2.]));
        };
        let margin = 40.;
        let zoom = ((width - 2. * margin) / (right - left))
            .min((height - 2. * margin) / (bottom - top))
            .clamp(MIN_ZOOM, 1.);
        Some((
            zoom,
            [f32::midpoint(left, right), f32::midpoint(top, bottom)],
        ))
    }

    /// A newly opened graph is shown as laid out if that fits the canvas, and fitted if
    /// not (D-215).
    fn fit_new_graph(&mut self, cx: &Context<'_, Self>) {
        let size = self.view.get().size;
        let state = self.state.read(cx);
        if self.fitted == state.open_graph || size.width <= px(0.) {
            return;
        }
        self.fitted = state.open_graph;
        let fits = state.open_file().is_some_and(|file| {
            bounds(file, &state.registry).is_none_or(|[_, _, right, bottom]| {
                right <= f32::from(size.width) && bottom <= f32::from(size.height)
            })
        });
        if fits {
            self.pan = Point::default();
            self.zoom = 1.;
        } else {
            self.fit(cx);
        }
    }

    /// The part of the graph on screen, with a margin, as `[left, top, right, bottom]`.
    /// Only what touches it is drawn, so a large graph costs what is visible. `None` until
    /// the canvas has been laid out once.
    fn visible(&self) -> Option<[f32; 4]> {
        let size = self.view.get().size;
        if size.width <= px(0.) || size.height <= px(0.) {
            return None;
        }
        let margin = 40.;
        let left = -f32::from(self.pan.x) / self.zoom - margin;
        let top = -f32::from(self.pan.y) / self.zoom - margin;
        Some([
            left,
            top,
            left + f32::from(size.width) / self.zoom + 2. * margin,
            top + f32::from(size.height) / self.zoom + 2. * margin,
        ])
    }

    fn hit(&self, at: [f32; 2], cx: &Context<'_, Self>) -> Option<(Hit, [f32; 2])> {
        let state = self.state.read(cx);
        let file = state.open_file()?;
        let hit = canvas::hit(file, &state.registry, at);
        let corner = match &hit {
            Hit::Node(id) => canvas::position(file, id),
            _ => [0., 0.],
        };
        Some((hit, corner))
    }

    /// Selects `nodes`; `primary` is the one Properties shows (D-220).
    fn select(
        &mut self,
        nodes: BTreeSet<NodeId>,
        primary: Option<NodeId>,
        cx: &mut Context<'_, Self>,
    ) {
        self.selection = nodes;
        let seen = &mut self.seen;
        self.state.update(cx, |state, cx| {
            state.selected_node = primary;
            state.bot_selected = false;
            *seen = (state.open_graph, state.selected_node.clone());
            cx.notify();
        });
    }

    fn select_one(&mut self, node: Option<NodeId>, cx: &mut Context<'_, Self>) {
        self.select(node.iter().cloned().collect(), node, cx);
    }

    /// The selected nodes, with the one Properties shows.
    fn selected(&self, cx: &Context<'_, Self>) -> BTreeSet<NodeId> {
        let mut nodes = self.selection.clone();
        nodes.extend(self.state.read(cx).selected_node.clone());
        nodes
    }

    /// A press on node `id`: it is selected, or with Shift added or taken out, and the
    /// selection can then be dragged (D-220).
    fn press_node(&mut self, id: NodeId, at: [f32; 2], shift: bool, cx: &mut Context<'_, Self>) {
        let mut nodes = self.selection.clone();
        if shift {
            if !nodes.remove(&id) {
                nodes.insert(id.clone());
            }
        } else if !nodes.contains(&id) {
            nodes = BTreeSet::from([id.clone()]);
        }
        let primary = if nodes.contains(&id) {
            Some(id.clone())
        } else {
            single(&nodes)
        };
        self.select(nodes, primary, cx);
        let state = self.state.read(cx);
        let Some(file) = state.open_file().filter(|_| self.selection.contains(&id)) else {
            return;
        };
        let from = self
            .selection
            .iter()
            .map(|node| (node.clone(), canvas::position(file, node)))
            .collect();
        self.drag = Drag::Nodes {
            start: at,
            from,
            grabbed: id,
            moved: false,
            shift,
        };
    }

    /// Copies the selected nodes for Ctrl+V (D-220).
    fn copy(&self, cx: &mut Context<'_, Self>) {
        let state = self.state.read(cx);
        let Some(file) = state.open_file() else {
            return;
        };
        let fragment = canvas::copy(file, &state.registry, &self.selected(cx));
        if !fragment.is_empty() {
            cx.set_global(Copied(fragment));
        }
    }

    /// Adds `fragment` with its corner at `at`, or 40 px below and right of where it was
    /// copied, and selects what was added (D-220).
    fn paste(
        &mut self,
        fragment: &canvas::Fragment,
        at: Option<[f32; 2]>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(corner) = fragment.corner() else {
            return;
        };
        let offset = at.map_or([40., 40.], |at| {
            [snap(at[0]) - corner[0], snap(at[1]) - corner[1]]
        });
        let mut added = Vec::new();
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| {
                added = canvas::paste(file, fragment, offset);
            });
        });
        let nodes: BTreeSet<NodeId> = added.into_iter().collect();
        let primary = single(&nodes);
        self.select(nodes, primary, cx);
    }

    fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus.focus(window, cx);
        self.picker = None;
        self.glide = None;
        self.button = event.button;
        // The middle button, or the left with Space held, pans (D-219).
        if event.button == MouseButton::Middle || self.space {
            self.drag = Drag::Pan {
                last: event.position,
            };
            return cx.notify();
        }
        let at = self.graph_point(event.position);
        match self.hit(at, cx) {
            Some((Hit::Pin(from, pin), _)) => self.drag = Drag::Wire { from, pin, to: at },
            Some((Hit::Node(id), _)) => self.press_node(id, at, event.modifiers.shift, cx),
            // Shift+drag on empty canvas draws a box that adds to the selection (D-219).
            _ if event.modifiers.shift => {
                self.drag = Drag::Box {
                    start: at,
                    end: at,
                    base: self.selection.clone(),
                };
            }
            _ => {
                self.select_one(None, cx);
                self.drag = Drag::Pan {
                    last: event.position,
                };
            }
        }
        cx.notify();
    }

    fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if event.pressed_button != Some(self.button) && !matches!(self.drag, Drag::None) {
            // The button was let go outside the canvas.
            return self.finish_drag(event.position, window, cx);
        }
        self.pointer = Some(event.position);
        self.alt = event.modifiers.alt;
        self.drag_to(event.position, cx);
        self.scroll_at_edge(cx);
    }

    /// Carries the drag to the window position `position`.
    fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<'_, Self>) {
        let at = self.graph_point(position);
        match &mut self.drag {
            Drag::None => return,
            Drag::Nodes {
                start,
                from,
                grabbed,
                moved,
                ..
            } => {
                let mut delta = [at[0] - start[0], at[1] - start[1]];
                // The grabbed node snaps to the grid, and the others keep their places
                // around it; Alt turns snapping off (D-220).
                if !self.alt
                    && let Some((_, [x, y])) = from.iter().find(|(id, _)| id == grabbed)
                {
                    delta = [snap(x + delta[0]) - x, snap(y + delta[1]) - y];
                }
                let (from, undoable) = (from.clone(), !*moved);
                *moved = true;
                self.state.update(cx, |state, cx| {
                    state.edit(undoable, cx, |file, _| {
                        for (id, [x, y]) in from {
                            file.layout.nodes.insert(id, [x + delta[0], y + delta[1]]);
                        }
                    });
                });
            }
            Drag::Box { start, end, base } => {
                *end = at;
                let state = self.state.read(cx);
                if let Some(file) = state.open_file() {
                    let mut nodes = base.clone();
                    nodes.extend(canvas::in_box(file, &state.registry, *start, at));
                    self.selection = nodes;
                }
            }
            Drag::Pan { last } => {
                self.pan += position - *last;
                *last = position;
            }
            Drag::Wire { to, .. } => *to = at,
        }
        cx.notify();
    }

    /// How far a frame scrolls the canvas while a node, a wire or a box is dragged within
    /// `EDGE` of its sides: faster the closer to the side (D-220).
    fn edge_push(&self) -> Point<Pixels> {
        const EDGE: f32 = 40.;
        const FASTEST: f32 = 14.;
        let dragging = matches!(
            self.drag,
            Drag::Nodes { .. } | Drag::Wire { .. } | Drag::Box { .. }
        );
        let Some(pointer) = self.pointer.filter(|_| dragging) else {
            return Point::default();
        };
        let view = self.view.get();
        let push = |near: f32, far: f32| {
            if near < EDGE {
                FASTEST * (1. - near.max(0.) / EDGE)
            } else if far < EDGE {
                -FASTEST * (1. - far.max(0.) / EDGE)
            } else {
                0.
            }
        };
        let from = pointer - view.origin;
        let (x, y) = (f32::from(from.x), f32::from(from.y));
        let (width, height) = (f32::from(view.size.width), f32::from(view.size.height));
        point(px(push(x, width - x)), px(push(y, height - y)))
    }

    /// Starts scrolling by itself while a drag holds near the canvas's edge (D-220).
    fn scroll_at_edge(&mut self, cx: &mut Context<'_, Self>) {
        if self.edge_scroll.is_some() || self.edge_push() == Point::default() {
            return;
        }
        self.edge_scroll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let going = this.update(cx, |this, cx| {
                    let push = this.edge_push();
                    let pointer = this.pointer.filter(|_| push != Point::default());
                    let Some(pointer) = pointer else {
                        this.edge_scroll = None;
                        return false;
                    };
                    this.pan += push;
                    this.drag_to(pointer, cx);
                    true
                });
                if !matches!(going, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let on_empty = matches!(self.drag, Drag::Pan { .. }) && !self.space;
        self.finish_drag(event.position, window, cx);
        // A double click on empty canvas adds a node there (D-215). On release, as the
        // press moves the focus to the canvas.
        if on_empty && event.click_count >= 2 && event.button == MouseButton::Left {
            let at = self.graph_point(event.position);
            self.open_picker(at, None, window, cx);
        }
    }

    /// Ends a drag. A wire dropped on a fitting pin joins it; dropped on empty canvas, it
    /// opens the node list for nodes that fit.
    fn finish_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Wire { from, pin, .. } => {
                let at = self.graph_point(position);
                match self.hit(at, cx) {
                    Some((Hit::Pin(to, other), _))
                        if canvas::fits(&pin, &other) && to.node != from.node =>
                    {
                        self.state.update(cx, |state, cx| {
                            state.edit(true, cx, |file, _| {
                                canvas::connect(file, (&from, &pin), &to);
                            });
                        });
                    }
                    Some((Hit::Empty, _)) => self.open_picker(at, Some((from, pin)), window, cx),
                    _ => {}
                }
            }
            Drag::Box { .. } => {
                let nodes = std::mem::take(&mut self.selection);
                let primary = single(&nodes);
                self.select(nodes, primary, cx);
            }
            // A click on one of several selected nodes selects it alone, as in Figma.
            Drag::Nodes {
                grabbed,
                moved: false,
                shift: false,
                ..
            } if self.selection.len() > 1 => self.select_one(Some(grabbed), cx),
            _ => {}
        }
        cx.notify();
    }

    fn open_picker(
        &mut self,
        at: [f32; 2],
        wire: Option<(PinRef, Pin)>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("picker-search")));
        let changes = cx.subscribe_in(&query, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event
                && let Some((kind, _)) = this.matches(cx).into_iter().next()
            {
                this.pick(&kind, cx);
            }
            let _ = window;
            cx.notify();
        });
        query.update(cx, |query, cx| query.focus(window, cx));
        self.picker = Some(Picker {
            at,
            query,
            wire,
            _changes: changes,
        });
        cx.notify();
    }

    /// The node types the picker lists: `(id, name)`, sorted by name.
    fn matches(&self, cx: &Context<'_, Self>) -> Vec<(String, String)> {
        let Some(picker) = &self.picker else {
            return Vec::new();
        };
        let query = picker.query.read(cx).value().to_lowercase();
        let state = self.state.read(cx);
        // The graph's trigger: a graph has one, and some nodes work under some only (D-094).
        let trigger = state.open_file().and_then(|file| {
            file.graph.nodes.values().find_map(|node| {
                let kind = state.registry.get(&node.kind)?;
                (kind.category == Category::Trigger).then_some(kind.id.as_str())
            })
        });
        // With buttons or a menu, nodes that work after a click are offered too (D-097).
        let clicks = state.open_file().is_some_and(|file| {
            file.graph
                .nodes
                .values()
                .any(|node| !rustbot_core::registry::click_items(node).is_empty())
        });
        let mut found: Vec<(String, String)> = state
            .registry
            .iter()
            .filter(|node| {
                node.category != Category::Trigger
                    && trigger.is_none_or(|trigger| {
                        node.triggers.is_empty()
                            || node
                                .triggers
                                .iter()
                                .any(|t| t == trigger || (clicks && t == "core.click"))
                    })
            })
            .filter(|node| {
                picker
                    .wire
                    .as_ref()
                    .is_none_or(|(_, pin)| canvas::fitting_pin(node, pin).is_some())
            })
            .map(|node| (node.id.clone(), node_name(&node.id)))
            .filter(|(id, name)| {
                name.to_lowercase().contains(&query) || id.to_lowercase().contains(&query)
            })
            .collect();
        found.sort_by(|a, b| a.1.cmp(&b.1));
        found
    }

    /// Adds a node from the picker, wired to the pin the picker was opened from.
    fn pick(&mut self, kind: &str, cx: &mut Context<'_, Self>) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        let mut added = None;
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, registry| {
                // The new node's title, where its run and a lone output are, sits under the
                // pointer, on the wire's side.
                let left = match &picker.wire {
                    Some((_, pin)) if pin.direction == Direction::In => canvas::WIDTH,
                    _ => 0.,
                };
                let at = [
                    snap(picker.at[0] - left),
                    snap(picker.at[1] - canvas::HEADER / 2.),
                ];
                let id = canvas::add_node(file, registry, kind, at);
                if let Some((from, pin)) = &picker.wire {
                    let target = registry
                        .get(kind)
                        .and_then(|node| canvas::fitting_pin(node, pin));
                    if let Some(target) = target {
                        let to = PinRef {
                            node: id.clone(),
                            pin: target.name.clone(),
                        };
                        canvas::connect(file, (from, pin), &to);
                    }
                }
                added = Some(id);
            });
        });
        self.select_one(added, cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if key == "escape" {
            self.picker = None;
            self.drag = Drag::None;
            return cx.notify();
        }
        // Typing in the node list is not a shortcut for the canvas.
        if self.picker.is_some() {
            return;
        }
        let state = self.state.clone();
        match key {
            "space" if !modifiers.modified() => {
                self.space = true;
                cx.notify();
            }
            "delete" | "backspace" => {
                let nodes = self.selected(cx);
                if nodes.is_empty() {
                    return;
                }
                self.select_one(None, cx);
                state.update(cx, |state, cx| {
                    state.edit(true, cx, |file, _| {
                        for node in &nodes {
                            canvas::remove_node(file, node);
                        }
                    });
                });
            }
            "a" if modifiers.control => {
                let nodes: BTreeSet<NodeId> = state
                    .read(cx)
                    .open_file()
                    .map_or_else(BTreeSet::new, |file| {
                        file.graph.nodes.keys().cloned().collect()
                    });
                let primary = single(&nodes);
                self.select(nodes, primary, cx);
            }
            "c" if modifiers.control => self.copy(cx),
            "v" if modifiers.control => {
                let Some(Copied(fragment)) = cx.try_global::<Copied>() else {
                    return;
                };
                let fragment = fragment.clone();
                // At the pointer when it is over the canvas.
                let at = self
                    .pointer
                    .filter(|pointer| self.view.get().contains(pointer))
                    .map(|pointer| self.graph_point(pointer));
                self.paste(&fragment, at, cx);
            }
            "d" if modifiers.control => {
                let app = state.read(cx);
                let Some(file) = app.open_file() else {
                    return;
                };
                let fragment = canvas::copy(file, &app.registry, &self.selected(cx));
                self.paste(&fragment, None, cx);
            }
            "z" if modifiers.control => {
                state.update(cx, |state, cx| state.undo(modifiers.shift, cx));
            }
            "y" if modifiers.control => state.update(cx, |state, cx| state.undo(true, cx)),
            "f" if !modifiers.control && !modifiers.alt => {
                self.glide_fit(cx);
                cx.notify();
            }
            "0" if modifiers.control => {
                self.glide = None;
                self.zoom_centre(1. / self.zoom);
                cx.notify();
            }
            "=" | "+" if modifiers.control => {
                self.zoom_centre(BUTTON_ZOOM);
                cx.notify();
            }
            "-" if modifiers.control => {
                self.zoom_centre(1. / BUTTON_ZOOM);
                cx.notify();
            }
            "left" => self.arrow([-1., 0.], modifiers.shift, cx),
            "right" => self.arrow([1., 0.], modifiers.shift, cx),
            "up" => self.arrow([0., -1.], modifiers.shift, cx),
            "down" => self.arrow([0., 1.], modifiers.shift, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if event.keystroke.key == "space" {
            self.space = false;
            cx.notify();
        }
    }

    /// A mouse wheel zooms around the pointer. A touchpad or a touchscreen pans, and zooms
    /// with Ctrl (D-218).
    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let wheel = !event.delta.precise() && event.source == ScrollSource::Pointer;
        if wheel || event.modifiers.control || event.modifiers.platform {
            match event.delta {
                // Wheel notches glide, and a touchpad follows the fingers (D-220).
                ScrollDelta::Lines(lines) => {
                    self.glide_zoom(WHEEL_ZOOM.powf(lines.y), event.position);
                }
                ScrollDelta::Pixels(pixels) => {
                    self.zoom_at(WHEEL_ZOOM.powf(f32::from(pixels.y) / 50.), event.position);
                }
            }
        } else {
            self.glide = None;
            self.pan += event.delta.pixel_delta(px(20.));
        }
        cx.notify();
    }

    /// Node `id` (D-222, D-224): its title with its icon in its category's colour, what it
    /// does, and its pins, filled when wired. `mark` is `Some(true)` for a problem and
    /// `Some(false)` for a warning.
    fn render_node(
        &self,
        file: &GraphFile,
        registry: &Registry,
        id: &NodeId,
        mark: Option<bool>,
        wired: &BTreeSet<(&NodeId, &str)>,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let node = &file.graph.nodes[id];
        let kind = registry.get(&node.kind);
        let all = registry.pins(node);
        let lines = kind.map_or_else(Vec::new, |kind| crate::summary::summary(node, kind));
        let [x, y] = canvas::position(file, id);
        let [w, h] = canvas::size(&all, lines.len());
        let selected =
            self.selection.contains(id) || self.state.read(cx).selected_node.as_ref() == Some(id);
        let category = kind.map(|kind| kind.category);
        let accent = category_color(category, cx);
        let title = node_title(node, kind);
        let pins = self.render_pins(node, id, &all, lines.len(), wired, cx);
        let header = h_flex()
            .h(self.scaled(canvas::HEADER))
            .px(self.scaled(10.))
            .gap(self.scaled(7.))
            .rounded_t(self.scaled(8.))
            .bg(accent.opacity(HEADER_TINT))
            .border_b_1()
            .border_color(accent.opacity(HEADER_LINE))
            .child(
                Icon::new(crate::summary::icon(&node.kind, category))
                    .with_size(self.scaled(14.))
                    .text_color(accent),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(self.scaled(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            );
        let body = (!lines.is_empty()).then(|| {
            v_flex()
                .px(self.scaled(10.))
                .pt(self.scaled(canvas::PAD))
                .text_size(self.scaled(12.))
                .text_color(theme.muted_foreground)
                .children(lines.iter().map(|line| self.render_line(line, cx)))
        });
        // The selection is a ring around the node, so that a problem's colour still shows.
        let ring = selected.then(|| {
            div()
                .absolute()
                .top(-self.scaled(4.))
                .left(-self.scaled(4.))
                .right(-self.scaled(4.))
                .bottom(-self.scaled(4.))
                .rounded(self.scaled(11.))
                .border_2()
                .border_color(theme.ring)
        });
        div()
            .absolute()
            .left(self.pan.x + self.scaled(x))
            .top(self.pan.y + self.scaled(y))
            .w(self.scaled(w))
            .h(self.scaled(h))
            .rounded(self.scaled(8.))
            .border_1()
            .when(mark.is_some(), Styled::border_2)
            .border_color(match mark {
                Some(true) => theme.danger,
                Some(false) => theme.warning,
                None => theme.input,
            })
            .bg(theme.popover)
            .shadow_sm()
            .children(ring)
            .child(header)
            .children(body)
            .children(pins)
    }

    /// A node's pins, filled when wired, and the names of those in rows (D-224).
    fn render_pins(
        &self,
        node: &rustbot_core::Node,
        id: &NodeId,
        all: &[Pin],
        lines: usize,
        wired: &BTreeSet<(&NodeId, &str)>,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme();
        let clicks = click_labels(node);
        let mut pins: Vec<AnyElement> = Vec::new();
        for direction in [Direction::In, Direction::Out] {
            for (pin, [pin_x, pin_y]) in canvas::pins(all, direction, lines) {
                let color = pin_color(pin.kind, cx);
                let on = wired.contains(&(id, pin.name.as_str()));
                let dot = div()
                    .absolute()
                    .left(self.scaled(pin_x - 5.))
                    .top(self.scaled(pin_y - 5.))
                    .size(self.scaled(10.))
                    .rounded_full()
                    .border_2()
                    .border_color(color)
                    .bg(if on { color } else { theme.popover });
                pins.push(dot.into_any_element());
                if canvas::in_title(all, pin) {
                    continue;
                }
                // A button's or menu option's output is named by its label (D-098, D-099).
                let name = clicks
                    .get(&pin.name)
                    .cloned()
                    .unwrap_or_else(|| t_or(&format!("pin-{}", pin.name), &pin.name));
                let label = div()
                    .absolute()
                    .top(self.scaled(pin_y - 8.))
                    .text_size(self.scaled(11.))
                    .text_color(theme.muted_foreground)
                    .child(name);
                let label = if direction == Direction::In {
                    label.left(self.scaled(12.))
                } else {
                    label.right(self.scaled(12.))
                };
                pins.push(label.into_any_element());
            }
        }
        pins
    }

    /// A line of what a node does, with its variables as chips (D-224). A plain text ends
    /// in "…"; with variables, the line is cut at the node's edge, and a long field name
    /// gives way to them.
    fn render_line(&self, line: &Line, cx: &Context<'_, Self>) -> AnyElement {
        let theme = cx.theme();
        let chip = |text: String| {
            div()
                .flex_shrink_0()
                .px(self.scaled(4.))
                .rounded(self.scaled(3.))
                .bg(theme.primary.opacity(0.16))
                .text_color(theme.link)
                .font_family(theme.mono_font_family.clone())
                .text_size(self.scaled(11.))
                .child(text)
        };
        let row = h_flex()
            .h(self.scaled(canvas::LINE))
            .gap(self.scaled(4.))
            .overflow_hidden()
            .whitespace_nowrap();
        match line {
            Line::Text { label, text } => {
                let segments = rustbot_core::template::parse(text)
                    .unwrap_or_else(|_| vec![Segment::Text(text.clone())]);
                let plain = matches!(segments.as_slice(), [Segment::Text(_)]);
                let label = label.as_ref().map(|label| {
                    let label = div().child(format!("{label}:"));
                    if plain {
                        label.flex_shrink_0()
                    } else {
                        label.min_w_0().truncate()
                    }
                });
                row.children(label)
                    .children(segments.into_iter().map(|segment| {
                        match segment {
                            Segment::Text(text) if plain => crate::emoji::text(text)
                                .min_w_0()
                                .truncate()
                                .into_any_element(),
                            Segment::Text(text) => {
                                crate::emoji::text(text).flex_shrink_0().into_any_element()
                            }
                            Segment::Var(path) => chip(path.join(".")).into_any_element(),
                        }
                    }))
                    .into_any_element()
            }
            Line::On(label) => row
                .child(Icon::new(IconName::Check).with_size(self.scaled(12.)))
                .child(label.clone())
                .into_any_element(),
            Line::Names(names) => row
                .children(names.iter().map(|name| chip(name.clone())))
                .into_any_element(),
        }
    }

    /// The wires, and the one being pulled, painted under the nodes. Painting also records
    /// where the canvas is in the window, for turning pointer positions into graph ones.
    fn render_wires(
        &self,
        file: &GraphFile,
        registry: &Registry,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let mut wires: Vec<([f32; 2], [f32; 2], Hsla)> = file
            .graph
            .edges
            .iter()
            .filter_map(|edge| {
                let from = canvas::pin_position(file, registry, &edge.from)?;
                let to = canvas::pin_position(file, registry, &edge.to)?;
                let kind = registry
                    .pins(file.graph.nodes.get(&edge.from.node)?)
                    .into_iter()
                    .find(|pin| pin.name == edge.from.pin)?
                    .kind;
                // The selected nodes' wires stand out (D-222).
                let hot = [&edge.from.node, &edge.to.node].into_iter().any(|node| {
                    self.selection.contains(node)
                        || self.state.read(cx).selected_node.as_ref() == Some(node)
                });
                let color = if hot {
                    cx.theme().ring
                } else {
                    pin_color(kind, cx).opacity(0.6)
                };
                Some((from, to, color))
            })
            .collect();
        if let Drag::Wire { from, pin, to } = &self.drag
            && let Some(start) = canvas::pin_position(file, registry, from)
        {
            let (a, b) = if pin.direction == Direction::Out {
                (start, *to)
            } else {
                (*to, start)
            };
            wires.push((a, b, cx.theme().ring));
        }
        let visible = self.visible();
        wires.retain(|(a, b, _)| {
            let Some(visible) = visible else {
                return false;
            };
            let bend = ((b[0] - a[0]).abs() * 0.5).max(40.);
            let min = [a[0].min(b[0]) - bend, a[1].min(b[1])];
            let max = [a[0].max(b[0]) + bend, a[1].max(b[1])];
            canvas::in_view(visible, min, max)
        });
        let view = self.view.clone();
        let (pan, zoom) = (self.pan, self.zoom);
        let dot = cx.theme().muted_foreground.opacity(0.22);
        canvas(
            move |bounds, _, _| view.set(bounds),
            move |bounds, (), window, _| {
                paint_grid(window, bounds, pan, zoom, dot);
                // One path per colour: the GPU rasterizes each path on its own, so dozens of
                // single-wire paths cost more than the rest of the frame.
                let mut paths: Vec<(Hsla, PathBuilder)> = Vec::new();
                for (a, b, color) in wires {
                    let a = bounds.origin + pan + point(px(a[0] * zoom), px(a[1] * zoom));
                    let b = bounds.origin + pan + point(px(b[0] * zoom), px(b[1] * zoom));
                    let bend = ((b.x - a.x).abs() * 0.5).max(px(40. * zoom));
                    let ix = paths
                        .iter()
                        .position(|(c, _)| *c == color)
                        .unwrap_or_else(|| {
                            paths.push((color, PathBuilder::stroke(px((2. * zoom).max(1.)))));
                            paths.len() - 1
                        });
                    let path = &mut paths[ix].1;
                    path.move_to(a);
                    path.cubic_bezier_to(b, point(a.x + bend, a.y), point(b.x - bend, b.y));
                }
                for (color, path) in paths {
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// "+ Node" in the canvas's corner (D-215).
    fn render_corner(cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        gpui_kit::component::h_flex()
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .gap(px(6.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("add-node")
                    .outline()
                    .icon(Icon::new(IconName::Plus))
                    .label(t("canvas-add"))
                    .bg(cx.theme().background)
                    .shadow_sm()
                    .on_click(cx.listener(|this, _, window, cx| {
                        let origin = this.view.get().origin;
                        let at = this.graph_point(origin + point(px(120.), px(80.)));
                        this.open_picker(at, None, window, cx);
                    })),
            )
    }

    /// −, the zoom in percent, + and Fit in the bottom right corner (D-220, D-222).
    fn render_zoom(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let button = |id: &'static str, icon: IconName, tip: String| {
            Button::new(id)
                .ghost()
                .with_size(px(26.))
                .icon(Icon::new(icon))
                .tooltip(tip)
        };
        h_flex()
            .absolute()
            .bottom(px(12.))
            .right(px(12.))
            .h(px(32.))
            .px(px(2.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_sm()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                button("zoom-out", IconName::Minus, t("canvas-zoom-out")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.zoom_centre(1. / BUTTON_ZOOM);
                        cx.notify();
                    },
                )),
            )
            .child(
                Button::new("zoom-reset")
                    .ghost()
                    .small()
                    .w(px(48.))
                    .label(format!("{:.0}%", self.zoom * 100.))
                    .tooltip(t("canvas-zoom-reset"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.glide = None;
                        this.zoom_centre(1. / this.zoom);
                        cx.notify();
                    })),
            )
            .child(
                button("zoom-in", IconName::Plus, t("canvas-zoom-in")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.zoom_centre(BUTTON_ZOOM);
                        cx.notify();
                    },
                )),
            )
            .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(theme.border))
            .child(
                button("fit-graph", IconName::Scan, t("canvas-fit-hint")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.glide_fit(cx);
                        cx.notify();
                    },
                )),
            )
    }

    /// The nodes on screen, marked with their problems and warnings.
    /// [`marks`] for the open graph. Checking 500 nodes takes about 5 ms, too long for
    /// every frame, while comparing the graph with the one last checked takes far less.
    fn marks(&self, state: &AppState, graph: &Graph) -> BTreeMap<NodeId, bool> {
        let mut marked = self.marked.borrow_mut();
        let memory = &state.project.manifest.memory;
        let same = marked.as_ref().is_some_and(|marked| {
            std::sync::Arc::ptr_eq(&marked.plugins, &state.plugins)
                && marked.memory == *memory
                && marked.graph == *graph
        });
        if !same {
            *marked = Some(Marked {
                graph: graph.clone(),
                memory: memory.clone(),
                plugins: state.plugins.clone(),
                marks: marks(&state.registry, graph),
            });
        }
        marked
            .as_ref()
            .map_or_else(BTreeMap::new, |marked| marked.marks.clone())
    }

    /// The nodes when zoomed far out (D-227), where their text would be too small to read:
    /// frames, headers, bars for the lines and pins, all painted by one canvas, and only
    /// the titles as elements. Hundreds of nodes laid out one by one take longer than a
    /// frame.
    fn render_far<'a>(
        &self,
        file: &GraphFile,
        registry: &Registry,
        shown: impl Iterator<Item = (&'a NodeId, &'a rustbot_core::Node)>,
        marks: &BTreeMap<NodeId, bool>,
        wired: &BTreeSet<(&NodeId, &str)>,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme();
        let selected = self.state.read(cx).selected_node.as_ref();
        let mut titles: Vec<AnyElement> = Vec::new();
        let mut nodes: Vec<FarNode> = Vec::new();
        for (id, node) in shown {
            let kind = registry.get(&node.kind);
            let all = registry.pins(node);
            let lines = kind.map_or_else(Vec::new, |kind| crate::summary::summary(node, kind));
            let at = canvas::position(file, id);
            let size = canvas::size(&all, lines.len());
            let accent = category_color(kind.map(|kind| kind.category), cx);
            let mut pins = Vec::new();
            for direction in [Direction::In, Direction::Out] {
                for (pin, place) in canvas::pins(&all, direction, lines.len()) {
                    let on = wired.contains(&(id, pin.name.as_str()));
                    pins.push((place, pin_color(pin.kind, cx), on));
                }
            }
            nodes.push(FarNode {
                at,
                size,
                accent,
                mark: marks.get(id).copied(),
                selected: self.selection.contains(id) || selected == Some(id),
                bars: lines.iter().map(|line| bar_width(line, size[0])).collect(),
                pins,
            });
            titles.push(
                div()
                    .absolute()
                    .left(self.pan.x + self.scaled(at[0] + 10.))
                    .top(self.pan.y + self.scaled(at[1]))
                    .w(self.scaled(size[0] - 20.))
                    .h(self.scaled(canvas::HEADER))
                    .flex()
                    .items_center()
                    .text_size(self.scaled(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().min_w_0().truncate().child(node_title(node, kind)))
                    .into_any_element(),
            );
        }
        let colors = FarColors {
            fill: theme.popover,
            line: theme.input,
            bar: theme.muted_foreground.opacity(0.3),
            ring: theme.ring,
            danger: theme.danger,
            warning: theme.warning,
        };
        let (pan, zoom) = (self.pan, self.zoom);
        let shapes = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for node in &nodes {
                    paint_far(window, bounds.origin + pan, zoom, node, &colors);
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element();
        std::iter::once(shapes).chain(titles).collect()
    }

    fn render_nodes(&self, cx: &Context<'_, Self>) -> Vec<gpui_kit::AnyElement> {
        let state = self.state.read(cx);
        let (Some(file), Some(visible)) = (state.open_file(), self.visible()) else {
            return Vec::new();
        };
        let marks = self.marks(state, &file.graph);
        let wired: BTreeSet<(&NodeId, &str)> = file
            .graph
            .edges
            .iter()
            .flat_map(|edge| {
                [
                    (&edge.from.node, edge.from.pin.as_str()),
                    (&edge.to.node, edge.to.pin.as_str()),
                ]
            })
            .collect();
        let shown = file.graph.nodes.iter().filter(|(id, node)| {
            let corner = canvas::position(file, id);
            let (pins, lines) = canvas::shape(node, &state.registry);
            let [width, height] = canvas::size(&pins, lines);
            canvas::in_view(visible, corner, [corner[0] + width, corner[1] + height])
        });
        if self.zoom < FAR_ZOOM {
            return self.render_far(file, &state.registry, shown, &marks, &wired, cx);
        }
        shown
            .map(|(id, _)| {
                let mark = marks.get(id).copied();
                self.render_node(file, &state.registry, id, mark, &wired, cx)
                    .into_any_element()
            })
            .collect()
    }

    /// The selection box between graph points `a` and `b` (D-219).
    fn render_box(&self, a: [f32; 2], b: [f32; 2], cx: &Context<'_, Self>) -> gpui_kit::Div {
        let ring = cx.theme().ring;
        div()
            .absolute()
            .left(self.pan.x + self.scaled(a[0].min(b[0])))
            .top(self.pan.y + self.scaled(a[1].min(b[1])))
            .w(self.scaled((a[0] - b[0]).abs()))
            .h(self.scaled((a[1] - b[1]).abs()))
            .border_1()
            .border_color(ring)
            .bg(ring.opacity(0.08))
    }

    fn render_picker(
        &self,
        picker: &Picker,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let matches = self.matches(cx);
        let empty = matches.is_empty();
        let rows = matches
            .into_iter()
            .take(12)
            .enumerate()
            .map(|(ix, (kind, name))| {
                ListItem::new(ix)
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick(&kind, cx);
                    }))
            });
        // It opens away from the nearer edge of the canvas, stays inside it, and scrolls
        // when the room is short. Before the canvas is first painted its size is unknown.
        let size = self.view.get().size;
        let at = self.pan + point(self.scaled(picker.at[0]), self.scaled(picker.at[1]));
        let up = size.height > px(0.) && at.y > size.height / 2.;
        let room = if up { at.y } else { size.height - at.y } - px(8.);
        let left = if size.width > px(0.) {
            at.x.min(size.width - px(248.)).max(px(8.))
        } else {
            at.x
        };
        v_flex()
            .absolute()
            .left(left)
            .map(|this| {
                if up {
                    this.bottom(size.height - at.y)
                } else {
                    this.top(at.y)
                }
            })
            .when(size.height > px(0.), |this| this.max_h(room.max(px(120.))))
            .w(px(240.))
            .p(px(4.))
            .gap(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            // Clicks in the list are not clicks on the canvas.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(Input::new(&picker.query))
            .child(
                v_flex()
                    .id("picker-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .children(empty.then(|| {
                        div()
                            .p(px(6.))
                            .text_size(SMALL)
                            .text_color(theme.muted_foreground)
                            .child(t("picker-empty"))
                    })),
            )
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

fn pin_color(kind: PinKind, cx: &gpui_kit::App) -> Hsla {
    let theme = cx.theme();
    match kind {
        PinKind::Flow => theme.muted_foreground,
        PinKind::Data(DataType::Text) => theme.cyan,
        PinKind::Data(DataType::Number) => theme.yellow,
        PinKind::Data(DataType::Bool) => theme.red,
        PinKind::Data(DataType::User) => theme.blue,
        PinKind::Data(DataType::Channel) => theme.green,
        PinKind::Data(DataType::Server) => theme.magenta,
        PinKind::Data(DataType::Role) => theme.yellow_light,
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
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    let at = this.graph_point(event.position);
                    this.open_picker(at, None, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(Self::mouse_move))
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
            .children(picker)
            .into_any_element()
    }
}

/// `value` on the grid.
fn snap(value: f32) -> f32 {
    (value / GRID).round() * GRID
}

/// The dot grid under the wires, moving with the view (D-220). Zoomed out, every second
/// or fourth dot is left out, so dots stay at least `MIN_DOTS` apart.
/// The canvas: darker than the panels around it, so nodes stand above it (D-222). The
/// app's themes give the active tab the same colour (`themes/rustbot.json`).
pub(crate) fn canvas_color(theme: &gpui_kit::component::Theme) -> Hsla {
    let mut color = theme.background;
    color.l *= if theme.mode.is_dark() { 0.78 } else { 0.96 };
    color
}

fn paint_grid(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    pan: Point<Pixels>,
    zoom: f32,
    color: Hsla,
) {
    // About 0.5 µs a dot (docs/PERFORMANCE.md): a maximized window has about 4000.
    const MIN_DOTS: f32 = 18.;
    let mut step = GRID * zoom;
    while step < MIN_DOTS {
        step *= 2.;
    }
    let first = |offset: Pixels| f32::from(offset).rem_euclid(step);
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let dot = gpui_kit::size(px(2.), px(2.));
    let mut y = first(pan.y);
    while y < height {
        let mut x = first(pan.x);
        while x < width {
            let at = bounds.origin + point(px(x - 1.), px(y - 1.));
            window.paint_quad(gpui_kit::fill(Bounds::new(at, dot), color));
            x += step;
        }
        y += step;
    }
}

/// A node as [`Editor::render_far`] paints it, in graph units.
struct FarNode {
    at: [f32; 2],
    size: [f32; 2],
    accent: Hsla,
    mark: Option<bool>,
    selected: bool,
    /// The width of each line's bar.
    bars: Vec<f32>,
    /// Where each pin is in the node, its colour, and whether it is wired.
    pins: Vec<([f32; 2], Hsla, bool)>,
}

struct FarColors {
    fill: Hsla,
    line: Hsla,
    bar: Hsla,
    ring: Hsla,
    danger: Hsla,
    warning: Hsla,
}

/// How long a line's bar is far out: about as long as its text, within the node (D-227).
fn bar_width(line: &Line, node_width: f32) -> f32 {
    let chars = match line {
        Line::Text { label, text } => {
            label.as_ref().map_or(0, |label| label.chars().count() + 2) + text.chars().count()
        }
        Line::On(label) => label.chars().count() + 2,
        Line::Names(names) => names.iter().map(|name| name.chars().count() + 1).sum(),
    };
    let chars = f32::from(u16::try_from(chars).unwrap_or(u16::MAX));
    (chars * 6.).clamp(16., (node_width - 20.).max(16.))
}

/// Paints one far node, as [`Editor::render_node`] draws it near, without its text.
fn paint_far(
    window: &mut Window,
    origin: Point<Pixels>,
    zoom: f32,
    node: &FarNode,
    colors: &FarColors,
) {
    let at =
        |x: f32, y: f32| origin + point(px((node.at[0] + x) * zoom), px((node.at[1] + y) * zoom));
    let size = |w: f32, h: f32| gpui_kit::size(px(w * zoom), px(h * zoom));
    let [w, h] = node.size;
    if node.selected {
        let ring = Bounds::new(at(-4., -4.), size(w + 8., h + 8.));
        window.paint_quad(
            gpui_kit::fill(ring, gpui_kit::transparent_black())
                .corner_radii(px(11. * zoom))
                .border_widths(px(2.))
                .border_color(colors.ring),
        );
    }
    let (border, width) = match node.mark {
        Some(true) => (colors.danger, 2.),
        Some(false) => (colors.warning, 2.),
        None => (colors.line, 1.),
    };
    let frame = Bounds::new(at(0., 0.), size(w, h));
    window.paint_quad(
        gpui_kit::fill(frame, colors.fill)
            .corner_radii(px(8. * zoom))
            .border_widths(px(width))
            .border_color(border),
    );
    // A node that is only its header, such as a trigger, is rounded at the bottom too.
    let only_header = h <= canvas::HEADER + 0.5;
    let bottom = if only_header { px(8. * zoom) } else { px(0.) };
    let header = Bounds::new(at(0., 0.), size(w, canvas::HEADER));
    window.paint_quad(
        gpui_kit::fill(header, node.accent.opacity(HEADER_TINT)).corner_radii(gpui_kit::Corners {
            top_left: px(8. * zoom),
            top_right: px(8. * zoom),
            bottom_left: bottom,
            bottom_right: bottom,
        }),
    );
    if !only_header {
        let line = Bounds::new(at(0., canvas::HEADER), gpui_kit::size(px(w * zoom), px(1.)));
        window.paint_quad(gpui_kit::fill(line, node.accent.opacity(HEADER_LINE)));
    }
    for (ix, bar) in node.bars.iter().enumerate() {
        let row = f32::from(u16::try_from(ix).unwrap_or(u16::MAX));
        let y = canvas::HEADER + canvas::PAD + row * canvas::LINE + (canvas::LINE - 6.) / 2.;
        window.paint_quad(
            gpui_kit::fill(Bounds::new(at(10., y), size(*bar, 6.)), colors.bar)
                .corner_radii(px(3. * zoom)),
        );
    }
    for ([x, y], color, on) in &node.pins {
        let dot = Bounds::new(at(x - 5., y - 5.), size(10., 10.));
        window.paint_quad(
            gpui_kit::fill(dot, if *on { *color } else { colors.fill })
                .corner_radii(px(5. * zoom))
                .border_widths(px((2. * zoom).max(1.)))
                .border_color(*color),
        );
    }
}

/// The smallest and largest zoom (D-215).
/// How strongly a node's header and the line under it take its category's colour (D-230).
const HEADER_TINT: f32 = 0.3;
const HEADER_LINE: f32 = 0.6;
const MIN_ZOOM: f32 = 0.3;
/// Below this zoom, 12 px text is under 6 px: nodes draw bars instead (D-227).
const FAR_ZOOM: f32 = 0.5;
const MAX_ZOOM: f32 = 2.;
/// How much one notch of a mouse wheel zooms (D-218).
const WHEEL_ZOOM: f32 = 1.15;
/// How much the zoom buttons and Ctrl+= and Ctrl+− zoom (D-220).
const BUTTON_ZOOM: f32 = 1.25;
/// The grid's step in graph units, which the arrow keys move nodes by (D-220).
const GRID: f32 = 20.;

/// The graph's extent, `[left, top, right, bottom]` in graph units, or `None` without
/// nodes.
fn bounds(file: &GraphFile, registry: &Registry) -> Option<[f32; 4]> {
    file.graph.nodes.iter().fold(None, |extent, (id, node)| {
        let [left, top] = canvas::position(file, id);
        let (pins, lines) = canvas::shape(node, registry);
        let [width, height] = canvas::size(&pins, lines);
        let (right, bottom) = (left + width, top + height);
        Some(
            extent.map_or([left, top, right, bottom], |[l, t, r, b]: [f32; 4]| {
                [l.min(left), t.min(top), r.max(right), b.max(bottom)]
            }),
        )
    })
}

/// The nodes Problems lists, as the editor marks them: `true` for a problem, which blocks
/// Run, and `false` for a warning only (D-090).
fn marks(registry: &Registry, graph: &Graph) -> BTreeMap<NodeId, bool> {
    let warnings = registry.warnings(graph).into_iter();
    let problems = registry.validate(graph).into_iter();
    let warnings = warnings.filter_map(|warning| Some((warning.node?, false)));
    warnings
        .chain(problems.filter_map(|problem| Some((problem.node?, true))))
        .collect()
}

/// The outputs of a message's buttons and menu options, by pin name, as their labels
/// shortened to fit the node.
fn click_labels(node: &rustbot_core::Node) -> std::collections::BTreeMap<String, String> {
    use rustbot_core::registry::{Button, MenuOption};
    let short = |label: &str| {
        let mut text: String = label.chars().take(18).collect();
        if label.chars().count() > 18 {
            text.push('…');
        }
        text
    };
    let buttons = Button::list(node.props.get("buttons"))
        .into_iter()
        .map(|button| (button.id, short(&button.label)));
    let options = MenuOption::list(node.props.get("menu"))
        .into_iter()
        .map(|option| (option.id, short(&option.label)));
    buttons.chain(options).collect()
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
    use gpui_kit::{
        AppContext as _, Entity, MouseButton, TestAppContext, VisualTestContext, point, px,
    };
    use rustbot_core::{NodeId, PinRef};

    use super::Editor;
    use crate::state::AppState;

    /// The editor alone in a window, on a new project's `/ping` graph: the slash command
    /// `n1` at [80, 120] wired to the reply `n2` at [380, 120].
    fn editor(
        cx: &mut TestAppContext,
    ) -> (Entity<AppState>, &mut VisualTestContext, tempfile::TempDir) {
        let (_, state, cx, dir) = editor_view(cx);
        (state, cx, dir)
    }

    /// [`editor`], with the editor itself.
    fn editor_view(
        cx: &mut TestAppContext,
    ) -> (
        Entity<Editor>,
        Entity<AppState>,
        &mut VisualTestContext,
        tempfile::TempDir,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (editor, cx) = cx.add_window_view(|_, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            state = Some(app.clone());
            Editor::new(app, cx)
        });
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        (editor, state.unwrap(), cx, dir)
    }

    /// Sends `event` to the window, then draws a frame.
    fn send(cx: &mut VisualTestContext, event: impl gpui_kit::InputEvent) {
        cx.update(|window, cx| {
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(event), cx);
            window.render_frame(cx);
        });
    }

    /// Far out, a line's bar is about as long as its text, and stays inside the node
    /// (D-227).
    #[test]
    fn bars_fit_the_node() {
        use crate::summary::Line;
        let text = |text: &str| Line::Text {
            label: None,
            text: text.to_owned(),
        };
        assert!((super::bar_width(&text("Hi"), 200.) - 16.).abs() < f32::EPSILON);
        assert!((super::bar_width(&text("Pong, friend"), 200.) - 72.).abs() < f32::EPSILON);
        assert!((super::bar_width(&text(&"x".repeat(500)), 200.) - 180.).abs() < f32::EPSILON);
    }

    /// Problem marks are kept between frames, and follow a change to the graph.
    #[gpui_kit::test]
    fn marks_follow_a_change(cx: &mut TestAppContext) {
        let (editor, state, cx, _dir) = editor_view(cx);
        let marks = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let app = state.read(cx);
                editor.read(cx).marks(app, &app.open_file().unwrap().graph)
            })
        };
        assert!(marks(cx).is_empty());
        let n2 = rustbot_core::NodeId("n2".to_owned());
        let set = |content: &str, cx: &mut VisualTestContext| {
            let n2 = n2.clone();
            let content = serde_json::Value::from(content);
            state.update(cx, |state, cx| {
                state.edit(true, cx, |file, _| {
                    file.graph
                        .nodes
                        .get_mut(&n2)
                        .unwrap()
                        .props
                        .insert("content".to_owned(), content);
                });
            });
        };
        set("", cx);
        assert_eq!(marks(cx).get(&n2), Some(&true));
        set("Pong!", cx);
        assert!(marks(cx).is_empty());
    }

    /// A wheel notch zooms around the pointer, a touchpad pans, and a pinch zooms (D-218).
    #[gpui_kit::test]
    fn the_wheel_zooms_and_the_touchpad_pans(cx: &mut TestAppContext) {
        use gpui_kit::{PinchEvent, ScrollDelta, ScrollEvent};
        let (editor, _state, cx, _dir) = editor_view(cx);
        let pointer = point(px(500.), px(300.));
        let under = editor.read_with(cx, |editor, _| editor.graph_point(pointer));
        send(
            cx,
            ScrollEvent {
                position: pointer,
                delta: ScrollDelta::Lines(point(0., 1.)),
                ..Default::default()
            },
        );
        editor.read_with(cx, |editor, _| {
            assert!(
                (editor.zoom - super::WHEEL_ZOOM).abs() < 1e-4,
                "{}",
                editor.zoom
            );
            let still = editor.graph_point(pointer);
            assert!((still[0] - under[0]).abs() < 0.01 && (still[1] - under[1]).abs() < 0.01);
        });
        let (zoom, pan) = editor.read_with(cx, |editor, _| (editor.zoom, editor.pan));
        send(
            cx,
            ScrollEvent {
                position: pointer,
                delta: ScrollDelta::Pixels(point(px(0.), px(-30.))),
                ..Default::default()
            },
        );
        editor.read_with(cx, |editor, _| {
            assert!((editor.zoom - zoom).abs() < 1e-6);
            assert_eq!(editor.pan, pan + point(px(0.), px(-30.)));
        });
        send(
            cx,
            PinchEvent {
                position: pointer,
                delta: 0.1,
                ..Default::default()
            },
        );
        editor.read_with(cx, |editor, _| {
            assert!((editor.zoom - zoom * 1.1).abs() < 1e-4);
        });
    }

    /// The middle button pans, and so does the left one while Space is held (D-219).
    #[gpui_kit::test]
    fn the_middle_button_and_space_pan(cx: &mut TestAppContext) {
        use gpui_kit::{
            KeyDownEvent, KeyUpEvent, Keystroke, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
        };
        let (editor, state, cx, _dir) = editor_view(cx);
        let pan = editor.read_with(cx, |editor, _| editor.pan);
        let (from, to) = (point(px(600.), px(400.)), point(px(650.), px(420.)));
        send(
            cx,
            MouseDownEvent {
                button: MouseButton::Middle,
                position: from,
                click_count: 1,
                ..Default::default()
            },
        );
        send(
            cx,
            MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Middle),
                ..Default::default()
            },
        );
        send(
            cx,
            MouseUpEvent {
                button: MouseButton::Middle,
                position: to,
                click_count: 1,
                ..Default::default()
            },
        );
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.pan, pan + point(px(50.), px(20.)));
        });
        // With Space held, dragging the slash command `n1` pans instead of moving it.
        let space = Keystroke::parse("space").unwrap();
        send(
            cx,
            KeyDownEvent {
                keystroke: space.clone(),
                is_held: false,
                prefer_character_input: false,
            },
        );
        let pan = editor.read_with(cx, |editor, _| editor.pan);
        let on_n1 = point(px(150.), px(135.)) + point(px(50.), px(20.));
        cx.update(|window, cx| window.drag(on_n1, on_n1 + point(px(100.), px(100.)), cx));
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.pan, pan + point(px(100.), px(100.)));
        });
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.layout.nodes[&id("n1")], [80., 120.]);
        });
        send(cx, KeyUpEvent { keystroke: space });
        editor.read_with(cx, |editor, _| assert!(!editor.space));
    }

    /// A left press and release at `at`, with Shift if `shift`.
    fn click(cx: &mut VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>, shift: bool) {
        let modifiers = gpui_kit::Modifiers {
            shift,
            ..Default::default()
        };
        send(
            cx,
            gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers,
                click_count: 1,
                first_mouse: false,
            },
        );
        send(
            cx,
            gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers,
                click_count: 1,
            },
        );
        // Shift is let go again, as the window learns it from mouse events.
        send(cx, gpui_kit::ModifiersChangedEvent::default());
    }

    /// Shift+click and a Shift+drag box select several nodes, which move, undo and are
    /// deleted together (D-220).
    #[gpui_kit::test]
    fn several_nodes_are_selected_moved_and_deleted(cx: &mut TestAppContext) {
        let (editor, state, cx, _dir) = editor_view(cx);
        let (on_n1, on_n2) = (point(px(150.), px(135.)), point(px(450.), px(135.)));
        click(cx, on_n1, false);
        click(cx, on_n2, true);
        let selection =
            |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.selection.clone());
        assert_eq!(selection(cx), [id("n1"), id("n2")].into());
        cx.read(|cx| assert_eq!(state.read(cx).selected_node, Some(id("n2"))));
        cx.update(|window, cx| window.drag(on_n1, on_n1 + point(px(100.), px(50.)), cx));
        let at = |node: &str, cx: &mut VisualTestContext| {
            cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id(node)])
        };
        // 120 + 50 snaps to 180, and n2 keeps its place beside n1.
        assert_eq!((at("n1", cx), at("n2", cx)), ([180., 180.], [480., 180.]));
        cx.update(|window, cx| window.press("ctrl-z", cx));
        assert_eq!((at("n1", cx), at("n2", cx)), ([80., 120.], [380., 120.]));
        // A click on empty canvas clears the selection; a box selects both again.
        click(cx, point(px(700.), px(500.)), false);
        assert!(selection(cx).is_empty());
        let shift = gpui_kit::Modifiers {
            shift: true,
            ..Default::default()
        };
        let (from, to) = (point(px(50.), px(100.)), point(px(700.), px(300.)));
        send(
            cx,
            gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: shift,
                click_count: 1,
                first_mouse: false,
            },
        );
        send(
            cx,
            gpui_kit::MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers: shift,
            },
        );
        send(
            cx,
            gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: to,
                modifiers: shift,
                click_count: 1,
            },
        );
        send(cx, gpui_kit::ModifiersChangedEvent::default());
        assert_eq!(selection(cx), [id("n1"), id("n2")].into());
        cx.read(|cx| assert_eq!(state.read(cx).selected_node, None));
        cx.update(|window, cx| window.press("delete", cx));
        cx.read(|cx| assert!(state.read(cx).open_file().unwrap().graph.nodes.is_empty()));
        cx.update(|window, cx| window.press("ctrl-z", cx));
        cx.read(|cx| assert_eq!(state.read(cx).open_file().unwrap().graph.nodes.len(), 2));
    }

    /// Ctrl+A, Ctrl+C and Ctrl+V paste at the pointer, leaving the trigger out, and
    /// Ctrl+D duplicates beside (D-220).
    #[gpui_kit::test]
    fn copy_paste_and_duplicate(cx: &mut TestAppContext) {
        let (editor, state, cx, _dir) = editor_view(cx);
        click(cx, point(px(700.), px(500.)), false);
        cx.update(|window, cx| {
            window.press("ctrl-a", cx);
            window.press("ctrl-c", cx);
        });
        send(
            cx,
            gpui_kit::MouseMoveEvent {
                position: point(px(600.), px(400.)),
                ..Default::default()
            },
        );
        cx.update(|window, cx| window.press("ctrl-v", cx));
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.graph.nodes[&id("n3")].kind, "core.reply");
            assert_eq!(file.layout.nodes[&id("n3")], [600., 400.]);
            assert!(!file.graph.nodes.contains_key(&id("n4")));
        });
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.selection, [id("n3")].into());
        });
        cx.update(|window, cx| window.press("ctrl-d", cx));
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.layout.nodes[&id("n4")], [640., 440.]);
            assert_eq!(state.read(cx).selected_node, Some(id("n4")));
        });
    }

    /// The zoom buttons and Ctrl+=, Ctrl+− and Ctrl+0 zoom around the middle, and the
    /// arrow keys move the selected node or the view (D-220).
    #[gpui_kit::test]
    fn zoom_buttons_shortcuts_and_arrows(cx: &mut TestAppContext) {
        let (editor, state, cx, _dir) = editor_view(cx);
        let zoom = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.zoom);
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        cx.update(|window, cx| window.click("zoom-in", cx));
        assert!(near(zoom(cx), super::BUTTON_ZOOM));
        cx.update(|window, cx| window.click("zoom-reset", cx));
        assert!(near(zoom(cx), 1.));
        click(cx, point(px(150.), px(135.)), false);
        cx.update(|window, cx| window.press("ctrl-=", cx));
        assert!(near(zoom(cx), super::BUTTON_ZOOM));
        cx.update(|window, cx| window.press("ctrl-0", cx));
        assert!(near(zoom(cx), 1.));
        cx.update(|window, cx| window.press("ctrl--", cx));
        assert!(near(zoom(cx), 1. / super::BUTTON_ZOOM));
        cx.update(|window, cx| window.press("ctrl-0", cx));
        // n1 is selected: the arrows move it by a grid step, or five with Shift.
        cx.update(|window, cx| {
            window.press("right", cx);
            window.press("shift-down", cx);
        });
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.layout.nodes[&id("n1")], [100., 220.]);
        });
        click(cx, point(px(700.), px(500.)), false);
        let pan = editor.read_with(cx, |editor, _| editor.pan);
        cx.update(|window, cx| window.press("left", cx));
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.pan, pan + point(px(60.), px(0.)));
        });
    }

    /// A glide eases the zoom from one value to the other in log scale, and keeps the
    /// graph point it slides to under its canvas point (D-220).
    #[test]
    fn a_glide_eases_and_keeps_its_point() {
        let glide = super::Glide {
            start: std::time::Instant::now(),
            zoom: (1., 2.),
            at: ([0., 0.], [100., 50.]),
            on: point(px(300.), px(200.)),
        };
        let (zoom, pan) = glide.at(0.);
        assert!((zoom - 1.).abs() < 1e-6);
        assert_eq!(pan, point(px(300.), px(200.)));
        let (zoom, pan) = glide.at(1.);
        assert!((zoom - 2.).abs() < 1e-5);
        assert_eq!(pan, point(px(100.), px(100.)));
        // Eased out: well past half the way at half the time.
        let (zoom, _) = glide.at(0.5);
        assert!(zoom > 2f32.powf(0.8) && zoom < 2., "{zoom}");
    }

    /// A node held near the canvas's edge scrolls the canvas and moves along, until it is
    /// let go (D-220).
    #[gpui_kit::test]
    fn a_drag_at_the_edge_scrolls(cx: &mut TestAppContext) {
        let (editor, state, cx, _dir) = editor_view(cx);
        let width = cx.update(|window, _| window.viewport_size().width);
        let (on_n1, edge) = (point(px(150.), px(135.)), point(width - px(5.), px(135.)));
        send(
            cx,
            gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position: on_n1,
                click_count: 1,
                ..Default::default()
            },
        );
        send(
            cx,
            gpui_kit::MouseMoveEvent {
                position: edge,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            },
        );
        let (pan, x) = (
            editor.read_with(cx, |editor, _| editor.pan),
            cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")][0]),
        );
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        cx.run_until_parked();
        let scrolled = editor.read_with(cx, |editor, _| editor.pan);
        assert!(scrolled.x < pan.x - px(100.), "{pan:?} {scrolled:?}");
        let moved = cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")][0]);
        assert!(moved > x + 100., "{x} {moved}");
        send(
            cx,
            gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: edge,
                click_count: 1,
                ..Default::default()
            },
        );
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        cx.run_until_parked();
        editor.read_with(cx, |editor, _| assert_eq!(editor.pan, scrolled));
    }

    /// A double click on empty canvas opens the node list there (D-215).
    #[gpui_kit::test]
    fn a_double_click_adds_a_node(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        let at = point(px(700.), px(400.));
        cx.update(|window, cx| {
            for click_count in 1..=2 {
                let down = gpui_kit::MouseDownEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count,
                    first_mouse: false,
                };
                window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
                let up = gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count,
                };
                window.dispatch_event(gpui_kit::InputEvent::to_platform_input(up), cx);
                window.render_frame(cx);
            }
        });
        let reply = super::node_name("core.reply");
        cx.update(|window, cx| window.input(&reply, cx));
        cx.update(|window, cx| window.press("enter", cx));
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.graph.nodes[&id("n3")].kind, "core.reply");
        });
    }

    /// Ctrl+wheel keeps the graph point under the pointer still, and F shows the whole
    /// graph (D-215).
    #[gpui_kit::test]
    fn zoom_and_fit(cx: &mut TestAppContext) {
        let (editor, state, cx, _dir) = editor_view(cx);
        let pointer = point(px(300.), px(200.));
        editor.update(cx, |editor, _| {
            let before = editor.graph_point(pointer);
            editor.zoom_at(1.5, pointer);
            let after = editor.graph_point(pointer);
            assert!((before[0] - after[0]).abs() < 0.01, "{before:?} {after:?}");
            assert!((before[1] - after[1]).abs() < 0.01, "{before:?} {after:?}");
            assert!((editor.zoom - 1.5).abs() < 1e-6);
        });
        cx.update(|window, cx| {
            state.update(cx, |state, cx| {
                state.edit(false, cx, |file, _| {
                    file.layout.nodes.insert(id("n2"), [4000., 3000.]);
                });
            });
            window.render_frame(cx);
            window.drag(point(px(5.), px(5.)), point(px(5.), px(5.)), cx);
            window.press("f", cx);
        });
        editor.update(cx, |editor, cx| {
            let view = editor.view.get();
            let [left, top] = editor.graph_point(view.origin);
            let [right, bottom] =
                editor.graph_point(view.origin + point(view.size.width, view.size.height));
            let state = editor.state.read(cx);
            let [l, t, r, b] = super::bounds(state.open_file().unwrap(), &state.registry).unwrap();
            assert!(left <= l && top <= t && right >= r && bottom >= b);
            assert!(editor.zoom < 1.);
        });
    }

    fn id(id: &str) -> NodeId {
        NodeId(id.to_owned())
    }

    /// A problem marks its node red, a warning yellow, and a problem wins (D-090).
    #[test]
    fn problems_and_warnings_mark_their_nodes() {
        let graph: rustbot_core::Graph = serde_json::from_value(serde_json::json!({
            "schema": 1,
            "nodes": {
                "n1": { "type": "core.slash_command", "props": {
                    "name": "ban", "description": "Bans", "options": [
                        { "name": "cel", "type": "user", "description": "Who" } ] } },
                "n2": { "type": "core.ban", "props": {
                    "user": "option.cel", "delete_messages": "none" } },
                "n3": { "type": "core.kick", "props": { "user": "option.cel", "reason": "{nope}" } }
            },
            "edges": [
                { "from": "n1.then", "to": "n2.run" },
                { "from": "n2.then", "to": "n3.run" }
            ]
        }))
        .unwrap();
        let marks = super::marks(&rustbot_core::Registry::with_core(), &graph);
        // n1 may not reply, n2 has no permission check, n3 has both and a bad variable.
        assert_eq!(
            marks.into_iter().collect::<Vec<_>>(),
            [(id("n1"), false), (id("n2"), false), (id("n3"), true)]
        );
    }

    /// Showing a node from Problems centres it, so a click in the middle hits it (D-090).
    #[gpui_kit::test]
    fn a_shown_node_is_centred(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.show_node(0, Some(id("n1")), cx));
            window.render_frame(cx);
            let size = window.viewport_size();
            let middle = point(size.width / 2., size.height / 2.);
            window.drag(middle, middle, cx);
        });
        cx.read(|cx| assert_eq!(state.read(cx).selected_node, Some(id("n1"))));
        // Without a request, clicking the middle again hits empty canvas only if it moved.
        cx.update(|window, cx| {
            let size = window.viewport_size();
            window.drag(
                point(px(5.), size.height - px(5.)),
                point(px(5.), size.height - px(5.)),
                cx,
            );
        });
        cx.read(|cx| assert_eq!(state.read(cx).selected_node, None));
    }

    #[gpui_kit::test]
    fn a_node_is_dragged(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        cx.update(|window, cx| {
            window.drag(point(px(150.), px(135.)), point(px(250.), px(235.)), cx);
        });
        cx.read(|cx| {
            let state = state.read(cx);
            assert_eq!(
                state.open_file().unwrap().layout.nodes[&id("n1")],
                [180., 220.]
            );
            assert_eq!(state.selected_node, Some(id("n1")));
        });
    }

    /// A dragged node snaps to the grid, unless Alt is held (D-220).
    #[gpui_kit::test]
    fn a_dragged_node_snaps_unless_alt_is_held(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        let at = |cx: &mut VisualTestContext| {
            cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")])
        };
        cx.update(|window, cx| {
            window.drag(point(px(150.), px(135.)), point(px(157.), px(149.)), cx);
        });
        assert_eq!(at(cx), [80., 140.]);
        let alt = gpui_kit::Modifiers {
            alt: true,
            ..Default::default()
        };
        let (from, to) = (point(px(150.), px(155.)), point(px(157.), px(162.)));
        send(
            cx,
            gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: alt,
                click_count: 1,
                first_mouse: false,
            },
        );
        send(
            cx,
            gpui_kit::MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers: alt,
            },
        );
        send(
            cx,
            gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: to,
                modifiers: alt,
                click_count: 1,
            },
        );
        assert_eq!(at(cx), [87., 147.]);
    }

    /// A wire pulled from the reply's `then` and dropped on empty canvas lists the nodes
    /// that fit; typing narrows the list, and Enter adds the first and wires it.
    #[gpui_kit::test]
    fn a_dropped_wire_adds_a_wired_node(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        let then = point(
            px(380. + crate::canvas::WIDTH),
            px(120. + crate::canvas::HEADER / 2.),
        );
        cx.update(|window, cx| window.drag(then, point(px(700.), px(400.)), cx));
        let reply = super::node_name("core.reply");
        cx.update(|window, cx| window.input(&reply, cx));
        cx.update(|window, cx| window.press("enter", cx));
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.graph.nodes[&id("n3")].kind, "core.reply");
            let from = PinRef {
                node: id("n2"),
                pin: "then".to_owned(),
            };
            let to = PinRef {
                node: id("n3"),
                pin: "run".to_owned(),
            };
            assert!(
                file.graph
                    .edges
                    .iter()
                    .any(|edge| edge.from == from && edge.to == to)
            );
        });
    }

    #[gpui_kit::test]
    fn delete_then_undo_and_redo(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        let reply = point(px(450.), px(135.));
        cx.update(|window, cx| {
            window.pointer_down(reply, MouseButton::Left, cx);
            window.pointer_up(reply, MouseButton::Left, cx);
            window.press("delete", cx);
        });
        let count = |cx: &mut VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap().clone();
                (file.graph.nodes.len(), file.graph.edges.len())
            })
        };
        assert_eq!(count(cx), (1, 0));
        cx.update(|window, cx| window.press("ctrl-z", cx));
        assert_eq!(count(cx), (2, 1));
        cx.update(|window, cx| window.press("ctrl-shift-z", cx));
        assert_eq!(count(cx), (1, 0));
    }

    /// A right-click opens the full list; typing filters it.
    #[gpui_kit::test]
    fn a_right_click_lists_and_searches_nodes(cx: &mut TestAppContext) {
        let (state, cx, _dir) = editor(cx);
        let at = point(px(600.), px(450.));
        cx.update(|window, cx| {
            window.pointer_down(at, MouseButton::Right, cx);
            window.pointer_up(at, MouseButton::Right, cx);
            window.render_frame(cx);
        });
        // Triggers are not offered: a graph has its own (D-091).
        cx.update(|window, cx| window.input("compare", cx));
        cx.update(|window, cx| window.press("enter", cx));
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            assert_eq!(file.graph.nodes[&id("n3")].kind, "core.compare");
            assert_eq!(file.graph.edges.len(), 1);
        });
    }
}
