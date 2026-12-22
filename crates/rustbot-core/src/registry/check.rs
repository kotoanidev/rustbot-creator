//! Checking a graph against the registry: its problems and its warnings.

use std::collections::{BTreeMap, BTreeSet};

use super::scope::{Context, Outgoing, Ran, outgoing};
use super::{
    Button, ButtonStyle, Category, CodeInput, CodeProblem, CommandOption, ComponentProblem,
    DataType, Direction, FormField, FormProblem, MenuOption, NodeType, OptionProblem, PinKind,
    Problem, ProblemKind, Prop, PropKind, Registry, Variable, click_items, is_id, is_rust_name,
    valid_command_name, valid_option_name, waits_for_click,
};
use crate::template::{self, Segment};
use crate::{Graph, MemoryType, MemoryVar, Node, NodeId};

impl Registry {
    /// Everything wrong in `graph`, in node order. Empty means it can be generated.
    #[must_use]
    pub fn validate(&self, graph: &Graph) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut report = |node: Option<&NodeId>, kind| {
            problems.push(Problem {
                node: node.cloned(),
                kind,
            });
        };

        let triggers: Vec<&NodeType> = graph
            .nodes
            .values()
            .filter_map(|node| self.get(&node.kind))
            .filter(|t| t.category == Category::Trigger)
            .collect();
        match triggers.len() {
            0 => report(None, ProblemKind::NoTrigger),
            1 => {}
            _ => report(None, ProblemKind::SeveralTriggers),
        }
        let trigger_id = self.trigger(graph);
        let trigger = trigger_id.map(|id| graph.nodes[id].kind.as_str());
        let contexts = self.contexts(graph, trigger_id);
        // A node no wire reaches is checked as if the trigger led to it.
        let unreached = BTreeMap::from([(Context::default(), Ran::new())]);
        for (id, node) in &graph.nodes {
            let Some(node_type) = self.get(&node.kind) else {
                report(Some(id), ProblemKind::UnknownNodeType(node.kind.clone()));
                continue;
            };
            // A node that runs in several contexts is checked in each, and every problem
            // is reported once.
            let mut found: Vec<ProblemKind> = Vec::new();
            for (context, ran) in contexts.get(id).unwrap_or(&unreached) {
                let base = if context.routed {
                    Some("core.click")
                } else {
                    trigger
                };
                let scope = self.scope_in(graph, *context, ran);
                for kind in check_node(node, node_type, base, *context, &scope, &self.memory) {
                    if !found.contains(&kind) {
                        found.push(kind);
                    }
                }
            }
            for kind in found {
                report(Some(id), kind);
            }
            for name in node.props.keys() {
                if !node_type.props.iter().any(|p| &p.name == name) {
                    report(Some(id), ProblemKind::UnknownProp(name.clone()));
                }
            }
            if node_type.props.iter().any(|p| p.name == "embed_title") && is_empty_message(node) {
                report(Some(id), ProblemKind::EmptyMessage);
            }
        }

        for id in loops(graph, trigger_id) {
            report(Some(id), ProblemKind::Loop);
        }
        problems.extend(self.check_wires(graph));
        problems
    }

    /// What is wrong with the graph's wires.
    fn check_wires(&self, graph: &Graph) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut report = |node: Option<&NodeId>, kind| {
            problems.push(Problem {
                node: node.cloned(),
                kind,
            });
        };
        // Nodes on one output run one after another, so a form must be alone on its wire to
        // be the first answer (D-113).
        for edge in &graph.edges {
            let form = graph
                .nodes
                .get(&edge.to.node)
                .is_some_and(|node| node.kind == "core.show_form");
            if form && graph.edges.iter().filter(|e| e.from == edge.from).count() > 1 {
                report(Some(&edge.to.node), ProblemKind::FormNotFirst);
            }
        }

        let mut data_inputs = BTreeSet::new();
        for edge in &graph.edges {
            let (Some(from), Some(to)) = (self.pin(graph, &edge.from), self.pin(graph, &edge.to))
            else {
                for pin in [&edge.from, &edge.to] {
                    if self.pin(graph, pin).is_none() && self.is_known(graph, pin) {
                        report(Some(&pin.node), ProblemKind::UnknownPin(pin.clone()));
                    }
                }
                continue;
            };
            if from.direction != Direction::Out {
                report(
                    Some(&edge.from.node),
                    ProblemKind::WrongDirection(edge.from.clone()),
                );
            } else if to.direction != Direction::In {
                report(
                    Some(&edge.to.node),
                    ProblemKind::WrongDirection(edge.to.clone()),
                );
            } else if from.kind != to.kind {
                report(
                    Some(&edge.to.node),
                    ProblemKind::KindMismatch {
                        from: edge.from.clone(),
                        to: edge.to.clone(),
                    },
                );
            } else if matches!(to.kind, PinKind::Data(_)) && !data_inputs.insert(&edge.to) {
                report(
                    Some(&edge.to.node),
                    ProblemKind::SeveralSources(edge.to.clone()),
                );
            }
        }
        problems
    }

    /// Warnings, which do not block Run: moderation actions that a path from the trigger
    /// reaches without passing the "yes" of "Has permission?" for the command author
    /// (D-085).
    #[must_use]
    pub fn warnings(&self, graph: &Graph) -> Vec<Problem> {
        let mut warnings = Vec::new();
        let Some(trigger) = self.trigger(graph) else {
            return warnings;
        };
        let outgoing = outgoing(graph);
        let mut known = BTreeMap::new();
        if graph.nodes[trigger].kind == "core.slash_command"
            && !self.always_replies(graph, &outgoing, trigger, &mut BTreeSet::new(), &mut known)
        {
            warnings.push(Problem {
                node: Some(trigger.clone()),
                kind: ProblemKind::NoReply,
            });
        }
        let late = self.late_replies(graph, &outgoing, trigger, &mut known);
        warnings.extend(late.into_iter().map(|node| Problem {
            node: Some(node),
            kind: ProblemKind::LateReply,
        }));
        // (node, guarded, anyone) triples, so loops and joins end. `anyone`: after a click
        // waited for that anyone may make, so `user` is not necessarily who clicked.
        let mut seen = BTreeSet::new();
        let mut next = vec![(trigger.clone(), false, false)];
        while let Some((id, guarded, anyone)) = next.pop() {
            if !seen.insert((id.clone(), guarded, anyone)) {
                continue;
            }
            let Some(node) = graph.nodes.get(&id) else {
                continue;
            };
            if let Some(permission) = self.needed_permission(node) {
                let permission = permission.to_owned();
                let kind = if anyone {
                    Some(ProblemKind::AnyoneCanClick { permission })
                } else {
                    (!guarded).then_some(ProblemKind::NoPermissionCheck { permission })
                };
                warnings.extend(kind.map(|kind| Problem {
                    node: Some(id.clone()),
                    kind,
                }));
            }
            let checks_author = node.kind == "core.has_permission"
                && node.props.get("user").and_then(serde_json::Value::as_str) == Some("user");
            let clicks = click_items(node);
            let waits = waits_for_click(node);
            let only_author = node.props.get("only_author") == Some(&serde_json::Value::Bool(true));
            for &edge in outgoing.get(&id).into_iter().flatten() {
                let (guarded, anyone) = if !clicks.contains(&edge.from.pin) {
                    (guarded || (checks_author && edge.from.pin == "yes"), anyone)
                } else if !waits {
                    // A new run by the clicker, who is `user`; nothing was checked yet
                    // (D-097).
                    (false, false)
                } else if only_author {
                    (guarded, anyone)
                } else {
                    (false, true)
                };
                next.push((edge.to.node.clone(), guarded, anyone));
            }
        }
        warnings
    }

    /// The nodes that answer a command, a click or a form first, but only after a wait that
    /// is too long for Discord (C-078). Only times typed in count, not the actions' own.
    fn late_replies<'a>(
        &self,
        graph: &'a Graph,
        outgoing: &Outgoing<'a>,
        trigger: &NodeId,
        known: &mut BTreeMap<&'a NodeId, bool>,
    ) -> BTreeSet<NodeId> {
        // Seconds in which Discord takes the first answer.
        const LIMIT: f64 = 3.0;
        // Nothing to answer: an event, or what was answered already.
        const NEVER: f64 = f64::NEG_INFINITY;
        let mut late = BTreeSet::new();
        // The longest wait each node was reached after. A node is walked again only after a
        // longer one, up to the limit, so joins and loops end.
        let mut longest: BTreeMap<NodeId, f64> = BTreeMap::new();
        let command = graph.nodes[trigger].kind == "core.slash_command";
        let mut next = vec![(trigger.clone(), if command { 0.0 } else { NEVER })];
        while let Some((id, waited)) = next.pop() {
            let waited = waited.min(LIMIT);
            if longest.get(&id).is_some_and(|before| *before >= waited) {
                continue;
            }
            longest.insert(id.clone(), waited);
            let Some(node) = graph.nodes.get(&id) else {
                continue;
            };
            let form = node.kind == "core.show_form";
            let answers = form || node.kind == "core.reply";
            if answers && waited >= LIMIT {
                late.insert(id.clone());
            }
            let seconds = |prop: &str, unit: f64| {
                let text = node.props.get(prop).and_then(serde_json::Value::as_str);
                text.and_then(template::number).unwrap_or(0.0) * unit
            };
            let clicks = click_items(node);
            let wait = match node.kind.as_str() {
                "core.wait" => seconds("seconds", 1.0),
                _ if !clicks.is_empty() => seconds("wait", 60.0),
                _ => 0.0,
            };
            // Nodes on one pin run in turn: after one that always replies, the rest follow up.
            let mut replied: BTreeSet<&str> = BTreeSet::new();
            for &edge in outgoing.get(&id).into_iter().flatten() {
                let pin = edge.from.pin.as_str();
                let after = if clicks.contains(&edge.from.pin) || (form && pin == "then") {
                    // The click or the form sent is a new interaction to answer.
                    0.0
                } else if answers {
                    NEVER
                } else {
                    waited + wait
                };
                let after = if replied.contains(pin) { NEVER } else { after };
                next.push((edge.to.node.clone(), after));
                if self.always_replies(graph, outgoing, &edge.to.node, &mut BTreeSet::new(), known)
                {
                    replied.insert(pin);
                }
            }
        }
        late
    }

    /// Whether every way through the command from `id` on replies (D-089). Siblings on one
    /// pin run one after another, so one that always replies is enough; each output pin of
    /// a node is a branch, and all of them must reply. An unwired "error" ends the command
    /// with a failure in Logs (D-082) and is left out.
    fn always_replies<'a>(
        &self,
        graph: &'a Graph,
        outgoing: &Outgoing<'a>,
        id: &'a NodeId,
        path: &mut BTreeSet<&'a NodeId>,
        known: &mut BTreeMap<&'a NodeId, bool>,
    ) -> bool {
        // Joins reach a node many ways; its answer is the same each time.
        if let Some(&replies) = known.get(id) {
            return replies;
        }
        let Some(node) = graph.nodes.get(id) else {
            return false;
        };
        // A form answers the command too (D-111).
        if matches!(node.kind.as_str(), "core.reply" | "core.show_form") {
            return true;
        }
        let Some(node_type) = self.get(&node.kind) else {
            return false;
        };
        if path.contains(&id) {
            // A loop, which validation reports.
            return true;
        }
        path.insert(id);
        let edges = outgoing.get(id).map_or(&[][..], Vec::as_slice);
        let replies = node_type
            .pins
            .iter()
            .filter(|pin| pin.direction == Direction::Out && pin.kind == PinKind::Flow)
            .all(|pin| {
                let mut next = edges
                    .iter()
                    .filter(|edge| edge.from.pin == pin.name)
                    .map(|edge| &edge.to.node)
                    .peekable();
                (pin.name == "error" && next.peek().is_none())
                    || next.any(|next| self.always_replies(graph, outgoing, next, path, known))
            });
        path.remove(id);
        known.insert(id, replies);
        replies
    }
}

/// What is wrong with a node where it runs: under `base`, a trigger or `core.click` (D-097).
fn check_node(
    node: &Node,
    node_type: &NodeType,
    base: Option<&str>,
    context: Context,
    scope: &[Variable],
    memory: &[MemoryVar],
) -> Vec<ProblemKind> {
    let mut problems = Vec::new();
    // After any click, "Reply" and "Show form" answer it.
    let replies_to_click =
        context.clicked && matches!(node.kind.as_str(), "core.reply" | "core.show_form");
    if let Some(base) = base
        && !node_type.triggers.is_empty()
        && !node_type.triggers.iter().any(|t| t == base)
        && !replies_to_click
    {
        problems.push(ProblemKind::WrongTrigger {
            allowed: node_type.triggers.clone(),
        });
    }
    let interaction = context.clicked || matches!(base, Some("core.slash_command" | "core.click"));
    if node.props.get("private") == Some(&serde_json::Value::Bool(true))
        && base.is_some()
        && !interaction
    {
        problems.push(ProblemKind::PrivateOutsideCommand);
    }
    for prop in &node_type.props {
        problems.extend(check_prop(prop, node.props.get(&prop.name), scope, memory));
    }
    problems.extend(check_memory_node(node, scope, memory));
    problems.extend(check_texts(node));
    if node.kind == "core.slash_command"
        && let Some(name) = node.props.get("name").and_then(serde_json::Value::as_str)
        && !name.trim().is_empty()
        && !valid_command_name(name)
    {
        problems.push(ProblemKind::BadCommandName);
    }
    // A range typed in must be numbers; a template is checked when the bot runs.
    if node.kind == "core.random" {
        for name in ["min", "max"] {
            let value = node.props.get(name).and_then(serde_json::Value::as_str);
            if value.is_some_and(|value| !value.trim().is_empty() && not_number(value)) {
                problems.push(ProblemKind::NotANumber(name.to_owned()));
            }
        }
    }
    if node.kind == "core.show_form" {
        if context.late {
            problems.push(ProblemKind::FormNotFirst);
        }
        let title = node.props.get("title").and_then(serde_json::Value::as_str);
        if title.is_some_and(|title| title.trim().chars().count() > 45) {
            problems.push(ProblemKind::BadForm {
                field: None,
                problem: FormProblem::Title,
            });
        }
    }
    let text = |name: &str| node.props.get(name).and_then(serde_json::Value::as_str);
    if node.kind == "core.create_thread"
        && text("message") == Some("channel")
        && text("channel").is_none_or(str::is_empty)
    {
        problems.push(ProblemKind::MissingProp("channel".to_owned()));
    }
    if context.closed && node.kind == "core.reply" {
        problems.push(ProblemKind::ReplyAfterClosedForm);
    }
    let event_message = matches!(
        base,
        Some("core.message" | "core.reaction_add" | "core.reaction_remove")
    );
    if node
        .props
        .get("message")
        .and_then(serde_json::Value::as_str)
        == Some("event")
        && base.is_some()
        && !event_message
    {
        problems.push(ProblemKind::NoEventMessage);
    }
    if node.props.get("only_author") == Some(&serde_json::Value::Bool(true))
        && !click_items(node).is_empty()
        && !scope.iter().any(|var| var.name == "user")
    {
        problems.push(ProblemKind::OnlyAuthorWithoutUser);
    }
    if node.kind == "core.custom_code"
        && text("function").is_some_and(|name| !name.is_empty() && !is_rust_name(name))
    {
        problems.push(ProblemKind::BadCode {
            input: None,
            problem: CodeProblem::Function,
        });
    }
    problems
}

/// Whether a message node has nothing to send: no text, embed title or embed description
/// (D-087). Message nodes are those with the `embed_…` fields.
fn is_empty_message(node: &Node) -> bool {
    ["content", "embed_title", "embed_description"]
        .iter()
        .all(|name| {
            node.props
                .get(*name)
                .and_then(serde_json::Value::as_str)
                .is_none_or(|text| text.trim().is_empty())
        })
}

/// Whether a field that takes a number or a template holds neither. What a template gives
/// is only known when the bot runs.
fn not_number(text: &str) -> bool {
    template::is_literal(text) && template::number(text).is_none()
}

/// The texts Discord would refuse: too long, or an image without a web address. A template
/// counts with its variables empty, so only what can never be sent is reported.
fn check_texts(node: &Node) -> Vec<ProblemKind> {
    let mut problems = Vec::new();
    for (prop, value) in &node.props {
        let Some(text) = value.as_str() else {
            continue;
        };
        let literal = template::is_literal(text);
        if let Some(max) = longest(&node.kind, prop) {
            // Fields without variables show their braces as they are.
            let plain = matches!(
                prop.as_str(),
                "description" | "menu_placeholder" | "not_yours"
            );
            let segments = if plain {
                vec![Segment::Text(text.to_owned())]
            } else {
                // A template that does not parse is reported as such.
                template::parse(text).unwrap_or_default()
            };
            let typed: String = segments
                .into_iter()
                .filter_map(|segment| match segment {
                    Segment::Text(text) => Some(text),
                    Segment::Var(_) => None,
                })
                .collect();
            if typed.trim().chars().count() > max {
                problems.push(ProblemKind::TooLong {
                    prop: prop.clone(),
                    max,
                });
            }
        }
        let address = text.trim().to_ascii_lowercase();
        if prop == "embed_image"
            && node.kind.starts_with("core.")
            && literal
            && !address.is_empty()
            && !address.starts_with("https://")
            && !address.starts_with("http://")
        {
            problems.push(ProblemKind::BadUrl(prop.clone()));
        }
    }
    problems
}

/// The most characters Discord takes in a built-in node's field, if it limits them. Forms,
/// buttons, menus and options have checks of their own.
fn longest(kind: &str, prop: &str) -> Option<usize> {
    if !kind.starts_with("core.") {
        return None;
    }
    Some(match (kind, prop) {
        ("core.slash_command", "description")
        | ("core.create_channel" | "core.create_thread" | "core.create_role", "name") => 100,
        ("core.set_nickname", "nickname") => 32,
        (_, "content" | "not_yours") => 2000,
        (_, "embed_title") => 256,
        (_, "embed_description") => 4096,
        (_, "embed_footer") => 2048,
        (_, "menu_placeholder") => 150,
        // The audit log's.
        (_, "reason") => 512,
        _ => return None,
    })
}

/// What is wrong with a "Custom code" node's inputs (D-176). Text and numbers are checked
/// as templates; a user, channel or role must be one variable of its type in scope.
/// `None` when the field is not a list of inputs.
fn check_code_inputs(
    value: &serde_json::Value,
    scope: &[Variable],
    memory: &[MemoryVar],
) -> Option<Vec<ProblemKind>> {
    let inputs: Vec<CodeInput> = serde_json::from_value(value.clone()).ok()?;
    let mut problems = Vec::new();
    let bad = |input: usize, problem: CodeProblem| ProblemKind::BadCode {
        input: Some(input),
        problem,
    };
    for (ix, input) in inputs.iter().enumerate() {
        let taken = inputs[..ix].iter().any(|other| other.name == input.name);
        if !is_rust_name(&input.name) || input.name == "ctx" || taken {
            problems.push(bad(ix, CodeProblem::Name));
        }
        let value = input.value.trim();
        match input.ty {
            DataType::Text => problems.extend(check_template("inputs", value, scope, memory)),
            DataType::Number => {
                if value.is_empty() || not_number(value) {
                    problems.push(bad(ix, CodeProblem::Value));
                } else {
                    problems.extend(check_template("inputs", value, scope, memory));
                }
            }
            DataType::User | DataType::Channel | DataType::Role => {
                let name = input.variable();
                let id = input.ty != DataType::User && is_id(name);
                let typed = scope
                    .iter()
                    .any(|var| var.name == name && var.ty == input.ty);
                if !id && !typed {
                    problems.push(bad(ix, CodeProblem::Value));
                }
            }
            DataType::Server => {
                if !scope.iter().any(|var| var.name == "server") {
                    problems.push(bad(ix, CodeProblem::Value));
                }
            }
            DataType::Bool => problems.push(bad(ix, CodeProblem::Type)),
        }
    }
    Some(problems)
}

/// What is wrong with a node changing memory (D-108): whose value it is, and its numbers.
fn check_memory_node(node: &Node, scope: &[Variable], memory: &[MemoryVar]) -> Vec<ProblemKind> {
    let text = |name: &str| node.props.get(name).and_then(serde_json::Value::as_str);
    let Some(var) = text("variable").and_then(|name| memory.iter().find(|m| m.name == name)) else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    let known = |name: &str| scope.iter().any(|v| v.name == name);
    if var.scope.has_server() && !known("server") {
        problems.push(ProblemKind::MemoryNeedsServer);
    }
    // A ranking ranks every user, so it needs no one user (D-122).
    if node.kind == "core.ranking" {
        if var.ty != MemoryType::Number || !var.scope.has_user() {
            problems.push(ProblemKind::RankingNotPerUser);
        }
        return problems;
    }
    if var.scope.has_user() && text("user").is_none_or(str::is_empty) && !known("user") {
        problems.push(ProblemKind::MemoryNeedsUser);
    }
    match (node.kind.as_str(), var.ty) {
        // Only a number can change by an amount, or keep a cooldown's time (D-213).
        ("core.memory_change" | "core.cooldown", MemoryType::Text) => {
            problems.push(ProblemKind::NotANumber("variable".to_owned()));
        }
        ("core.memory_change", MemoryType::Number)
            if not_number(text("amount").unwrap_or_default()) =>
        {
            problems.push(ProblemKind::NotANumber("amount".to_owned()));
        }
        ("core.memory_set", MemoryType::Number)
            if not_number(text("value").unwrap_or_default()) =>
        {
            problems.push(ProblemKind::NotANumber("value".to_owned()));
        }
        _ => {}
    }
    problems
}

/// What is wrong with one form field's value.
fn check_prop(
    prop: &Prop,
    value: Option<&serde_json::Value>,
    scope: &[Variable],
    memory: &[MemoryVar],
) -> Vec<ProblemKind> {
    let wrong_type = || vec![ProblemKind::WrongPropType(prop.name.clone())];
    match (prop.kind, value) {
        (_, None) if prop.required => vec![ProblemKind::MissingProp(prop.name.clone())],
        (_, None) | (PropKind::Bool, Some(serde_json::Value::Bool(_))) => Vec::new(),
        (PropKind::Text { templates }, Some(serde_json::Value::String(text))) => {
            if prop.required && text.trim().is_empty() {
                vec![ProblemKind::MissingProp(prop.name.clone())]
            } else if templates {
                check_template(&prop.name, text, scope, memory)
            } else {
                Vec::new()
            }
        }
        (PropKind::FormFields, Some(value)) => {
            serde_json::from_value::<Vec<FormField>>(value.clone())
                .map_or_else(|_| wrong_type(), |fields| check_form_fields(&fields))
        }
        (PropKind::CodeInputs, Some(value)) => {
            check_code_inputs(value, scope, memory).unwrap_or_else(wrong_type)
        }
        (PropKind::Buttons, Some(value)) => serde_json::from_value::<Vec<Button>>(value.clone())
            .map_or_else(|_| wrong_type(), |buttons| check_buttons(&buttons)),
        (PropKind::MenuOptions, Some(value)) => {
            serde_json::from_value::<Vec<MenuOption>>(value.clone())
                .map_or_else(|_| wrong_type(), |options| check_menu(&options))
        }
        (PropKind::Options, Some(value)) => {
            serde_json::from_value::<Vec<CommandOption>>(value.clone())
                .map_or_else(|_| wrong_type(), |options| check_options(&options))
        }
        (
            PropKind::Variable(_) | PropKind::Choice(_) | PropKind::Memory,
            Some(serde_json::Value::String(text)),
        ) if text.is_empty() => {
            if prop.required {
                vec![ProblemKind::MissingProp(prop.name.clone())]
            } else {
                Vec::new()
            }
        }
        (PropKind::Memory, Some(serde_json::Value::String(name))) => {
            if memory.iter().any(|var| &var.name == name) {
                Vec::new()
            } else {
                vec![ProblemKind::UnknownMemory(name.clone())]
            }
        }
        (PropKind::Variable(ty), Some(serde_json::Value::String(name))) => {
            if matches!(ty, DataType::Role | DataType::Channel) && is_id(name) {
                return Vec::new();
            }
            match scope.iter().find(|var| &var.name == name) {
                Some(var) if var.ty == ty => Vec::new(),
                Some(_) => vec![ProblemKind::WrongVariableType {
                    prop: prop.name.clone(),
                    path: name.clone(),
                }],
                None => vec![ProblemKind::UnknownVariable {
                    prop: prop.name.clone(),
                    path: name.clone(),
                }],
            }
        }
        (PropKind::Number { max }, Some(serde_json::Value::String(text))) => {
            if prop.required && text.trim().is_empty() {
                vec![ProblemKind::MissingProp(prop.name.clone())]
            } else if text.trim().is_empty() || !template::is_literal(text) {
                // A template: its number is only known when the bot runs.
                check_template(&prop.name, text, scope, memory)
            } else if template::number(text).is_some_and(|n| n > 0.0 && n <= f64::from(max)) {
                Vec::new()
            } else {
                vec![ProblemKind::BadNumber {
                    prop: prop.name.clone(),
                    max,
                }]
            }
        }
        (PropKind::Color, Some(serde_json::Value::String(text))) => {
            let hex = text.trim().strip_prefix('#').unwrap_or_default();
            if text.trim().is_empty() || !template::is_literal(text) {
                check_template(&prop.name, text, scope, memory)
            } else if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                Vec::new()
            } else {
                vec![ProblemKind::BadColor(prop.name.clone())]
            }
        }
        (PropKind::Choice(choices), Some(serde_json::Value::String(value))) => {
            if choices.values().contains(&value.as_str()) {
                Vec::new()
            } else {
                wrong_type()
            }
        }
        (_, Some(_)) => wrong_type(),
    }
}

fn check_template(
    prop: &str,
    text: &str,
    scope: &[Variable],
    memory: &[MemoryVar],
) -> Vec<ProblemKind> {
    let segments = match template::parse(text) {
        Ok(segments) => segments,
        Err(error) => {
            return vec![ProblemKind::BadTemplate {
                prop: prop.to_owned(),
                error,
            }];
        }
    };
    segments
        .iter()
        .filter_map(|segment| match segment {
            Segment::Var(path) if !resolves(path, scope, memory) => {
                Some(ProblemKind::UnknownVariable {
                    prop: prop.to_owned(),
                    path: path.join("."),
                })
            }
            _ => None,
        })
        .collect()
}

/// Whether `user.name` names a variable in scope and one of its fields. Objects need a field;
/// plain values are used whole. A variable's name may have dots itself, as `option.target`.
/// `memory.<name>` reads a memory variable for who and where this runs, and
/// `memory.<name>.<user variable>` for another user (D-108, C-026).
fn resolves(path: &[String], scope: &[Variable], memory: &[MemoryVar]) -> bool {
    if path.first().is_some_and(|first| first == "memory") {
        let Some(var) = path
            .get(1)
            .and_then(|name| memory.iter().find(|m| &m.name == name))
        else {
            return false;
        };
        let known = |name: &str| scope.iter().any(|v| v.name == name);
        let user = match &path[2..] {
            [] => known("user"),
            rest => {
                let name = rest.join(".");
                var.scope.has_user()
                    && scope
                        .iter()
                        .any(|v| v.name == name && v.ty == DataType::User)
            }
        };
        return (!var.scope.has_user() || user)
            && (!var.scope.has_server() || known("server"))
            && (var.scope.has_user() || path.len() == 2);
    }
    scope.iter().any(|var| {
        let name: Vec<&str> = var.name.split('.').collect();
        if path.len() < name.len() || path.iter().zip(&name).any(|(a, b)| a != b) {
            return false;
        }
        let fields = var.ty.fields();
        match &path[name.len()..] {
            [] => fields.is_empty(),
            [field] => fields.contains(&field.as_str()),
            _ => false,
        }
    })
}

/// Discord's rules for a command's options.
fn check_options(options: &[CommandOption]) -> Vec<ProblemKind> {
    let mut problems = Vec::new();
    let mut bad = |option, problem| problems.push(ProblemKind::BadOption { option, problem });
    if options.len() > 25 {
        bad(25, OptionProblem::TooMany);
    }
    let mut names = BTreeSet::new();
    let mut optional_before = false;
    for (ix, option) in options.iter().enumerate() {
        if !valid_option_name(&option.name) {
            bad(ix, OptionProblem::Name);
        } else if !names.insert(option.name.as_str()) {
            bad(ix, OptionProblem::Duplicate);
        }
        let length = option.description.chars().count();
        if option.description.trim().is_empty() || length > 100 {
            bad(ix, OptionProblem::Description);
        }
        if !CommandOption::TYPES.contains(&option.ty) {
            bad(ix, OptionProblem::Type);
        }
        if option.required && optional_before {
            bad(ix, OptionProblem::RequiredAfterOptional);
        }
        optional_before |= !option.required;
    }
    problems
}

/// Discord's rules for a form's fields (D-112).
fn check_form_fields(fields: &[FormField]) -> Vec<ProblemKind> {
    let mut problems = Vec::new();
    let mut bad = |field, problem| problems.push(ProblemKind::BadForm { field, problem });
    if fields.is_empty() {
        bad(None, FormProblem::Count);
    }
    // `-` and `_` make the same Rust name in generated code.
    let mut names = BTreeSet::new();
    for (ix, field) in fields.iter().enumerate() {
        if ix == 5 {
            bad(Some(ix), FormProblem::Count);
        }
        if !valid_option_name(&field.name) || !names.insert(field.name.replace('-', "_")) {
            bad(Some(ix), FormProblem::Name);
        }
        if field.label.trim().is_empty() || field.label.trim().chars().count() > 45 {
            bad(Some(ix), FormProblem::Label);
        }
        if field.placeholder.trim().chars().count() > 100 {
            bad(Some(ix), FormProblem::Placeholder);
        }
        let (min, max) = (FormField::length(&field.min), FormField::length(&field.max));
        let wrong = matches!(min, Some(None))
            || matches!(max, Some(None | Some(0)))
            || matches!((min, max), (Some(Some(min)), Some(Some(max))) if min > max);
        if wrong {
            bad(Some(ix), FormProblem::Length);
        }
    }
    problems
}

/// Discord's rules for a message's buttons (D-098).
fn check_buttons(buttons: &[Button]) -> Vec<ProblemKind> {
    let labels = buttons.iter().map(|b| (b.id.as_str(), b.label.as_str()));
    let mut problems = check_items("buttons", 'b', labels, 5, 80);
    for (item, button) in buttons.iter().enumerate() {
        let url = button.url.trim();
        let is_url = (url.starts_with("https://") || url.starts_with("http://"))
            && url.len() <= 512
            && !url.contains(char::is_whitespace);
        if button.style == ButtonStyle::Link && !is_url {
            problems.push(ProblemKind::BadComponent {
                prop: "buttons".to_owned(),
                item,
                problem: ComponentProblem::Url,
            });
        }
    }
    problems
}

/// Discord's rules for a message's select menu (D-099).
fn check_menu(options: &[MenuOption]) -> Vec<ProblemKind> {
    let labels = options.iter().map(|o| (o.id.as_str(), o.label.as_str()));
    check_items("menu", 'o', labels, 25, 100)
}

/// The rules buttons and menu options share: how many, their ids and their labels.
fn check_items<'a>(
    prop: &str,
    prefix: char,
    items: impl Iterator<Item = (&'a str, &'a str)>,
    most: usize,
    longest: usize,
) -> Vec<ProblemKind> {
    let mut problems = Vec::new();
    let mut ids = BTreeSet::new();
    for (item, (id, label)) in items.enumerate() {
        let mut bad = |problem| {
            problems.push(ProblemKind::BadComponent {
                prop: prop.to_owned(),
                item,
                problem,
            });
        };
        if item == most {
            bad(ComponentProblem::TooMany);
        }
        let number = id.strip_prefix(prefix).unwrap_or_default();
        let id_ok = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        if !id_ok || !ids.insert(id) {
            bad(ComponentProblem::Id);
        }
        if label.trim().is_empty() || label.chars().count() > longest {
            bad(ComponentProblem::Label);
        }
    }
    problems
}

/// The nodes the flow leads back to, from the trigger first. A click that "always works"
/// starts a new run (D-097), so going back through one is no loop.
fn loops<'a>(graph: &'a Graph, trigger: Option<&'a NodeId>) -> BTreeSet<&'a NodeId> {
    let outgoing = outgoing(graph);
    let next = |id: &NodeId| -> Vec<&'a NodeId> {
        let new_runs = match graph.nodes.get(id) {
            Some(node) if !waits_for_click(node) => click_items(node),
            _ => Vec::new(),
        };
        outgoing
            .get(id)
            .into_iter()
            .flatten()
            .filter(|edge| !new_runs.contains(&edge.from.pin))
            .map(|edge| &edge.to.node)
            .collect()
    };
    let mut found = BTreeSet::new();
    // Whether the walk is still on the way from a node; `false` once all its ways ended.
    let mut open: BTreeMap<&NodeId, bool> = BTreeMap::new();
    for start in trigger.into_iter().chain(graph.nodes.keys()) {
        if open.contains_key(start) {
            continue;
        }
        open.insert(start, true);
        let mut way = vec![(start, next(start))];
        while let Some((id, left)) = way.last_mut() {
            let Some(to) = left.pop() else {
                open.insert(*id, false);
                way.pop();
                continue;
            };
            match open.get(to) {
                Some(true) => {
                    found.insert(to);
                }
                Some(false) => {}
                None => {
                    open.insert(to, true);
                    way.push((to, next(to)));
                }
            }
        }
    }
    found
}
