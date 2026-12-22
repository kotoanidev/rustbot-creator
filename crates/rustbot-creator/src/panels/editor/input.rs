//! The mouse and the keyboard on the canvas: selecting, moving, wiring and copying nodes
//! (D-218–D-220).

use std::collections::BTreeSet;
use std::time::Duration;

use gpui_kit::{
    Context, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource, Window, point, px,
};
use rustbot_core::{NodeId, PinRef};

use crate::canvas::{self, Hit};

use super::view::{BUTTON_ZOOM, GRID, WHEEL_ZOOM, snap};
use super::wire::Pull;
use super::{Copied, Editor, opened};

pub(super) enum Drag {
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
    /// A wire being pulled from `start`; `to` is the pointer in graph coordinates, and
    /// `target` the pin it would join there (C-083).
    Wire {
        pull: Pull,
        start: [f32; 2],
        to: [f32; 2],
        moved: bool,
        target: Option<PinRef>,
    },
}

/// How far the pointer goes, in pixels, before a pressed node or wire moves: a hand is
/// never quite still in a click.
const DRAG_START: f32 = 4.;

impl Editor {
    pub(super) fn hit(&self, at: [f32; 2], cx: &Context<'_, Self>) -> Option<Hit> {
        let state = self.state.read(cx);
        Some(canvas::hit(state.open_file()?, &state.registry, at))
    }

    /// Selects `nodes`; `primary` is the one Properties shows (D-220).
    fn select(
        &mut self,
        nodes: BTreeSet<NodeId>,
        primary: Option<NodeId>,
        cx: &mut Context<'_, Self>,
    ) {
        self.selection = nodes;
        self.wire = None;
        let seen = &mut self.seen;
        self.state.update(cx, |state, cx| {
            state.selected_node = primary;
            state.bot_selected = false;
            *seen = (opened(state), state.selected_node.clone());
            cx.notify();
        });
    }

    pub(super) fn select_one(&mut self, node: Option<NodeId>, cx: &mut Context<'_, Self>) {
        self.select(node.iter().cloned().collect(), node, cx);
    }

    /// The selected nodes, with the one Properties shows.
    pub(super) fn selected(&self, cx: &Context<'_, Self>) -> BTreeSet<NodeId> {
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

    /// The selected nodes as they are copied: without triggers (D-220).
    fn fragment(&self, cx: &Context<'_, Self>) -> Option<canvas::Fragment> {
        let state = self.state.read(cx);
        let fragment = canvas::copy(state.open_file()?, &state.registry, &self.selected(cx));
        (!fragment.is_empty()).then_some(fragment)
    }

    /// Copies the selected nodes for Ctrl+V (D-220).
    pub(super) fn copy(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(fragment) = self.fragment(cx) {
            cx.set_global(Copied(fragment));
        }
    }

    /// Copies the selected nodes and removes what was copied, so not a trigger.
    pub(super) fn cut(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(fragment) = self.fragment(cx) {
            let copied = fragment.ids();
            cx.set_global(Copied(fragment));
            self.remove(&copied, cx);
        }
    }

    /// Adds what was copied at `at`, or by the place it was copied from.
    pub(super) fn paste_copied(&mut self, at: Option<[f32; 2]>, cx: &mut Context<'_, Self>) {
        if let Some(Copied(fragment)) = cx.try_global::<Copied>() {
            let fragment = fragment.clone();
            self.paste(&fragment, at, cx);
        }
    }

    pub(super) fn duplicate(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(fragment) = self.fragment(cx) {
            self.paste(&fragment, None, cx);
        }
    }

    pub(super) fn remove_selected(&mut self, cx: &mut Context<'_, Self>) {
        self.remove(&self.selected(cx), cx);
    }

    /// Takes out the wires of the selected nodes, as one step of undo.
    pub(super) fn unwire(&mut self, cx: &mut Context<'_, Self>) {
        let nodes = self.selected(cx);
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| canvas::unwire(file, &nodes));
        });
    }

    /// Removes `nodes` with their wires, as one step of undo.
    fn remove(&mut self, nodes: &BTreeSet<NodeId>, cx: &mut Context<'_, Self>) {
        if nodes.is_empty() {
            return;
        }
        self.select_one(None, cx);
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| {
                for node in nodes {
                    canvas::remove_node(file, node);
                }
            });
        });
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

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus.focus(window, cx);
        self.picker = None;
        self.menu = None;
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
        self.shift = event.modifiers.shift;
        let spot = self.spot(at, cx);
        match self.hit(at, cx) {
            Some(Hit::Node(id)) => self.press_node(id, at, self.shift, cx),
            // With Shift, a box may start on a wire.
            _ if let Some(spot) = spot.filter(|spot| !self.shift || spot.pin().is_some()) => {
                self.press_wire(spot, at, event.position, cx);
            }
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

    pub(super) fn mouse_move(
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
        self.shift = event.modifiers.shift;
        if matches!(self.drag, Drag::None) {
            return self.hover_at(event.position, cx);
        }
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
                if !*moved && delta[0].hypot(delta[1]) * self.zoom < DRAG_START {
                    return;
                }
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
            Drag::Wire {
                pull,
                start,
                to,
                moved,
                ..
            } => {
                *to = at;
                *moved |= (at[0] - start[0]).hypot(at[1] - start[1]) * self.zoom >= DRAG_START;
                let pull = moved.then(|| pull.clone());
                let found = pull.and_then(|pull| self.target(&pull, at, cx));
                if let Drag::Wire { target, .. } = &mut self.drag {
                    *target = found;
                }
            }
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
            Drag::Nodes { moved: true, .. } | Drag::Wire { .. } | Drag::Box { .. }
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

    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let on_empty = matches!(self.drag, Drag::Pan { .. }) && !self.space;
        self.shift = event.modifiers.shift;
        self.finish_drag(event.position, window, cx);
        // A double click on empty canvas adds a node there (D-215). On release, as the
        // press moves the focus to the canvas.
        if on_empty && event.click_count >= 2 && event.button == MouseButton::Left {
            let at = self.graph_point(event.position);
            self.open_picker(at, None, window, cx);
        }
    }

    /// Ends a drag.
    fn finish_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(self.drag, Drag::Wire { .. }) {
            self.drag_to(position, cx);
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Wire {
                pull, moved: true, ..
            } => self.drop_wire(pull, self.graph_point(position), window, cx),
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

    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if key == "escape" {
            self.picker = None;
            self.drag = Drag::None;
            self.wire = None;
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
            "delete" | "backspace" => match self.wire.take() {
                Some(wire) => self.remove_wire(&wire, cx),
                None => self.remove_selected(cx),
            },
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
            "x" if modifiers.control => self.cut(cx),
            "v" if modifiers.control => {
                // At the pointer when it is over the canvas.
                let at = self
                    .pointer
                    .filter(|pointer| self.view.get().contains(pointer))
                    .map(|pointer| self.graph_point(pointer));
                self.paste_copied(at, cx);
            }
            "d" if modifiers.control => self.duplicate(cx),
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
            "left" => self.arrow([-1., 0.], event, cx),
            "right" => self.arrow([1., 0.], event, cx),
            "up" => self.arrow([0., -1.], event, cx),
            "down" => self.arrow([0., 1.], event, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn key_up(
        &mut self,
        event: &KeyUpEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if event.keystroke.key == "space" {
            self.space = false;
            cx.notify();
        }
    }

    /// A mouse wheel zooms around the pointer. A touchpad or a touchscreen pans, and zooms
    /// with Ctrl (D-218).
    pub(super) fn scroll(
        &mut self,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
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

    /// The arrow keys move the selected nodes by a grid step, or with nothing selected the
    /// view; Shift moves five times as far (D-220). A key held down is one step of undo, as
    /// a drag is.
    fn arrow(&mut self, [x, y]: [f32; 2], event: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        let step = if event.keystroke.modifiers.shift {
            5.
        } else {
            1.
        };
        let nodes = self.selected(cx);
        if nodes.is_empty() {
            self.pan -= point(px(x * step * 60.), px(y * step * 60.));
            return cx.notify();
        }
        let (dx, dy) = (x * step * GRID, y * step * GRID);
        self.state.update(cx, |state, cx| {
            state.edit(!event.is_held, cx, |file, _| {
                for node in &nodes {
                    let [left, top] = canvas::position(file, node);
                    file.layout
                        .nodes
                        .insert(node.clone(), [left + dx, top + dy]);
                }
            });
        });
    }
}

/// The one node of `nodes`, if there is exactly one.
pub(super) fn single(nodes: &BTreeSet<NodeId>) -> Option<NodeId> {
    (nodes.len() == 1).then(|| nodes.first().cloned()).flatten()
}
