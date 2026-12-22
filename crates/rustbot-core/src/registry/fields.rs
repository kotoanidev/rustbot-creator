//! What the fields of the core nodes hold: a command's options, a form's fields, buttons,
//! menus and the inputs of custom code, and the names Discord and Rust allow.

use serde::{Deserialize, Serialize};

use super::DataType;
use crate::Node;

/// Whether a role or channel field's value is an ID rather than a variable: 17-20 digits
/// that fit a Discord ID (D-080, D-088).
#[must_use]
pub fn is_id(value: &str) -> bool {
    (17..=20).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok_and(|id| id != 0)
}

/// An option of a slash command, which users fill in, as stored in the graph file (D-076).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandOption {
    /// Its name, which is also the variable `{option.<name>}`.
    pub name: String,
    /// What users enter: one of [`CommandOption::TYPES`].
    #[serde(rename = "type")]
    pub ty: DataType,
    /// The hint Discord shows.
    pub description: String,
    /// Whether users must fill it in.
    #[serde(default)]
    pub required: bool,
}

impl CommandOption {
    /// The types an option can have.
    pub const TYPES: [DataType; 6] = [
        DataType::Text,
        DataType::Number,
        DataType::Bool,
        DataType::User,
        DataType::Channel,
        DataType::Role,
    ];

    /// The options stored in a form field, or none if it holds something else.
    #[must_use]
    pub fn list(value: Option<&serde_json::Value>) -> Vec<Self> {
        value
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }
}

/// A text field of a form (D-112), as stored in the graph file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormField {
    /// Read as `{field.<name>}` (D-114), with the rules of a command option's name.
    pub name: String,
    /// What users see above it: 1-45 characters.
    pub label: String,
    /// A paragraph rather than one line.
    #[serde(default)]
    pub long: bool,
    /// Whether it must be filled in.
    #[serde(default)]
    pub required: bool,
    /// Grey text in the empty field: at most 100 characters.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub placeholder: String,
    /// The fewest characters it takes, 0-4000; empty for no limit.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub min: String,
    /// The most characters it takes, 1-4000; empty for Discord's 4000.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub max: String,
}

impl FormField {
    /// The fields stored in a form field, or none if it holds something else.
    #[must_use]
    pub fn list(value: Option<&serde_json::Value>) -> Vec<Self> {
        value
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    /// `min` or `max` as a number; `None` when empty, `Some(None)` when it is no length.
    #[must_use]
    pub fn length(text: &str) -> Option<Option<u16>> {
        let text = text.trim();
        (!text.is_empty()).then(|| text.parse().ok().filter(|n| *n <= 4000))
    }
}

/// An input of a "Custom code" function (D-176), as stored in the graph file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeInput {
    /// The function's parameter, a Rust name.
    pub name: String,
    /// Its type: text or a number from a template, or a user, channel or role from a
    /// variable, or the server the graph runs on.
    #[serde(rename = "type")]
    pub ty: DataType,
    /// A template for text and numbers, a variable such as `{option.target}` (or an ID for
    /// a channel or role), and nothing for the server.
    #[serde(default)]
    pub value: String,
}

impl CodeInput {
    /// The types an input can have, in the order a form lists them.
    pub const TYPES: [DataType; 6] = [
        DataType::Text,
        DataType::Number,
        DataType::User,
        DataType::Channel,
        DataType::Role,
        DataType::Server,
    ];

    /// The inputs stored in a field, or none if it holds something else.
    #[must_use]
    pub fn list(value: Option<&serde_json::Value>) -> Vec<Self> {
        value
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    /// A user, channel or role input's variable, without its braces.
    #[must_use]
    pub fn variable(&self) -> &str {
        let value = self.value.trim();
        value
            .strip_prefix('{')
            .and_then(|v| v.strip_suffix('}'))
            .unwrap_or(value)
            .trim()
    }
}

/// Whether `name` can be a Rust function or parameter of the user's code: lower-case
/// letters, digits and `_`, not starting with a digit, and not a keyword.
#[must_use]
pub fn is_rust_name(name: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
        "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
        "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
        "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type",
        "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
    ];
    let mut bytes = name.bytes();
    name.len() <= 64
        && name != "_"
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b == b'_')
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !KEYWORDS.contains(&name)
}

/// A button under a message, as stored in the graph file (D-098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    /// Its output pin: `b1`, `b2`, …, kept when other buttons go.
    pub id: String,
    /// The text on it.
    pub label: String,
    /// Its colour, or a link.
    pub style: ButtonStyle,
    /// For a link: the address it opens.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

impl Button {
    /// The buttons stored in a form field, or none if it holds something else.
    #[must_use]
    pub fn list(value: Option<&serde_json::Value>) -> Vec<Self> {
        value
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }
}

/// A button's colour, as Discord names them, or a link, which has no output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ButtonStyle {
    /// Blurple.
    Primary,
    /// Grey.
    Secondary,
    /// Green.
    Success,
    /// Red.
    Danger,
    /// Opens an address.
    Link,
}

impl ButtonStyle {
    /// Every style, in the order a form lists them.
    pub const ALL: [Self; 5] = [
        Self::Primary,
        Self::Secondary,
        Self::Success,
        Self::Danger,
        Self::Link,
    ];
}

/// An option of a message's select menu, as stored in the graph file (D-099).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuOption {
    /// Its output pin: `o1`, `o2`, …, kept when other options go.
    pub id: String,
    /// The text users pick.
    pub label: String,
}

impl MenuOption {
    /// The options stored in a form field, or none if it holds something else.
    #[must_use]
    pub fn list(value: Option<&serde_json::Value>) -> Vec<Self> {
        value
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }
}

/// The ids of a message node's buttons and menu options that have an output (D-098,
/// D-099); links have none.
#[must_use]
pub fn click_items(node: &Node) -> Vec<String> {
    let buttons = Button::list(node.props.get("buttons"))
        .into_iter()
        .filter(|button| button.style != ButtonStyle::Link)
        .map(|button| button.id);
    let options = MenuOption::list(node.props.get("menu"))
        .into_iter()
        .map(|option| option.id);
    buttons.chain(options).collect()
}

/// Whether a message node waits for the click in the same handler (D-097).
#[must_use]
pub fn waits_for_click(node: &Node) -> bool {
    node.props
        .get("wait")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|wait| !wait.trim().is_empty())
}

/// Whether `name` can be a slash command's name: the same rule as an option's (D-092).
#[must_use]
pub fn valid_command_name(name: &str) -> bool {
    valid_option_name(name)
}

/// Whether `name` may name a memory variable (D-106): as a command's name, so it reads
/// well in `{memory.<name>}` and never holds a `.`.
#[must_use]
pub fn valid_memory_name(name: &str) -> bool {
    valid_option_name(name)
}

/// Whether `name` may name a command's option or a form's field: 1-32 lower-case letters
/// (or letters without case), digits, `-` or `_`, as Discord asks.
#[must_use]
pub fn valid_option_name(name: &str) -> bool {
    (1..=32).contains(&name.chars().count())
        && name.chars().all(|c| {
            c == '-' || c == '_' || c.is_numeric() || (c.is_alphabetic() && !c.is_uppercase())
        })
}
