//! Drawing the canvas: its grid, the wires, and the nodes, near and far (D-222, D-227).

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::v_flex;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Bounds, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, PathBuilder, Pixels, Point, Styled, Window, canvas, div,
    point, px,
};
use rustbot_core::registry::{DataType, Direction, Pin, PinKind};
use rustbot_core::template::Segment;
use rustbot_core::{Graph, GraphFile, NodeId, Registry};

use crate::canvas;
use crate::i18n::{t, t_or};
use crate::state::AppState;
use crate::summary::Line;

use super::input::Drag;
use super::view::{BUTTON_ZOOM, GRID};
use super::wire::Spot;
use super::{Editor, category_color, node_title};

/// What [`marks`] found, and what it depends on: the graph, and the registry, which comes
/// from the plugins and the memory (D-038).
pub(super) struct Marked {
    graph: Graph,
    memory: Vec<rustbot_core::MemoryVar>,
    plugins: std::sync::Arc<crate::plugins::Plugins>,
    marks: BTreeMap<NodeId, bool>,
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
    pins: Vec<FarPin>,
}

/// A pin of a [`FarNode`]: where it is in the node.
struct FarPin {
    at: [f32; 2],
    color: Hsla,
    wired: bool,
    lit: bool,
}

/// How wide a pin is, and one that stands out (C-083).
const PIN: f32 = 10.;
const LIT_PIN: f32 = 16.;

struct FarColors {
    fill: Hsla,
    line: Hsla,
    bar: Hsla,
    ring: Hsla,
    danger: Hsla,
    warning: Hsla,
}

/// How strongly a node's header and the line under it take its category's colour (D-230).
const HEADER_TINT: f32 = 0.3;
const HEADER_LINE: f32 = 0.6;

/// Below this zoom, 12 px text is under 6 px: nodes draw bars instead (D-227).
const FAR_ZOOM: f32 = 0.5;

impl Editor {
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
        let selected = self.has_ring(id, cx);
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

    /// Whether node `id` is selected, or is the one a pulled wire would join (C-083).
    fn has_ring(&self, id: &NodeId, cx: &Context<'_, Self>) -> bool {
        let target = self.pulled().and_then(|(_, _, target)| target);
        self.selection.contains(id)
            || self.state.read(cx).selected_node.as_ref() == Some(id)
            || target.is_some_and(|pin| pin.node == *id)
    }

    fn is_lit(&self, id: &NodeId, pin: &Pin) -> bool {
        self.lit()
            .is_some_and(|lit| lit.node == *id && lit.pin == pin.name)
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
                let lit = self.is_lit(id, pin);
                let (color, size) = if lit {
                    (theme.ring, LIT_PIN)
                } else {
                    (pin_color(pin.kind, cx), PIN)
                };
                let on = lit || wired.contains(&(id, pin.name.as_str()));
                let dot = div()
                    .absolute()
                    .left(self.scaled(pin_x - size / 2.))
                    .top(self.scaled(pin_y - size / 2.))
                    .size(self.scaled(size))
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
    pub(super) fn render_wires(
        &self,
        file: &GraphFile,
        registry: &Registry,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        // A wire whose end is held is drawn to the pointer.
        let pulled = self.pulled();
        let held = pulled.and_then(|(pull, ..)| pull.replaced(self.shift));
        let hovered = match self.drag {
            Drag::None => self.hover.as_ref().and_then(Spot::wire),
            _ => None,
        };
        let mut wires: Vec<([f32; 2], [f32; 2], Hsla, f32)> = file
            .graph
            .edges
            .iter()
            .filter(|edge| Some(*edge) != held)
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
                let chosen = self.wire.as_ref() == Some(edge);
                let color = if hot || chosen || hovered == Some(edge) {
                    cx.theme().ring
                } else {
                    pin_color(kind, cx).opacity(0.6)
                };
                Some((from, to, color, if chosen { 4. } else { 2. }))
            })
            .collect();
        if let Some((pull, to, target)) = pulled
            && let Some(start) = canvas::pin_position(file, registry, &pull.from)
        {
            // It snaps to the pin it would join.
            let to = target
                .and_then(|pin| canvas::pin_position(file, registry, pin))
                .unwrap_or(to);
            let (a, b) = if pull.pin.direction == Direction::Out {
                (start, to)
            } else {
                (to, start)
            };
            wires.push((a, b, cx.theme().ring, 2.));
        }
        let visible = self.visible();
        wires.retain(|(a, b, ..)| {
            let Some(visible) = visible else {
                return false;
            };
            let bend = canvas::bend(*a, *b);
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
                // One path per look: the GPU rasterizes each path on its own, so dozens of
                // single-wire paths cost more than the rest of the frame.
                let mut paths: Vec<((Hsla, Pixels), PathBuilder)> = Vec::new();
                for (a, b, color, width) in wires {
                    let bend = px(canvas::bend(a, b) * zoom);
                    let a = bounds.origin + pan + point(px(a[0] * zoom), px(a[1] * zoom));
                    let b = bounds.origin + pan + point(px(b[0] * zoom), px(b[1] * zoom));
                    let look = (color, px((width * zoom).max(width / 2.)));
                    let ix = paths
                        .iter()
                        .position(|(other, _)| *other == look)
                        .unwrap_or_else(|| {
                            paths.push((look, PathBuilder::stroke(look.1)));
                            paths.len() - 1
                        });
                    let path = &mut paths[ix].1;
                    path.move_to(a);
                    path.cubic_bezier_to(b, point(a.x + bend, a.y), point(b.x - bend, b.y));
                }
                for ((color, _), path) in paths {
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
    pub(super) fn render_corner(cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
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
    pub(super) fn render_zoom(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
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

    /// [`marks`] for the open graph. Checking 500 nodes takes about 5 ms, too long for
    /// every frame, while comparing the graph with the one last checked takes far less.
    pub(super) fn marks(&self, state: &AppState, graph: &Graph) -> BTreeMap<NodeId, bool> {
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
                    pins.push(FarPin {
                        at: place,
                        color: pin_color(pin.kind, cx),
                        wired: wired.contains(&(id, pin.name.as_str())),
                        lit: self.is_lit(id, pin),
                    });
                }
            }
            nodes.push(FarNode {
                at,
                size,
                accent,
                mark: marks.get(id).copied(),
                selected: self.has_ring(id, cx),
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

    /// The nodes on screen, marked with their problems and warnings.
    pub(super) fn render_nodes(&self, cx: &Context<'_, Self>) -> Vec<gpui_kit::AnyElement> {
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
    pub(super) fn render_box(
        &self,
        a: [f32; 2],
        b: [f32; 2],
        cx: &Context<'_, Self>,
    ) -> gpui_kit::Div {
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
}

/// The nodes Problems lists, as the editor marks them: `true` for a problem, which blocks
/// Run, and `false` for a warning only (D-090).
pub(super) fn marks(registry: &Registry, graph: &Graph) -> BTreeMap<NodeId, bool> {
    let warnings = registry.warnings(graph).into_iter();
    let problems = registry.validate(graph).into_iter();
    let warnings = warnings.filter_map(|warning| Some((warning.node?, false)));
    warnings
        .chain(problems.filter_map(|problem| Some((problem.node?, true))))
        .collect()
}

/// How long a line's bar is far out: about as long as its text, within the node (D-227).
pub(super) fn bar_width(line: &Line, node_width: f32) -> f32 {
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
    for pin in &node.pins {
        let (color, wide) = if pin.lit {
            (colors.ring, LIT_PIN)
        } else {
            (pin.color, PIN)
        };
        let corner = at(pin.at[0] - wide / 2., pin.at[1] - wide / 2.);
        let filled = pin.wired || pin.lit;
        window.paint_quad(
            gpui_kit::fill(
                Bounds::new(corner, size(wide, wide)),
                if filled { color } else { colors.fill },
            )
            .corner_radii(px(wide / 2. * zoom))
            .border_widths(px((2. * zoom).max(1.)))
            .border_color(color),
        );
    }
}

/// The dot grid under the wires, moving with the view (D-220). Zoomed out, every second
/// or fourth dot is left out, so dots stay at least `MIN_DOTS` apart.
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
