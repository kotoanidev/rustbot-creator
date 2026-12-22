//! Where each node of a graph runs, and the variables known there (D-097).

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Category, CommandOption, DataType, FormField, PropKind, Registry, Variable, click_items,
    is_rust_name, waits_for_click,
};
use crate::{Edge, Graph, Node, NodeId};

impl Registry {
    /// The variables templates and fields can use in `graph`: what its trigger provides,
    /// and `option.<name>` for each command option (D-076). With several triggers, the
    /// first one counts.
    #[must_use]
    pub fn scope(&self, graph: &Graph) -> Vec<Variable> {
        let Some(node) = self.trigger(graph).map(|id| &graph.nodes[id]) else {
            return Vec::new();
        };
        let Some(node_type) = self.get(&node.kind) else {
            return Vec::new();
        };
        let mut scope = node_type.provides.clone();
        for prop in &node_type.props {
            if prop.kind == PropKind::Options {
                let options = CommandOption::list(node.props.get(&prop.name));
                scope.extend(options.into_iter().map(|option| Variable {
                    name: format!("option.{}", option.name),
                    ty: option.ty,
                }));
            }
        }
        scope
    }

    /// The contexts each node the trigger leads to runs in (D-097, D-111), and what surely
    /// ran before it in each.
    pub(super) fn contexts(
        &self,
        graph: &Graph,
        trigger: Option<&NodeId>,
    ) -> BTreeMap<NodeId, BTreeMap<Context, Ran>> {
        let mut reached: BTreeMap<NodeId, BTreeMap<Context, Ran>> = BTreeMap::new();
        let outgoing = outgoing(graph);
        let mut next: Vec<(NodeId, Context, Ran)> = trigger
            .map(|id| (id.clone(), Context::default(), Ran::new()))
            .into_iter()
            .collect();
        while let Some((id, context, mut ran)) = next.pop() {
            let contexts = reached.entry(id.clone()).or_default();
            // A node is walked again only when a new way to it ran less, so joins and
            // loops end.
            if let Some(before) = contexts.get(&context) {
                ran.retain(|node| before.contains(node));
                if ran.len() == before.len() {
                    continue;
                }
            }
            contexts.insert(context, ran.clone());
            let Some(node) = graph.nodes.get(&id) else {
                continue;
            };
            let clicks = click_items(node);
            let waits = waits_for_click(node);
            // A trigger or a condition leaves time for a form; anything else does not.
            let quick = self.get(&node.kind).is_some_and(|t| {
                t.category == Category::Trigger || t.pins.iter().any(|pin| pin.name == "yes")
            });
            for &edge in outgoing.get(&id).into_iter().flatten() {
                let mut ran = ran.clone();
                let after = if node.kind == "core.show_form" {
                    let sent = edge.from.pin == "then";
                    if sent {
                        ran.insert(id.clone());
                    }
                    Context {
                        late: true,
                        closed: context.closed || !sent,
                        ..context
                    }
                } else if !clicks.contains(&edge.from.pin) {
                    let provides = node.kind == "core.custom_code"
                        || self.get(&node.kind).is_some_and(|t| {
                            t.category != Category::Trigger && !t.provides.is_empty()
                        });
                    // A cooldown's minutes left are known on both of its outputs (D-213).
                    let given = edge.from.pin == "then"
                        || (node.kind == "core.cooldown" && edge.from.pin == "waiting");
                    if provides && given {
                        ran.insert(id.clone());
                    }
                    Context {
                        late: context.late || !quick,
                        ..context
                    }
                } else if waits {
                    // A click is a new interaction to answer.
                    Context {
                        clicked: true,
                        closed: false,
                        late: false,
                        ..context
                    }
                } else {
                    ran.clear();
                    Context {
                        routed: true,
                        ..Context::default()
                    }
                };
                next.push((edge.to.node.clone(), after, ran));
            }
        }
        reached
    }

    /// The variables known in `context`: the graph's, or after a click that "always works"
    /// only the clicker, the channel and the server (D-097); then the fields of the forms
    /// sent before (D-114) and what nodes before created (D-120).
    pub(super) fn scope_in(&self, graph: &Graph, context: Context, ran: &Ran) -> Vec<Variable> {
        let mut scope = if context.routed {
            click_scope()
        } else {
            self.scope(graph)
        };
        for id in ran {
            let Some(node) = graph.nodes.get(id) else {
                continue;
            };
            if let Some(node_type) = self.get(&node.kind) {
                scope.extend(node_type.provides.iter().cloned());
            }
            scope.extend(code_result(node));
            let fields = (node.kind == "core.show_form").then(|| node.props.get("fields"));
            scope.extend(
                FormField::list(fields.flatten())
                    .into_iter()
                    .map(|field| Variable {
                        name: format!("field.{}", field.name),
                        ty: DataType::Text,
                    }),
            );
        }
        scope
    }

    /// The variables `node`'s fields can use: the graph's, or after a click that "always
    /// works", only the clicker, the channel and the server (D-097); and after a form, its
    /// fields (D-114).
    #[must_use]
    pub fn scope_at(&self, graph: &Graph, node: &NodeId) -> Vec<Variable> {
        let mut contexts = self.contexts(graph, self.trigger(graph));
        let contexts = contexts.remove(node).unwrap_or_default();
        contexts
            .iter()
            .find(|(context, _)| context.routed)
            .or_else(|| contexts.iter().next())
            .map_or_else(
                || self.scope(graph),
                |(context, ran)| self.scope_in(graph, *context, ran),
            )
    }
}

/// The nodes that every way to a node ran before it and left at "then", so their variables
/// are known: the fields of a form (D-111) and what a node created (D-120).
pub(super) type Ran = BTreeSet<NodeId>;

/// Where a node runs (D-097). After a click that "always works", a new handler starts in
/// which only [`click_scope`] is known (`routed`); after a click waited for, every variable
/// stays, and replies answer the click (`clicked`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
#[allow(clippy::struct_excessive_bools)] // independent facts about where a node runs
pub(super) struct Context {
    pub(super) routed: bool,
    pub(super) clicked: bool,
    /// After a form nobody sent: its interaction was answered with it, so nothing can
    /// reply.
    pub(super) closed: bool,
    /// Something other than a condition ran since the interaction began, or it was
    /// answered: too late for a form, which must be the first answer, within 3 seconds
    /// (D-113).
    pub(super) late: bool,
}

/// What a click provides when it "always works" (D-097): the clicker, the channel and the
/// server, like a command.
fn click_scope() -> Vec<Variable> {
    [
        ("user", DataType::User),
        ("channel", DataType::Channel),
        ("server", DataType::Server),
    ]
    .into_iter()
    .map(|(name, ty)| Variable {
        name: name.to_owned(),
        ty,
    })
    .collect()
}

/// A "Custom code" node's result, `{code.<function>}`, when it gives one (D-176).
fn code_result(node: &Node) -> Option<Variable> {
    if node.kind != "core.custom_code" {
        return None;
    }
    let text = |name: &str| node.props.get(name).and_then(serde_json::Value::as_str);
    let function = text("function").filter(|name| is_rust_name(name))?;
    let ty = match text("result")? {
        "text" => DataType::Text,
        "number" => DataType::Number,
        _ => return None,
    };
    Some(Variable {
        name: format!("code.{function}"),
        ty,
    })
}

/// A graph's edges by the node they leave.
pub(super) type Outgoing<'a> = BTreeMap<&'a NodeId, Vec<&'a Edge>>;

/// The graph's edges by the node they leave, so a walk looks at each edge once instead of
/// scanning them all at every node.
pub(super) fn outgoing(graph: &Graph) -> Outgoing<'_> {
    let mut outgoing = Outgoing::new();
    for edge in &graph.edges {
        outgoing.entry(&edge.from.node).or_default().push(edge);
    }
    outgoing
}
