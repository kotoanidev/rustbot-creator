//! What a node shows on the canvas (D-224): its icon, and under its title, briefly, what
//! it does, such as a reply's text, who is banned or a command's options.

use gpui_kit::assets::IconName;
use rustbot_core::Node;
use rustbot_core::registry::{Category, NodeType, Prop, PropKind};
use serde_json::Value;

use crate::i18n::t_or;

/// At most this many lines, so that nodes stay small.
const MAX: usize = 3;

/// Text fields shown without their name: a message, or a command's description.
const PLAIN: [&str; 2] = ["content", "description"];

/// A line under a node's title, from one of its fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    /// A text in which `{…}` are variables, after the field's name when there is one.
    Text { label: Option<String>, text: String },
    /// A switch that is on, by its name.
    On(String),
    /// Names shown as chips, such as a command's options.
    Names(Vec<String>),
}

/// The fields a node shows: those set to something else than a new node has, but not a
/// colour, nor a command's name, which is its title.
fn shown<'a>(node: &'a Node, kind: &'a NodeType) -> impl Iterator<Item = (&'a Prop, &'a Value)> {
    kind.props
        .iter()
        .filter(|prop| prop.kind != PropKind::Color && !is_command_name(kind, prop))
        .filter_map(|prop| Some((prop, node.props.get(&prop.name)?)))
        .filter(|(prop, value)| **value != prop.kind.default_value() && !blank(value))
        .take(MAX)
}

fn is_command_name(kind: &NodeType, prop: &Prop) -> bool {
    kind.id == "core.slash_command" && prop.name == "name"
}

fn blank(value: &Value) -> bool {
    match value {
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Null => true,
        _ => false,
    }
}

/// How many lines `node` shows, without making them: the canvas asks every frame.
pub(crate) fn count(node: &Node, kind: &NodeType) -> usize {
    shown(node, kind).count()
}

/// The lines under `node`'s title.
pub(crate) fn summary(node: &Node, kind: &NodeType) -> Vec<Line> {
    shown(node, kind)
        .map(|(prop, value)| line(kind, prop, value))
        .collect()
}

fn line(kind: &NodeType, prop: &Prop, value: &Value) -> Line {
    let label = || field_name(&kind.id, &prop.name);
    let labelled = |text: String| Line::Text {
        label: Some(label()),
        text,
    };
    match prop.kind {
        PropKind::Text { .. } => {
            let text = first_line(&text_of(value));
            if PLAIN.contains(&prop.name.as_str()) {
                Line::Text { label: None, text }
            } else {
                labelled(text)
            }
        }
        // A user, channel or role in scope, or a role's ID (D-080).
        PropKind::Variable(_) => {
            let name = text_of(value);
            if name.chars().all(|c| c.is_ascii_digit()) {
                labelled(name)
            } else {
                labelled(format!("{{{name}}}"))
            }
        }
        PropKind::Choice(choices) => {
            labelled(crate::panels::choice_label(choices, &text_of(value)))
        }
        PropKind::Bool => Line::On(label()),
        PropKind::Options => Line::Names(
            value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| Some(text_of(option.get("name")?)))
                .take(OPTIONS)
                .collect(),
        ),
        PropKind::Buttons | PropKind::MenuOptions | PropKind::FormFields | PropKind::CodeInputs => {
            labelled(value.as_array().map_or(0, Vec::len).to_string())
        }
        PropKind::Number { .. } | PropKind::Memory | PropKind::Color => labelled(text_of(value)),
    }
}

/// Field `prop` of node type `kind` by its name, without the form's hint: "Reason".
pub(crate) fn field_name(kind: &str, prop: &str) -> String {
    let label = t_or(&format!("prop-{}-{prop}", kind.replace('.', "-")), prop);
    short(&label).to_owned()
}

/// A field's name without its hint. Labels give hints in parentheses or after an example,
/// such as "Reason (audit log)" or "Add, e.g. 1 or -1", which the form shows and a node
/// has no room for.
fn short(label: &str) -> &str {
    [" (", ", np. ", ", e.g. "]
        .iter()
        .filter_map(|mark| label.find(mark))
        .min()
        .map_or(label, |end| &label[..end])
}

/// A field's text, a little over what is drawn, so that [`first_line`] sees more follows.
fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.chars().take(LONGEST + 1).collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) => value.to_string(),
        // No field holds these, but a project may hold anything, of any size.
        Value::Array(_) | Value::Object(_) => "…".to_owned(),
    }
}

/// A node is drawn every frame and has room for some 30 characters.
const LONGEST: usize = 100;

/// The most options a command has on Discord.
const OPTIONS: usize = 25;

/// The first line of a text, marked when more follow.
fn first_line(text: &str) -> String {
    let mut lines = text.trim().lines();
    let line = lines.next().unwrap_or_default();
    let first: String = line.chars().take(LONGEST).collect();
    if lines.next().is_some() || first.len() < line.len() {
        format!("{first} …")
    } else {
        first
    }
}

/// A node's icon: what it does where that is clear, else its category's (D-222).
pub(crate) fn icon(kind: &str, category: Option<Category>) -> IconName {
    match kind {
        "core.slash_command" => IconName::SquareSlash,
        "core.message" => IconName::MessageSquareText,
        "core.member_join" => IconName::UserPlus,
        "core.member_leave" => IconName::UserMinus,
        "core.reaction_add" | "core.reaction_remove" | "core.react" => IconName::Heart,
        "core.ready" => IconName::Power,
        "core.click" => IconName::MousePointerClick,
        "core.reply" | "core.send_message" | "core.send_dm" => IconName::MessageSquare,
        "core.edit_message" | "core.set_nickname" => IconName::Pencil,
        "core.delete_message" | "core.delete_channel" | "core.delete_role" => IconName::Trash,
        "core.pin" => IconName::Pin,
        "core.unpin" => IconName::PinOff,
        "core.show_form" => IconName::ClipboardList,
        "core.ban" => IconName::Gavel,
        "core.kick" => IconName::UserX,
        "core.timeout" | "core.cooldown" => IconName::Timer,
        "core.add_role" | "core.remove_role" | "core.create_role" | "core.has_role" => {
            IconName::Tag
        }
        "core.create_channel" => IconName::Hash,
        "core.create_thread" | "core.add_to_thread" => IconName::MessagesSquare,
        "core.has_permission" => IconName::ShieldCheck,
        "core.compare" => IconName::Equal,
        "core.random" => IconName::Dices,
        "core.wait" => IconName::Hourglass,
        "core.memory_change" | "core.memory_reset" | "core.memory_set" => IconName::Database,
        "core.ranking" => IconName::Trophy,
        "core.custom_code" => IconName::Code,
        _ => match category {
            Some(Category::Trigger) => IconName::Zap,
            Some(Category::Logic) => IconName::GitBranch,
            Some(Category::Data) => IconName::Braces,
            Some(Category::Action) | None => IconName::ArrowRight,
        },
    }
}

#[cfg(test)]
mod tests {
    use rustbot_core::Registry;

    use super::Line;

    /// A new reply shows nothing; its text, a switch that is on and a variable do, and a
    /// command shows its options as names, without its own name (D-224).
    #[test]
    fn a_node_shows_what_it_was_given() {
        let registry = Registry::with_core();
        let node = |kind: &str, props: serde_json::Value| rustbot_core::Node {
            kind: kind.to_owned(),
            props: serde_json::from_value(props).unwrap(),
        };
        let reply = registry.get("core.reply").unwrap();
        let new = node("core.reply", serde_json::json!({}));
        assert_eq!(super::summary(&new, reply), Vec::new());
        let said = node(
            "core.reply",
            serde_json::json!({"content": "Banned {option.target.mention}.\nBye", "private": true}),
        );
        let lines = super::summary(&said, reply);
        assert_eq!(
            lines[0],
            Line::Text {
                label: None,
                text: "Banned {option.target.mention}. …".to_owned()
            }
        );
        assert!(matches!(lines[1], Line::On(_)));
        assert_eq!(super::count(&said, reply), 2);

        let ban = registry.get("core.ban").unwrap();
        let banned = node("core.ban", serde_json::json!({"user": "option.target"}));
        let Line::Text { text, .. } = &super::summary(&banned, ban)[0] else {
            panic!("a text line");
        };
        assert_eq!(text, "{option.target}");

        let command = registry.get("core.slash_command").unwrap();
        let ping = node(
            "core.slash_command",
            serde_json::json!({"name": "ban", "options": [{"name": "target"}, {"name": "reason"}]}),
        );
        assert_eq!(
            super::summary(&ping, command),
            [Line::Names(vec!["target".to_owned(), "reason".to_owned()])]
        );
    }

    /// A node names a field without the form's hint, in both languages.
    #[test]
    fn a_field_is_named_without_its_hint() {
        assert_eq!(super::short("Reason (audit log)"), "Reason");
        assert_eq!(super::short("Dodaj, np. 1 albo -1"), "Dodaj");
        assert_eq!(super::short("Colour, e.g. #5865F2 (empty: none)"), "Colour");
        let whole = "Kliknąć może tylko ten, kto to uruchomił";
        assert_eq!(super::short(whole), whole);
        assert_eq!(super::first_line(&"ż".repeat(9000)).chars().count(), 102);
    }

    /// A project may hold anything, and a node is drawn every frame.
    #[test]
    fn a_node_shows_little_of_a_huge_field() {
        let many: Vec<_> = (0..500)
            .map(|_| serde_json::json!({"name": vec!["x"; 500]}))
            .collect();
        let node = rustbot_core::Node {
            kind: "core.slash_command".to_owned(),
            props: serde_json::from_value(serde_json::json!({"options": many})).unwrap(),
        };
        let registry = Registry::with_core();
        let lines = super::summary(&node, registry.get(&node.kind).unwrap());
        assert_eq!(lines, [Line::Names(vec!["…".to_owned(); super::OPTIONS])]);
    }
}
