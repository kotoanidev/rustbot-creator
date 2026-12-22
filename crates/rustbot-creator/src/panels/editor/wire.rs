//! Pulling wires (C-083). A wire pulled out of a pin that has one switches it to where it
//! is dropped, anywhere on a node; Shift keeps the old one too. A wire is also taken by
//! either end, and a click selects it.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{Context, Div, ParentElement as _, Pixels, Point, Styled as _, Window, div, px};
use rustbot_core::registry::{Direction, Pin};
use rustbot_core::{Edge, NodeId, PinRef};

use crate::canvas::{self, Hit};
use crate::i18n::t;
use crate::ui::SMALL;

use super::Editor;
use super::input::Drag;

/// How far, in pixels on screen, a pin is still taken beside its node, a wire is, and a
/// wire's end is from its pin; and how far from a pin a wire still joins it.
const PIN: f32 = 12.;
const WIRE: f32 = 9.;
const GRIP: f32 = 40.;
const JOIN: f32 = 20.;

/// A wire being pulled, or waiting for its node to be picked from the list.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pull {
    /// The end that stays.
    pub(super) from: PinRef,
    pub(super) pin: Pin,
    /// The wire whose other end is moved. It stays until the end is dropped.
    held: Option<Edge>,
    /// The end was taken off its pin, so on empty canvas the wire is gone. A wire pulled out
    /// of a pin asks there for a node to add.
    loose: bool,
}

impl Pull {
    /// The wire that goes when the end is dropped; with Shift, `keep`, none does.
    pub(super) fn replaced(&self, keep: bool) -> Option<&Edge> {
        self.held.as_ref().filter(|_| !keep)
    }
}

/// What of a wire is under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Spot {
    Pin(PinRef, Pin),
    /// A wire near its input (`In`) or its output.
    End(Edge, Direction),
    Wire(Edge),
}

impl Spot {
    pub(super) fn wire(&self) -> Option<&Edge> {
        match self {
            Self::Pin(..) => None,
            Self::End(edge, _) | Self::Wire(edge) => Some(edge),
        }
    }

    /// The pin a press here takes a wire from.
    pub(super) fn pin(&self) -> Option<&PinRef> {
        match self {
            Self::Pin(pin, _) => Some(pin),
            Self::End(edge, Direction::In) => Some(&edge.to),
            Self::End(edge, Direction::Out) => Some(&edge.from),
            Self::Wire(_) => None,
        }
    }
}

impl Editor {
    /// The pin or the wire at `at`. Pins and wires beside nodes are taken from as far as on
    /// screen, however small the graph is drawn.
    pub(super) fn spot(&self, at: [f32; 2], cx: &Context<'_, Self>) -> Option<Spot> {
        let state = self.state.read(cx);
        let file = state.open_file()?;
        let registry = &state.registry;
        match canvas::hit(file, registry, at) {
            Hit::Pin(at, pin) => return Some(Spot::Pin(at, pin)),
            Hit::Node(_) => return None,
            Hit::Empty => {}
        }
        if let Some((at, pin)) = canvas::near_pin(file, registry, at, PIN / self.zoom, |_, _| true)
        {
            return Some(Spot::Pin(at, pin));
        }
        let (reach, grip) = (WIRE / self.zoom, GRIP / self.zoom);
        let (edge, end) = canvas::near_wire(file, registry, at, reach, grip)?;
        Some(match end {
            Some(end) => Spot::End(edge, end),
            None => Spot::Wire(edge),
        })
    }

    /// Lights up what a press at `position` would take.
    pub(super) fn hover_at(&mut self, position: Point<Pixels>, cx: &mut Context<'_, Self>) {
        let free = self.picker.is_none() && self.menu.is_none() && !self.space;
        let spot = free.then(|| self.spot(self.graph_point(position), cx));
        self.hover(spot.flatten(), cx);
    }

    pub(super) fn hover(&mut self, spot: Option<Spot>, cx: &mut Context<'_, Self>) {
        if self.hover != spot {
            self.hover = spot;
            cx.notify();
        }
    }

    /// A press on a pin or a wire's end pulls a wire, and one on a wire selects it.
    pub(super) fn press_wire(
        &mut self,
        spot: Spot,
        at: [f32; 2],
        position: Point<Pixels>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(wire) = spot.wire() {
            self.select_wire(wire.clone(), cx);
        }
        let pull = match spot {
            Spot::Pin(from, pin) => Some(self.pull_from(from, pin, cx)),
            Spot::End(edge, end) => self.take_end(edge, end, cx),
            Spot::Wire(_) => None,
        };
        self.drag = match pull {
            Some(pull) => Drag::Wire {
                pull,
                start: at,
                to: at,
                moved: false,
                target: None,
            },
            // The view is still dragged by a wire, as by the canvas around it.
            None => Drag::Pan { last: position },
        };
    }

    /// The wire pulled out of a pin: an output with one switches it to another node, and an
    /// input gives up the end of its newest.
    fn pull_from(&self, from: PinRef, pin: Pin, cx: &Context<'_, Self>) -> Pull {
        let file = self.state.read(cx).open_file();
        let mut wires: Vec<Edge> = file.map_or_else(Vec::new, |file| {
            canvas::wires_at(file, &from).cloned().collect()
        });
        let newest = wires.pop();
        if pin.direction == Direction::In
            && let Some(edge) = newest.clone()
            && let Some(pull) = self.take_end(edge, Direction::In, cx)
        {
            return pull;
        }
        // Which of several wires to switch is not known, so one more is added.
        let held = newest.filter(|_| pin.direction == Direction::Out && wires.is_empty());
        Pull {
            from,
            pin,
            held,
            loose: false,
        }
    }

    /// The wire `edge` with its `end` taken off.
    fn take_end(&self, edge: Edge, end: Direction, cx: &Context<'_, Self>) -> Option<Pull> {
        let state = self.state.read(cx);
        let from = match end {
            Direction::In => edge.from.clone(),
            Direction::Out => edge.to.clone(),
        };
        let pin = canvas::pin(state.open_file()?, &state.registry, &from)?;
        Some(Pull {
            from,
            pin,
            held: Some(edge),
            loose: true,
        })
    }

    /// The pin that `pull` joins when it is dropped at `at`: on a node or close to it, the
    /// nearest one that fits.
    pub(super) fn target(
        &self,
        pull: &Pull,
        at: [f32; 2],
        cx: &Context<'_, Self>,
    ) -> Option<PinRef> {
        let state = self.state.read(cx);
        let file = state.open_file()?;
        let over = match canvas::hit(file, &state.registry, at) {
            Hit::Pin(pin, _) => Some(pin.node),
            Hit::Node(node) => Some(node),
            Hit::Empty => None,
        };
        let reach = if over.is_some() {
            f32::INFINITY
        } else {
            JOIN / self.zoom
        };
        let fits = |id: &NodeId, pin: &Pin| {
            over.as_ref().is_none_or(|over| over == id)
                && *id != pull.from.node
                && canvas::fits(&pull.pin, pin)
        };
        let (pin, _) = canvas::near_pin(file, &state.registry, at, reach, fits)?;
        Some(pin)
    }

    /// Drops the end of `pull` at `at`: on a node it joins there, and on empty canvas it
    /// asks for a node to add, or goes when its end was taken off a pin.
    pub(super) fn drop_wire(
        &mut self,
        pull: Pull,
        at: [f32; 2],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.hover = None;
        let held = pull.replaced(self.shift).cloned();
        let state = self.state.read(cx);
        let Some(file) = state.open_file() else {
            return;
        };
        if let Some(to) = self.target(&pull, at, cx) {
            let wire = canvas::wire((&pull.from, &pull.pin), &to);
            // Back where it was, or where there is one already.
            let same = held.as_ref().is_none_or(|held| *held == wire);
            if same && file.graph.edges.contains(&wire) {
                return;
            }
            self.wire = None;
            self.state.update(cx, |state, cx| {
                state.edit(true, cx, |file, _| {
                    if let Some(held) = &held {
                        canvas::disconnect(file, held);
                    }
                    canvas::connect(file, (&pull.from, &pull.pin), &to);
                });
            });
            return;
        }
        let empty = canvas::hit(file, &state.registry, at) == Hit::Empty;
        let left = canvas::pin_position(file, &state.registry, &pull.from)
            .is_none_or(|[x, y]| (at[0] - x).hypot(at[1] - y) * self.zoom > JOIN);
        if !empty || !left {
            return;
        }
        match held {
            Some(held) if pull.loose => self.remove_wire(&held, cx),
            held => self.open_picker(at, Some(Pull { held, ..pull }), window, cx),
        }
    }

    /// Selects a wire, and no node.
    pub(super) fn select_wire(&mut self, wire: Edge, cx: &mut Context<'_, Self>) {
        self.select_one(None, cx);
        self.wire = Some(wire);
    }

    pub(super) fn remove_wire(&mut self, wire: &Edge, cx: &mut Context<'_, Self>) {
        self.wire = None;
        self.hover = None;
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| canvas::disconnect(file, wire));
        });
    }

    /// The wire being pulled, once the pointer has moved.
    pub(super) fn pulled(&self) -> Option<(&Pull, [f32; 2], Option<&PinRef>)> {
        match &self.drag {
            Drag::Wire {
                pull,
                to,
                moved: true,
                target,
                ..
            } => Some((pull, *to, target.as_ref())),
            _ => None,
        }
    }

    /// The pin that stands out: the one a pulled wire would join, or a press would take.
    pub(super) fn lit(&self) -> Option<&PinRef> {
        match self.pulled() {
            Some((_, _, target)) => target,
            None => self.hover.as_ref()?.pin(),
        }
    }

    /// What can be done with the wire being pulled, or the selected one, in the canvas's
    /// corner.
    pub(super) fn render_wire_hint(&self, cx: &Context<'_, Self>) -> Option<Div> {
        let text = match self.pulled() {
            Some((pull, ..)) if pull.held.is_none() => "wire-hint-new",
            Some(_) if self.shift => "wire-hint-keep",
            Some((pull, ..)) if pull.loose => "wire-hint-loose",
            Some(_) => "wire-hint-switch",
            None if self.wire.is_some() => "wire-hint-selected",
            None => return None,
        };
        let theme = cx.theme();
        let hint = div()
            .px(px(10.))
            .py(px(6.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_sm()
            .text_size(SMALL)
            .text_color(theme.muted_foreground)
            .child(t(text));
        // Beside the zoom.
        let row = div().absolute().bottom(px(12.)).left(px(12.));
        Some(row.right(px(164.)).flex().items_end().child(hint))
    }
}
