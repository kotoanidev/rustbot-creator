//! The node registry (D-052): what each node type has, and graph validation against it.
//!
//! Node types are plain data. Built-ins are registered through [`Registry::register`], the
//! same call WASM plugins will use (D-034). The Rust code for each type comes from
//! `rustbot-codegen`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Graph, MemoryVar, Node, NodeId, PinRef, template};

mod check;
mod fields;
mod problem;
mod scope;

pub use fields::*;
pub use problem::*;

/// What a node type is: its pins, its form fields, and what it provides and needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeType {
    /// The namespaced id: `core.reply` for built-ins, `<plugin id>.<name>` for plugins. Its
    /// labels are the Fluent keys `node-<id with '.' as '-'>` and `…-<prop>` (D-037).
    pub id: String,
    /// Where it is shown in the node palette.
    pub category: Category,
    /// Its pins.
    pub pins: Vec<Pin>,
    /// Its form fields.
    pub props: Vec<Prop>,
    /// For triggers: the variables templates can use in the graph (D-053).
    pub provides: Vec<Variable>,
    /// The gateway intents it needs, as djs-rs `Intents` names, e.g. `GUILD_MESSAGES`
    /// (D-049).
    pub intents: Vec<String>,
    /// For moderation actions: the Discord permission a member needs to have the bot do it
    /// to someone else, as a [`Choices::Permission`] value, e.g. `ban_members` (D-085).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<String>,
    /// The triggers whose graphs it works in, e.g. only `core.slash_command`; empty for all
    /// (D-094).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<String>,
}

/// Where a node type is shown in the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    /// Starts a graph: a command, an event. A graph has exactly one.
    Trigger,
    /// Does something on Discord.
    Action,
    /// Branches, loops, conditions.
    Logic,
    /// Computes values for data pins.
    Data,
}

/// A pin of a node type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// Its name, as in `n1.then`.
    pub name: String,
    /// Whether wires come in or go out.
    pub direction: Direction,
    /// Execution order, or a value of some type.
    pub kind: PinKind,
}

/// Whether a pin is an input or an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Wires come in.
    In,
    /// Wires go out.
    Out,
}

/// What travels along a wire (D-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PinKind {
    /// Execution order.
    Flow,
    /// A value.
    Data(DataType),
}

/// The type of a value on a data pin or in a template variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DataType {
    /// Text.
    Text,
    /// A number.
    Number,
    /// Yes or no.
    Bool,
    /// A Discord user.
    User,
    /// A channel.
    Channel,
    /// A server (guild).
    Server,
    /// A role on a server.
    Role,
}

impl DataType {
    /// The fields a template can read, e.g. `name` in `{user.name}`. Empty for plain values,
    /// which are used whole (`{option.text}`).
    #[must_use]
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Text | Self::Number | Self::Bool => &[],
            // `name` is what people see in the chat (D-054).
            Self::User => &["id", "name", "username", "display_name", "mention"],
            Self::Channel | Self::Role => &["id", "name", "mention"],
            Self::Server => &["id", "name"],
        }
    }
}

/// A form field of a node type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prop {
    /// Its key in the graph file's `props`.
    pub name: String,
    /// What it holds.
    pub kind: PropKind,
    /// Whether the graph is invalid without it.
    pub required: bool,
}

/// What a form field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PropKind {
    /// Text, with `{variable}` templates if `templates` is true (D-047).
    Text {
        /// Whether `{…}` is a variable.
        templates: bool,
    },
    /// A slash command's options: a list of [`CommandOption`] (D-076).
    Options,
    /// A user, channel or role, as the name of a variable of this type in scope, e.g.
    /// `option.target` (D-078). A role may also be an ID (D-080).
    Variable(DataType),
    /// One value of a fixed list.
    Choice(Choices),
    /// A number above 0 and at most `max`, or a `{variable}` template that gives one when
    /// the bot runs (D-084).
    Number {
        /// The largest number allowed.
        max: u32,
    },
    /// A switch, `true` or `false`.
    Bool,
    /// A colour as `#RRGGBB`, or a `{variable}` template that gives one when the bot runs.
    Color,
    /// A message's buttons: a list of [`Button`] (D-098).
    Buttons,
    /// A message's select menu: a list of [`MenuOption`] (D-099).
    MenuOptions,
    /// A memory variable of the project, by its name (D-106).
    Memory,
    /// A form's text fields: a list of [`FormField`] (D-112).
    FormFields,
    /// A "Custom code" function's inputs: a list of [`CodeInput`] (D-176).
    CodeInputs,
}

impl PropKind {
    /// What a new node holds in this field: nothing chosen or typed yet.
    #[must_use]
    pub fn default_value(self) -> serde_json::Value {
        match self {
            Self::Options
            | Self::Buttons
            | Self::MenuOptions
            | Self::FormFields
            | Self::CodeInputs => serde_json::Value::Array(Vec::new()),
            // Deleting nothing is the safe start (D-083), and a function may give nothing.
            Self::Choice(Choices::DeleteMessages | Choices::CodeResult) => {
                serde_json::Value::String("none".to_owned())
            }
            // The event's message exists only in some graphs.
            Self::Choice(Choices::MessageTarget | Choices::ThreadStart) => {
                serde_json::Value::String("last".to_owned())
            }
            Self::Choice(Choices::ChannelVisibility) => {
                serde_json::Value::String("category".to_owned())
            }
            Self::Bool => serde_json::Value::Bool(false),
            Self::Text { .. }
            | Self::Variable(_)
            | Self::Choice(_)
            | Self::Number { .. }
            | Self::Color
            | Self::Memory => serde_json::Value::String(String::new()),
        }
    }
}

/// The fixed lists a [`PropKind::Choice`] field picks from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Choices {
    /// The Discord permissions a bot most often checks, by their lower-case names.
    Permission,
    /// How "Compare" relates two values (D-081).
    Comparison,
    /// How far back "Ban" deletes the user's messages (D-083).
    DeleteMessages,
    /// Which message a message action works on (D-103).
    MessageTarget,
    /// Who sees a channel "Create channel" makes (D-121).
    ChannelVisibility,
    /// What "Create thread" starts from: a message, or none in a channel (D-119).
    ThreadStart,
    /// What a "Custom code" function gives back (D-176).
    CodeResult,
}

impl Choices {
    /// The values, in the order a form lists them.
    #[must_use]
    pub fn values(self) -> &'static [&'static str] {
        match self {
            Self::Permission => &[
                "administrator",
                "manage_guild",
                "manage_roles",
                "manage_channels",
                "manage_messages",
                "manage_threads",
                "manage_nicknames",
                "kick_members",
                "ban_members",
                "moderate_members",
                "mute_members",
                "move_members",
                "mention_everyone",
                "view_audit_log",
            ],
            Self::Comparison => &["equals", "not_equals", "contains", "greater", "less"],
            Self::DeleteMessages => &["none", "hour", "day", "week"],
            Self::MessageTarget => &["last", "event"],
            Self::ChannelVisibility => &["category", "private"],
            Self::ThreadStart => &["last", "event", "channel"],
            Self::CodeResult => &["none", "text", "number"],
        }
    }
}

/// A variable a trigger provides to templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    /// Its name, as in `{user.name}`.
    pub name: String,
    /// Its type, which decides its fields.
    pub ty: DataType,
}

/// [`Registry::register`] refused a node type.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegisterError {
    /// Another node type already has this id.
    #[error("node type {0:?} is already registered")]
    Duplicate(String),
    /// The id is not `<namespace>.<name>`.
    #[error("node type id {0:?} is not of the form `namespace.name`")]
    InvalidId(String),
}

/// Every node type the app knows, built-in and from plugins, and the open project's memory
/// variables, which graphs check against (D-106).
#[derive(Debug, Clone, Default)]
pub struct Registry {
    types: BTreeMap<String, NodeType>,
    memory: Vec<MemoryVar>,
}

impl Registry {
    /// A registry with the built-in `core.` node types.
    #[must_use]
    pub fn with_core() -> Self {
        // The test `core_nodes_register` checks these the way `register` would.
        let types = crate::core_nodes::all()
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        Self {
            types,
            memory: Vec::new(),
        }
    }

    /// Sets the project's memory variables, which graphs are checked against.
    pub fn set_memory(&mut self, memory: Vec<MemoryVar>) {
        self.memory = memory;
    }

    /// The project's memory variables.
    #[must_use]
    pub fn memory(&self) -> &[MemoryVar] {
        &self.memory
    }

    /// Adds a node type.
    ///
    /// # Errors
    /// The id is taken, or is not `namespace.name`.
    pub fn register(&mut self, node_type: NodeType) -> Result<(), RegisterError> {
        let valid = node_type
            .id
            .split_once('.')
            .is_some_and(|(ns, name)| !ns.is_empty() && !name.is_empty());
        if !valid {
            return Err(RegisterError::InvalidId(node_type.id));
        }
        if self.types.contains_key(&node_type.id) {
            return Err(RegisterError::Duplicate(node_type.id));
        }
        self.types.insert(node_type.id.clone(), node_type);
        Ok(())
    }

    /// The node type with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&NodeType> {
        self.types.get(id)
    }

    /// Every node type, sorted by id.
    pub fn iter(&self) -> impl Iterator<Item = &NodeType> {
        self.types.values()
    }

    /// The permission `node` needs, unless what it does is harmless for whoever runs it
    /// (D-085, C-030):
    /// - a moderation action on the command author, so "/verify" can give its user a fixed
    ///   role; a role from an option needs the permission even then, since the user could
    ///   pick any role;
    /// - a private channel for the author and a fixed role, which is a ticket;
    /// - adding someone to the public thread the bot just created.
    #[must_use]
    pub fn needed_permission(&self, node: &Node) -> Option<&str> {
        let permission = self.get(&node.kind)?.permission.as_deref()?;
        let text = |name: &str| node.props.get(name).and_then(serde_json::Value::as_str);
        let author = text("user") == Some("user");
        let harmless = match node.kind.as_str() {
            "core.create_channel" => {
                author
                    && text("visibility") == Some("private")
                    && text("role").is_none_or(|role| role.is_empty() || is_id(role))
            }
            "core.add_to_thread" => text("thread") == Some("created_thread"),
            _ => author && text("role").is_none_or(is_id),
        };
        (!harmless).then_some(permission)
    }

    /// The pin a reference points to, if its node and pin exist.
    fn pin(&self, graph: &Graph, pin: &PinRef) -> Option<Pin> {
        let node = graph.nodes.get(&pin.node)?;
        self.pins(node).into_iter().find(|p| p.name == pin.pin)
    }

    /// A node's pins: its type's, an output per button and menu option of a message, and
    /// "timeout" when it waits for the click (D-097–D-099). Empty for an unknown type.
    #[must_use]
    pub fn pins(&self, node: &Node) -> Vec<Pin> {
        let Some(node_type) = self.get(&node.kind) else {
            return Vec::new();
        };
        let mut pins = node_type.pins.clone();
        let has_clicks = node_type
            .props
            .iter()
            .any(|p| matches!(p.kind, PropKind::Buttons | PropKind::MenuOptions));
        let clicks = if has_clicks {
            click_items(node)
        } else {
            Vec::new()
        };
        let timeout = (!clicks.is_empty() && waits_for_click(node)).then(|| "timeout".to_owned());
        pins.extend(clicks.into_iter().chain(timeout).map(|name| Pin {
            name,
            direction: Direction::Out,
            kind: PinKind::Flow,
        }));
        pins
    }

    /// The graph's trigger node; with several, the first.
    fn trigger<'a>(&self, graph: &'a Graph) -> Option<&'a NodeId> {
        graph.nodes.iter().find_map(|(id, node)| {
            self.get(&node.kind)
                .is_some_and(|t| t.category == Category::Trigger)
                .then_some(id)
        })
    }

    /// Whether `node` uses memory variable `name`: picked in a field, or in a template.
    #[must_use]
    pub fn uses_memory(&self, node: &Node, name: &str) -> bool {
        node.props.iter().any(|(prop, value)| {
            let picks = self.picks_memory(&node.kind, prop);
            let uses = |text: &str| {
                if picks {
                    text == name
                } else {
                    template::uses_memory(text, name)
                }
            };
            match value {
                serde_json::Value::String(text) => uses(text),
                // The inputs of "Custom code" hold templates (D-176).
                serde_json::Value::Array(items) => items
                    .iter()
                    .filter_map(|item| item.get("value")?.as_str())
                    .any(uses),
                _ => false,
            }
        })
    }

    /// Renames memory variable `old` to `new` in `node` (D-109). Whether it used it.
    pub fn rename_memory(&self, node: &mut Node, old: &str, new: &str) -> bool {
        self.rewrite(node, &|kind, text| match kind {
            Some(PropKind::Memory) => (text == old).then(|| new.to_owned()),
            _ => template::rename_memory(text, old, new),
        })
    }

    /// Makes every node of `graph` that uses the variable `<group>.<old>`, such as the
    /// command option `option.target` or the form field `field.reason`, use
    /// `<group>.<new>`. Whether any did.
    pub fn rename_variable(&self, graph: &mut Graph, group: &str, old: &str, new: &str) -> bool {
        let picked = format!("{group}.{old}");
        let mut changed = false;
        for node in graph.nodes.values_mut() {
            changed |= self.rewrite(node, &|kind, text| match kind {
                Some(PropKind::Memory) => None,
                Some(PropKind::Variable(_)) => (text == picked).then(|| format!("{group}.{new}")),
                // A "Custom code" input may be a picked variable without its braces.
                _ => (text == picked && kind == Some(PropKind::CodeInputs))
                    .then(|| format!("{group}.{new}"))
                    .or_else(|| template::rename_variable(text, group, old, new)),
            });
        }
        changed
    }

    /// Replaces each text of `node` that `change` gives another for, told the kind of its
    /// field. Whether there was any.
    fn rewrite(
        &self,
        node: &mut Node,
        change: &dyn Fn(Option<PropKind>, &str) -> Option<String>,
    ) -> bool {
        let node_type = self.get(&node.kind);
        let mut changed = false;
        for (prop, value) in &mut node.props {
            let kind = node_type
                .and_then(|node_type| node_type.props.iter().find(|p| p.name == *prop))
                .map(|prop| prop.kind);
            let mut rename = |text: &mut String| {
                if let Some(renamed) = change(kind, text) {
                    *text = renamed;
                    changed = true;
                }
            };
            match value {
                serde_json::Value::String(text) => rename(text),
                serde_json::Value::Array(items) => {
                    for item in items {
                        if let Some(serde_json::Value::String(text)) = item.get_mut("value") {
                            rename(text);
                        }
                    }
                }
                _ => {}
            }
        }
        changed
    }

    /// Whether the field `prop` of a node of type `kind` picks a memory variable by name.
    fn picks_memory(&self, kind: &str, prop: &str) -> bool {
        self.get(kind).is_some_and(|node_type| {
            node_type
                .props
                .iter()
                .any(|p| p.name == prop && p.kind == PropKind::Memory)
        })
    }

    /// Whether the reference's node exists with a known type. Unknown types are reported once,
    /// on the node, rather than again on every wire.
    fn is_known(&self, graph: &Graph, pin: &PinRef) -> bool {
        graph
            .nodes
            .get(&pin.node)
            .is_none_or(|node| self.get(&node.kind).is_some())
    }
}
