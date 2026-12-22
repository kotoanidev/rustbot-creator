//! The graph canvas's geometry and edits, without the UI: where nodes and pins are, what
//! is under the pointer, and adding, removing and wiring nodes. Positions are graph
//! coordinates in pixels, `[x, y]`, as in the layout file (D-048).

use std::collections::{BTreeMap, BTreeSet};

use rustbot_core::registry::{Category, Direction, NodeType, Pin, PinKind};
use rustbot_core::{Edge, GraphFile, Node, NodeId, PinRef, Registry};

/// A node's width.
pub(crate) const WIDTH: f32 = 190.;
/// The height of a node's title, where its "run" and a lone output sit (D-224).
pub(crate) const HEADER: f32 = 30.;
/// The height of a line of what a node does (D-224).
pub(crate) const LINE: f32 = 16.;
/// The height of a row of named pins.
pub(crate) const ROW: f32 = 20.;
/// The space above and below a node's lines and rows.
pub(crate) const PAD: f32 = 6.;
/// How far from a pin's centre a click still hits it.
const PIN_REACH: f32 = 9.;

/// Where `id` is drawn: its layout position, or a column for nodes without one.
pub(crate) fn position(file: &GraphFile, id: &NodeId) -> [f32; 2] {
    file.layout.nodes.get(id).copied().unwrap_or_else(|| {
        let index = file
            .graph
            .nodes
            .keys()
            .position(|other| other == id)
            .unwrap_or(0);
        [
            40.,
            40. + 120. * f32::from(u16::try_from(index).unwrap_or(u16::MAX)),
        ]
    })
}

fn side(pins: &[Pin], direction: Direction) -> impl Iterator<Item = &Pin> {
    pins.iter().filter(move |pin| pin.direction == direction)
}

fn n(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// A node's pins as [`Registry::pins`] gives them, and how many lines of what it does it
/// shows (D-224).
pub(crate) fn shape(node: &Node, registry: &Registry) -> (Vec<Pin>, usize) {
    let lines = registry
        .get(&node.kind)
        .map_or(0, |kind| crate::summary::count(node, kind));
    (registry.pins(node), lines)
}

/// Whether `pin` sits in the node's title, unnamed: the first flow input, and a flow
/// output that is the only output. The others are named, in rows under the lines.
pub(crate) fn in_title(pins: &[Pin], pin: &Pin) -> bool {
    match pin.direction {
        Direction::In => side(pins, Direction::In)
            .find(|p| p.kind == PinKind::Flow)
            .is_some_and(|first| first.name == pin.name),
        Direction::Out => pin.kind == PinKind::Flow && side(pins, Direction::Out).count() == 1,
    }
}

/// A node's size: its title over its lines and its rows of named pins.
pub(crate) fn size(pins: &[Pin], lines: usize) -> [f32; 2] {
    let named = |direction| {
        side(pins, direction)
            .filter(|pin| !in_title(pins, pin))
            .count()
    };
    let rows = named(Direction::In).max(named(Direction::Out));
    let body = if lines + rows == 0 {
        0.
    } else {
        PAD * 2. + LINE * n(lines) + ROW * n(rows)
    };
    [WIDTH, HEADER + body]
}

/// The pins on one side of a node, with their centres relative to the node.
pub(crate) fn pins(pins: &[Pin], direction: Direction, lines: usize) -> Vec<(&Pin, [f32; 2])> {
    let x = if direction == Direction::In {
        0.
    } else {
        WIDTH
    };
    let top = HEADER + PAD + LINE * n(lines);
    let mut row = 0;
    side(pins, direction)
        .map(|pin| {
            let y = if in_title(pins, pin) {
                HEADER / 2.
            } else {
                row += 1;
                top + ROW * (n(row) - 0.5)
            };
            (pin, [x, y])
        })
        .collect()
}

/// The centre of a pin in graph coordinates.
pub(crate) fn pin_position(
    file: &GraphFile,
    registry: &Registry,
    pin: &PinRef,
) -> Option<[f32; 2]> {
    let node = file.graph.nodes.get(&pin.node)?;
    let at = position(file, &pin.node);
    let (all, lines) = shape(node, registry);
    [Direction::In, Direction::Out]
        .into_iter()
        .flat_map(|direction| pins(&all, direction, lines))
        .find(|(p, _)| p.name == pin.pin)
        .map(|(_, offset)| [at[0] + offset[0], at[1] + offset[1]])
}

/// What is under a point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Hit {
    /// A pin, which starts a wire.
    Pin(PinRef, Pin),
    /// A node's body, which selects and moves it.
    Node(NodeId),
    /// Empty canvas.
    Empty,
}

/// What is under `point`. Later nodes are drawn on top, so they win.
pub(crate) fn hit(file: &GraphFile, registry: &Registry, point: [f32; 2]) -> Hit {
    for (id, node) in file.graph.nodes.iter().rev() {
        let at = position(file, id);
        if !beside(at, point, PIN_REACH) {
            continue;
        }
        let (all, lines) = shape(node, registry);
        for direction in [Direction::In, Direction::Out] {
            for (pin, offset) in pins(&all, direction, lines) {
                let dx = point[0] - (at[0] + offset[0]);
                let dy = point[1] - (at[1] + offset[1]);
                if dx * dx + dy * dy <= PIN_REACH * PIN_REACH {
                    let at = PinRef {
                        node: id.clone(),
                        pin: pin.name.clone(),
                    };
                    return Hit::Pin(at, pin.clone());
                }
            }
        }
        let [w, h] = size(&all, lines);
        if (at[0]..=at[0] + w).contains(&point[0]) && (at[1]..=at[1] + h).contains(&point[1]) {
            return Hit::Node(id.clone());
        }
    }
    Hit::Empty
}

/// Whether a node at `at` may be within `reach` of `point`, by what is known before its
/// height: the pointer asks at every move, and a graph may have hundreds of nodes.
fn beside(at: [f32; 2], point: [f32; 2], reach: f32) -> bool {
    (at[0] - reach..=at[0] + WIDTH + reach).contains(&point[0]) && point[1] >= at[1] - reach
}

/// The pin nearest to `point`, within `reach`, of those that `wanted` takes.
pub(crate) fn near_pin(
    file: &GraphFile,
    registry: &Registry,
    point: [f32; 2],
    reach: f32,
    wanted: impl Fn(&NodeId, &Pin) -> bool,
) -> Option<(PinRef, Pin)> {
    let mut best: Option<(f32, PinRef, Pin)> = None;
    for (id, node) in &file.graph.nodes {
        let at = position(file, id);
        if !beside(at, point, reach) {
            continue;
        }
        let (all, lines) = shape(node, registry);
        for direction in [Direction::In, Direction::Out] {
            for (pin, [x, y]) in pins(&all, direction, lines) {
                let far = (point[0] - at[0] - x).hypot(point[1] - at[1] - y);
                let nearer = best.as_ref().is_none_or(|(best, ..)| far < *best);
                if far <= reach && nearer && wanted(id, pin) {
                    let place = PinRef {
                        node: id.clone(),
                        pin: pin.name.clone(),
                    };
                    best = Some((far, place, pin.clone()));
                }
            }
        }
    }
    best.map(|(_, place, pin)| (place, pin))
}

/// How far to the side of its ends the wire from `a` to `b` has its control points.
pub(crate) fn bend(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((b[0] - a[0]).abs() * 0.5).max(40.)
}

/// How far `point` is from the wire from `a` to `b`.
fn from_wire(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    const PARTS: u16 = 32;
    let bend = bend(a, b);
    let along = |part: u16| {
        let t = f32::from(part) / f32::from(PARTS);
        let s = 1. - t;
        let (near, far) = (3. * s * s * t, 3. * s * t * t);
        let (start, end) = (s * s * s + near, far + t * t * t);
        [
            start * a[0] + near * bend + end * b[0] - far * bend,
            start * a[1] + end * b[1],
        ]
    };
    let mut last = a;
    let mut nearest = f32::INFINITY;
    for part in 1..=PARTS {
        let next = along(part);
        let (dx, dy) = (next[0] - last[0], next[1] - last[1]);
        let length = (dx * dx + dy * dy).max(f32::EPSILON);
        let t = ((point[0] - last[0]) * dx + (point[1] - last[1]) * dy) / length;
        let t = t.clamp(0., 1.);
        let far = (point[0] - last[0] - t * dx).hypot(point[1] - last[1] - t * dy);
        nearest = nearest.min(far);
        last = next;
    }
    nearest
}

/// The wire nearest to `point`, within `reach`, and the end it is taken by there: `In` for
/// the one at an input. An end is what is within `grip` of its pin, but not over a third of
/// the wire, so a short one has a middle too.
pub(crate) fn near_wire(
    file: &GraphFile,
    registry: &Registry,
    point: [f32; 2],
    reach: f32,
    grip: f32,
) -> Option<(Edge, Option<Direction>)> {
    let mut best: Option<(f32, &Edge, [f32; 2], [f32; 2])> = None;
    // The last is drawn on top, so of two that are as near it wins.
    for edge in file.graph.edges.iter().rev() {
        // By the nodes first, which is quicker than by the pins.
        let (from, to) = (
            position(file, &edge.from.node),
            position(file, &edge.to.node),
        );
        let (left, right) = (from[0] + WIDTH, to[0]);
        let around = bend([left, 0.], [right, 0.]) + reach;
        if point[0] < left.min(right) - around
            || point[0] > left.max(right) + around
            || point[1] < from[1].min(to[1]) - reach
        {
            continue;
        }
        let (Some(a), Some(b)) = (
            pin_position(file, registry, &edge.from),
            pin_position(file, registry, &edge.to),
        ) else {
            continue;
        };
        let far = from_wire(point, a, b);
        if far <= reach && best.as_ref().is_none_or(|(best, ..)| far < *best) {
            best = Some((far, edge, a, b));
        }
    }
    let (_, edge, a, b) = best?;
    let to = |pin: [f32; 2]| (point[0] - pin[0]).hypot(point[1] - pin[1]);
    let grip = grip.min((b[0] - a[0]).hypot(b[1] - a[1]) / 3.);
    let end = if to(b) <= grip {
        Some(Direction::In)
    } else {
        (to(a) <= grip).then_some(Direction::Out)
    };
    Some((edge.clone(), end))
}

/// Whether the box from `min` to `max` touches `view`, `[left, top, right, bottom]`.
pub(crate) fn in_view(view: [f32; 4], min: [f32; 2], max: [f32; 2]) -> bool {
    let [left, top, right, bottom] = view;
    min[0] <= right && max[0] >= left && min[1] <= bottom && max[1] >= top
}

/// Whether a wire can join `a` and `b`: one output and one input of the same kind.
pub(crate) fn fits(a: &Pin, b: &Pin) -> bool {
    a.direction != b.direction && a.kind == b.kind
}

/// The first pin of `node` a wire from `pin` can reach.
pub(crate) fn fitting_pin<'a>(node: &'a NodeType, pin: &Pin) -> Option<&'a Pin> {
    node.pins.iter().find(|other| fits(pin, other))
}

/// A new node of type `kind` at `at`, with empty fields. Returns its id: the next free
/// `nN`.
pub(crate) fn add_node(
    file: &mut GraphFile,
    registry: &Registry,
    kind: &str,
    at: [f32; 2],
) -> NodeId {
    let id = NodeId(format!("n{}", next_number(file)));
    let props = registry.get(kind).map_or_else(Default::default, |node| {
        node.props
            .iter()
            .map(|prop| (prop.name.clone(), prop.kind.default_value()))
            .collect()
    });
    file.graph.nodes.insert(
        id.clone(),
        Node {
            kind: kind.to_owned(),
            props,
        },
    );
    file.layout.nodes.insert(id.clone(), at);
    id
}

/// The number of the next free node id `nN`.
fn next_number(file: &GraphFile) -> u64 {
    file.graph
        .nodes
        .keys()
        .filter_map(|id| id.0.strip_prefix('n')?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        + 1
}

/// Nodes copied from a graph, at their positions, with the wires between them (D-220).
#[derive(Debug, Clone, Default)]
pub(crate) struct Fragment {
    nodes: Vec<(NodeId, Node, [f32; 2])>,
    edges: Vec<Edge>,
}

impl Fragment {
    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The copied nodes' ids in the graph they came from.
    pub(crate) fn ids(&self) -> BTreeSet<NodeId> {
        self.nodes.iter().map(|(id, _, _)| id.clone()).collect()
    }

    /// The top-left corner of the copied nodes.
    pub(crate) fn corner(&self) -> Option<[f32; 2]> {
        self.nodes
            .iter()
            .map(|(_, _, at)| *at)
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])])
    }
}

/// Copies the nodes `ids` and the wires between them. Triggers are left out, since a
/// graph has exactly one (D-094).
pub(crate) fn copy(file: &GraphFile, registry: &Registry, ids: &BTreeSet<NodeId>) -> Fragment {
    let nodes: Vec<_> = ids
        .iter()
        .filter_map(|id| {
            let node = file.graph.nodes.get(id)?;
            let kind = registry.get(&node.kind);
            let trigger = kind.is_some_and(|kind| kind.category == Category::Trigger);
            (!trigger).then(|| (id.clone(), node.clone(), position(file, id)))
        })
        .collect();
    let kept: BTreeSet<&NodeId> = nodes.iter().map(|(id, _, _)| id).collect();
    let edges = file
        .graph
        .edges
        .iter()
        .filter(|edge| kept.contains(&edge.from.node) && kept.contains(&edge.to.node))
        .cloned()
        .collect();
    Fragment { nodes, edges }
}

/// Adds the copied nodes under new ids, moved by `offset`, with their wires. Returns the
/// new ids.
pub(crate) fn paste(file: &mut GraphFile, fragment: &Fragment, offset: [f32; 2]) -> Vec<NodeId> {
    let mut ids = BTreeMap::new();
    for (next, (old, node, [x, y])) in (next_number(file)..).zip(&fragment.nodes) {
        let id = NodeId(format!("n{next}"));
        file.graph.nodes.insert(id.clone(), node.clone());
        file.layout
            .nodes
            .insert(id.clone(), [x + offset[0], y + offset[1]]);
        ids.insert(old.clone(), id);
    }
    for edge in &fragment.edges {
        let (Some(from), Some(to)) = (ids.get(&edge.from.node), ids.get(&edge.to.node)) else {
            continue;
        };
        file.graph.edges.push(Edge {
            from: PinRef {
                node: from.clone(),
                pin: edge.from.pin.clone(),
            },
            to: PinRef {
                node: to.clone(),
                pin: edge.to.pin.clone(),
            },
        });
    }
    ids.into_values().collect()
}

/// The nodes that touch the box between `start` and `end`, two opposite corners.
pub(crate) fn in_box(
    file: &GraphFile,
    registry: &Registry,
    start: [f32; 2],
    end: [f32; 2],
) -> Vec<NodeId> {
    let view = [
        start[0].min(end[0]),
        start[1].min(end[1]),
        start[0].max(end[0]),
        start[1].max(end[1]),
    ];
    file.graph
        .nodes
        .iter()
        .filter(|(id, node)| {
            let corner = position(file, id);
            let (pins, lines) = shape(node, registry);
            let [width, height] = size(&pins, lines);
            in_view(view, corner, [corner[0] + width, corner[1] + height])
        })
        .map(|(id, _)| id.clone())
        .collect()
}

/// Removes a node, its position and every wire to or from it.
pub(crate) fn remove_node(file: &mut GraphFile, id: &NodeId) {
    file.graph.nodes.remove(id);
    file.layout.nodes.remove(id);
    file.graph
        .edges
        .retain(|edge| &edge.from.node != id && &edge.to.node != id);
}

/// The wires to or from `pin`, the newest last.
pub(crate) fn wires_at<'a>(
    file: &'a GraphFile,
    pin: &'a PinRef,
) -> impl DoubleEndedIterator<Item = &'a Edge> {
    let edges = file.graph.edges.iter();
    edges.filter(move |edge| edge.from == *pin || edge.to == *pin)
}

/// The pin that `at` names.
pub(crate) fn pin(file: &GraphFile, registry: &Registry, at: &PinRef) -> Option<Pin> {
    let pins = registry.pins(file.graph.nodes.get(&at.node)?);
    pins.into_iter().find(|pin| pin.name == at.pin)
}

/// Takes out the wire `edge`.
pub(crate) fn disconnect(file: &mut GraphFile, edge: &Edge) {
    file.graph.edges.retain(|other| other != edge);
}

fn touches(edge: &Edge, ids: &BTreeSet<NodeId>) -> bool {
    ids.contains(&edge.from.node) || ids.contains(&edge.to.node)
}

/// Whether a wire goes to or from one of the nodes `ids`.
pub(crate) fn is_wired(file: &GraphFile, ids: &BTreeSet<NodeId>) -> bool {
    file.graph.edges.iter().any(|edge| touches(edge, ids))
}

/// Takes out every wire to or from the nodes `ids`.
pub(crate) fn unwire(file: &mut GraphFile, ids: &BTreeSet<NodeId>) {
    file.graph.edges.retain(|edge| !touches(edge, ids));
}

/// The wire between two pins, whichever way round they were dragged.
pub(crate) fn wire((a, a_pin): (&PinRef, &Pin), b: &PinRef) -> Edge {
    let (from, to) = if a_pin.direction == Direction::Out {
        (a, b)
    } else {
        (b, a)
    };
    Edge {
        from: from.clone(),
        to: to.clone(),
    }
}

/// Wires two pins, whichever way round they were dragged. Several nodes may lead to one,
/// but an input takes one value, so there the new wire replaces the old one (C-083). A node
/// that is gone by now gets none.
pub(crate) fn connect(file: &mut GraphFile, (a, a_pin): (&PinRef, &Pin), b: &PinRef) {
    if ![a, b]
        .iter()
        .all(|pin| file.graph.nodes.contains_key(&pin.node))
    {
        return;
    }
    let wire = wire((a, a_pin), b);
    let value = matches!(a_pin.kind, PinKind::Data(_));
    file.graph
        .edges
        .retain(|edge| *edge != wire && !(value && edge.to == wire.to));
    file.graph.edges.push(wire);
}

#[cfg(test)]
mod tests {
    use rustbot_core::{Graph, GraphKind, Layout, Registry};

    use super::*;

    fn ping() -> GraphFile {
        GraphFile {
            kind: GraphKind::Command,
            name: "ping".to_owned(),
            graph: serde_json::from_str(include_str!("../templates/empty/ping.json")).unwrap(),
            layout: serde_json::from_str(
                r#"{ "schema": 1, "nodes": { "n1": [80.0, 120.0], "n2": [380.0, 120.0] } }"#,
            )
            .unwrap(),
        }
    }

    fn pin(node: &str, pin: &str) -> PinRef {
        PinRef {
            node: NodeId(node.to_owned()),
            pin: pin.to_owned(),
        }
    }

    #[test]
    fn pins_nodes_and_empty_space_are_hit() {
        let file = ping();
        let registry = Registry::with_core();
        // n1 (the slash command) is at [80, 120]; its lone `then` is in its title, on its
        // right edge.
        let then = pin_position(&file, &registry, &pin("n1", "then")).unwrap();
        assert_eq!(then, [80. + WIDTH, 120. + HEADER / 2.]);
        let Hit::Pin(at, found) = hit(&file, &registry, [then[0] - 3., then[1] + 2.]) else {
            panic!("the pin is missed");
        };
        assert_eq!((at, found.direction), (pin("n1", "then"), Direction::Out));
        assert_eq!(
            hit(&file, &registry, [120., 125.]),
            Hit::Node(NodeId("n1".to_owned()))
        );
        assert_eq!(hit(&file, &registry, [0., 0.]), Hit::Empty);
    }

    #[test]
    fn add_wire_and_remove() {
        let mut file = ping();
        let registry = Registry::with_core();
        let id = add_node(&mut file, &registry, "core.reply", [400., 300.]);
        assert_eq!(id, NodeId("n3".to_owned()));
        assert_eq!(file.layout.nodes[&id], [400., 300.]);
        assert_eq!(file.graph.nodes[&id].props["content"], "");

        // Dragged from the input end. Two nodes may lead to one, each once (C-083).
        let reply = registry.get("core.reply").unwrap();
        let run = fitting_pin(reply, &registry.get("core.slash_command").unwrap().pins[0]).unwrap();
        assert_eq!(run.name, "run");
        for from in ["n2", "n1", "n2"] {
            connect(&mut file, (&pin("n3", "run"), run), &pin(from, "then"));
        }
        let into_n3 = |file: &GraphFile, name: &str| -> Vec<PinRef> {
            wires_at(file, &pin("n3", name))
                .map(|edge| edge.from.clone())
                .collect()
        };
        assert_eq!(
            into_n3(&file, "run"),
            [pin("n1", "then"), pin("n2", "then")]
        );
        // An input for a value takes one.
        let value = Pin {
            name: "value".to_owned(),
            direction: Direction::In,
            kind: PinKind::Data(rustbot_core::registry::DataType::Text),
        };
        for from in ["n1", "n2"] {
            connect(&mut file, (&pin("n3", "value"), &value), &pin(from, "text"));
        }
        assert_eq!(into_n3(&file, "value"), [pin("n2", "text")]);

        remove_node(&mut file, &NodeId("n1".to_owned()));
        assert!(!is_wired(&file, &BTreeSet::from([NodeId("n1".to_owned())])));
        assert!(!file.layout.nodes.contains_key(&NodeId("n1".to_owned())));
    }

    /// A wire is found along its curve, and near a pin by that end (C-083).
    #[test]
    fn a_wire_and_its_ends_are_found() {
        let mut file = ping();
        let registry = Registry::with_core();
        file.layout
            .nodes
            .insert(NodeId("n2".to_owned()), [680., 420.]);
        let a = pin_position(&file, &registry, &pin("n1", "then")).unwrap();
        let b = pin_position(&file, &registry, &pin("n2", "run")).unwrap();
        let end = |x: f32, y: f32| {
            let (edge, end) = near_wire(&file, &registry, [x, y], 6., 40.)?;
            assert_eq!(edge, file.graph.edges[0]);
            Some(end)
        };
        assert_eq!(
            end(f32::midpoint(a[0], b[0]), f32::midpoint(a[1], b[1])),
            Some(None)
        );
        assert_eq!(end(a[0] + 20., a[1] + 2.), Some(Some(Direction::Out)));
        assert_eq!(end(b[0] - 20., b[1] - 2.), Some(Some(Direction::In)));
        // The curve leaves its pin sideways, not straight to the other one.
        assert_eq!(end(a[0] + 100., a[1] + 75.), None);
        assert_eq!(end(a[0] + 100., a[1] + 30.), Some(None));

        let near = |x: f32, y: f32| near_pin(&file, &registry, [x, y], 20., |_, _| true);
        assert_eq!(near(b[0] - 15., b[1]).unwrap().0, pin("n2", "run"));
        assert!(near(b[0] - 25., b[1]).is_none());
        let outputs = |_: &NodeId, pin: &Pin| pin.direction == Direction::Out;
        assert!(near_pin(&file, &registry, [b[0] - 15., b[1]], 20., outputs).is_none());
    }

    /// Copying leaves the trigger out and keeps only the wires inside the copy; pasting
    /// gives new ids and moves the nodes (D-220).
    #[test]
    fn copy_and_paste() {
        let mut file = ping();
        let registry = Registry::with_core();
        let n3 = add_node(&mut file, &registry, "core.reply", [400., 300.]);
        let then = registry
            .get("core.reply")
            .unwrap()
            .pins
            .iter()
            .find(|p| p.name == "then")
            .unwrap()
            .clone();
        connect(&mut file, (&pin("n2", "then"), &then), &pin("n3", "run"));
        let all: BTreeSet<NodeId> = file.graph.nodes.keys().cloned().collect();
        let copied = copy(&file, &registry, &all);
        assert_eq!(copied.corner(), Some([380., 120.]));
        let new = paste(&mut file, &copied, [40., 40.]);
        assert_eq!(new, [NodeId("n4".to_owned()), NodeId("n5".to_owned())]);
        assert_eq!(file.layout.nodes[&new[0]], [420., 160.]);
        assert_eq!(file.graph.nodes[&new[1]], file.graph.nodes[&n3]);
        // The wire n2 → n3 is copied as n4 → n5; the slash command's wire is not.
        assert_eq!(file.graph.edges.len(), 3);
        assert!(
            file.graph
                .edges
                .iter()
                .any(|e| e.from == pin("n4", "then") && e.to == pin("n5", "run"))
        );
        assert!(!file.graph.edges.iter().any(|e| e.to.node.0 == "n4"));
        assert_eq!(
            in_box(&file, &registry, [0., 0.], [300., 200.]),
            [NodeId("n1".to_owned())]
        );
    }

    #[test]
    fn only_what_touches_the_view_is_drawn() {
        let view = [0., 0., 100., 100.];
        assert!(in_view(view, [90., 90.], [200., 200.]));
        assert!(!in_view(view, [101., 0.], [200., 50.]));
        assert!(!in_view(view, [0., -50.], [50., -1.]));
    }

    #[test]
    fn nodes_without_a_position_get_one() {
        let mut file = ping();
        file.layout = Layout::default();
        assert_ne!(
            position(&file, &NodeId("n1".to_owned())),
            position(&file, &NodeId("n2".to_owned()))
        );
        let empty = GraphFile {
            graph: Graph::default(),
            ..ping()
        };
        assert_eq!(hit(&empty, &Registry::with_core(), [50., 50.]), Hit::Empty);
    }
}
