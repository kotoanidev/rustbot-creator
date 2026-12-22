//! What can be wrong with a graph, for the "Problems" panel.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::template::TemplateError;
use crate::{NodeId, PinRef};

/// Something wrong in a graph, for the "Problems" panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The node it is about, if any.
    pub node: Option<NodeId>,
    /// What is wrong.
    pub kind: ProblemKind,
}

/// What is wrong in a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// The graph has no trigger node.
    NoTrigger,
    /// The graph has more than one trigger node.
    SeveralTriggers,
    /// A node's type is not registered, e.g. a plugin that is not installed.
    UnknownNodeType(String),
    /// A wire names a node or pin that does not exist.
    UnknownPin(PinRef),
    /// A wire starts at an input or ends at an output.
    WrongDirection(PinRef),
    /// A wire joins flow to data, or two different data types.
    KindMismatch {
        /// The output pin.
        from: PinRef,
        /// The input pin.
        to: PinRef,
    },
    /// A data input has more than one wire.
    SeveralSources(PinRef),
    /// The flow leads back to this node, so the run would never end. Going back through a
    /// click that "always works" is no loop: it starts a new run (D-097).
    Loop,
    /// A required form field is empty or missing.
    MissingProp(String),
    /// A command's name breaks Discord's rules: see [`valid_command_name`].
    BadCommandName,
    /// A field's text is longer than Discord takes, whatever its variables hold.
    TooLong {
        /// The form field.
        prop: String,
        /// The most characters it can have.
        max: usize,
    },
    /// An image's address does not start with `https://` or `http://`.
    BadUrl(String),
    /// A form field the node type does not have.
    UnknownProp(String),
    /// A form field holds the wrong kind of value.
    WrongPropType(String),
    /// A template does not parse.
    BadTemplate {
        /// The form field.
        prop: String,
        /// Why.
        error: TemplateError,
    },
    /// A template uses a variable or field that does not exist.
    UnknownVariable {
        /// The form field.
        prop: String,
        /// The path, e.g. `user.nmae`.
        path: String,
    },
    /// A field names a variable of another type, e.g. a text option where a user is needed.
    WrongVariableType {
        /// The form field.
        prop: String,
        /// The variable, e.g. `option.reason`.
        path: String,
    },
    /// A warning, which does not block Run: an action that needs `permission` can run
    /// without "Has permission?" checking the command author first (D-085).
    NoPermissionCheck {
        /// The permission, as a [`super::Choices::Permission`] value.
        permission: String,
    },
    /// A warning: after a click waited for that anyone may make, an action that needs
    /// `permission` runs for whoever clicked; a check of `user` checks who started it, not
    /// the clicker, and Discord's gate covers only the command (D-085, D-100).
    AnyoneCanClick {
        /// The permission, as a [`super::Choices::Permission`] value.
        permission: String,
    },
    /// A warning: a path through the command can end without "Reply", so Discord shows
    /// "The application did not respond" (D-089).
    NoReply,
    /// A warning: the first answer to a command, a click or a form comes after a wait that
    /// is longer than Discord's 3 seconds, so Discord refuses it (D-089, C-078).
    LateReply,
    /// The node does not work under this graph's trigger; it works under `allowed` (D-094).
    WrongTrigger {
        /// The trigger node types it works under.
        allowed: Vec<String>,
    },
    /// "Only the command author sees it" outside a command (D-086).
    PrivateOutsideCommand,
    /// A message has no text and no embed title or description (D-087).
    EmptyMessage,
    /// A colour field holds something other than `#RRGGBB`.
    BadColor(String),
    /// A number field holds something other than a number from above 0 to `max` (D-084).
    BadNumber {
        /// The form field.
        prop: String,
        /// The largest number allowed.
        max: u32,
    },
    /// A button or menu option breaks Discord's rules (D-098, D-099).
    BadComponent {
        /// The form field: `buttons` or `menu`.
        prop: String,
        /// Its position in the list, from 0.
        item: usize,
        /// What is wrong.
        problem: ComponentProblem,
    },
    /// "Only the command author can click" where no user started the graph (D-100).
    OnlyAuthorWithoutUser,
    /// "The event's message" where no message came with the event: outside "New message"
    /// and reactions, or after a click that always works (D-103).
    NoEventMessage,
    /// A memory variable the project does not declare (D-106).
    UnknownMemory(String),
    /// A form breaks Discord's rules (D-112).
    BadForm {
        /// The field's position from 0, or `None` for the title or the number of fields.
        field: Option<usize>,
        /// What is wrong.
        problem: FormProblem,
    },
    /// "Show form" after the bot did something other than a condition, or answered: a form
    /// must be the first answer to a command or click (D-113).
    FormNotFirst,
    /// "Reply" after a form nobody sent ("timeout"), when there is nothing to reply to.
    ReplyAfterClosedForm,
    /// A memory variable kept per server where no server is known, e.g. "Bot is ready".
    MemoryNeedsServer,
    /// A memory variable kept per user where no user is known and none is chosen.
    MemoryNeedsUser,
    /// A field that must hold a number, or a variable that is not a number for "Change by".
    NotANumber(String),
    /// "Ranking" of a variable that is not a number kept per user (D-122).
    RankingNotPerUser,
    /// A command option breaks Discord's rules.
    BadOption {
        /// Its position in the list, from 0.
        option: usize,
        /// What is wrong.
        problem: OptionProblem,
    },
    /// A "Custom code" node cannot call its function (D-176).
    BadCode {
        /// The input's position from 0, or `None` for the function's name.
        input: Option<usize>,
        /// What is wrong.
        problem: CodeProblem,
    },
}

/// What is wrong with a command option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionProblem {
    /// Not 1-32 lower-case letters, digits, `-` or `_`.
    Name,
    /// Another option has the same name.
    Duplicate,
    /// Not 1-100 characters.
    Description,
    /// A type an option cannot have.
    Type,
    /// A required option after an optional one, which Discord refuses.
    RequiredAfterOptional,
    /// More than 25 options; reported on the 26th.
    TooMany,
}

/// What breaks Discord's rules for a form (D-112).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormProblem {
    /// The title is over 45 characters.
    Title,
    /// No fields, or more than 5; reported on the sixth.
    Count,
    /// A name that is not a valid one, or used twice.
    Name,
    /// A label that is empty or over 45 characters.
    Label,
    /// A hint over 100 characters.
    Placeholder,
    /// A minimum or maximum that is not 0-4000 (1-4000 for the maximum), or a minimum
    /// above the maximum.
    Length,
}

/// What is wrong with a "Custom code" node (D-176).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeProblem {
    /// The function's name is not a Rust name.
    Function,
    /// An input's name is not a Rust name, is `ctx`, or is used twice.
    Name,
    /// An input's type cannot be passed.
    Type,
    /// An input's value does not give its type: no number, or not a variable of the type.
    Value,
}

/// What is wrong with a button or a menu option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentProblem {
    /// A button's label is not 1-80 characters, an option's not 1-100.
    Label,
    /// A link's address does not start with `https://` or `http://`.
    Url,
    /// Its id is not `b<number>` (a button) or `o<number>` (an option), or is taken.
    Id,
    /// More than 5 buttons or 25 options; reported on the first one too many.
    TooMany,
}

#[allow(clippy::too_many_lines)] // one arm per problem
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(node) = &self.node {
            write!(f, "{node}: ")?;
        }
        match &self.kind {
            ProblemKind::NoTrigger => f.write_str("the graph has no trigger"),
            ProblemKind::SeveralTriggers => f.write_str("the graph has more than one trigger"),
            ProblemKind::UnknownNodeType(id) => write!(f, "unknown node type {id:?}"),
            ProblemKind::UnknownPin(pin) => write!(f, "no pin {pin}"),
            ProblemKind::WrongDirection(pin) => write!(f, "pin {pin} points the wrong way"),
            ProblemKind::KindMismatch { from, to } => {
                write!(f, "{from} and {to} carry different things")
            }
            ProblemKind::SeveralSources(pin) => write!(f, "{pin} has more than one wire"),
            ProblemKind::Loop => f.write_str("the flow loops back to this node"),
            ProblemKind::MissingProp(prop) => write!(f, "{prop:?} is required"),
            ProblemKind::BadCommandName => {
                f.write_str("a command's name needs 1-32 lower-case letters, digits, - or _")
            }
            ProblemKind::TooLong { prop, max } => {
                write!(f, "{prop:?} is longer than {max} characters")
            }
            ProblemKind::BadUrl(prop) => {
                write!(f, "{prop:?} is not an address starting with https://")
            }
            ProblemKind::UnknownProp(prop) => write!(f, "unknown field {prop:?}"),
            ProblemKind::WrongPropType(prop) => write!(f, "{prop:?} holds the wrong kind of value"),
            ProblemKind::BadTemplate { prop, error } => write!(f, "{prop:?}: {error}"),
            ProblemKind::UnknownVariable { prop, path } => {
                write!(f, "{prop:?}: no variable {{{path}}}")
            }
            ProblemKind::WrongVariableType { prop, path } => {
                write!(f, "{prop:?}: {{{path}}} has the wrong type")
            }
            ProblemKind::NoReply => write!(f, "the command may end without a reply"),
            ProblemKind::LateReply => write!(f, "the reply comes after a wait of 3 seconds"),
            ProblemKind::AnyoneCanClick { permission } => write!(
                f,
                "anyone who clicks can make an action needing {permission} run"
            ),
            ProblemKind::EmptyMessage => write!(f, "the message has no text and no embed"),
            ProblemKind::WrongTrigger { allowed } => {
                write!(f, "the node works only under {}", allowed.join(", "))
            }
            ProblemKind::PrivateOutsideCommand => {
                write!(f, "only a command's reply can be seen by its author alone")
            }
            ProblemKind::BadColor(prop) => write!(f, "{prop:?} is not a colour like #5865F2"),
            ProblemKind::NoPermissionCheck { permission } => {
                write!(
                    f,
                    "an action needing {permission} runs without a permission check"
                )
            }
            ProblemKind::BadNumber { prop, max } => {
                write!(f, "{prop:?} is not a number above 0 and at most {max}")
            }
            ProblemKind::BadComponent {
                prop,
                item,
                problem,
            } => {
                let why = match problem {
                    ComponentProblem::Label => "the label is empty or too long",
                    ComponentProblem::Url => "a link needs an address starting with https://",
                    ComponentProblem::Id => "its id is not unique or not like b1 or o1",
                    ComponentProblem::TooMany => "a message has at most 5 buttons and 25 options",
                };
                write!(f, "{prop:?} {}: {why}", item + 1)
            }
            ProblemKind::OnlyAuthorWithoutUser => {
                f.write_str("only the author can click, but no user started this")
            }
            ProblemKind::NoEventMessage => f.write_str("this event comes with no message"),
            ProblemKind::UnknownMemory(name) => write!(f, "no memory variable {name:?}"),
            ProblemKind::BadForm { field, problem } => {
                write!(f, "the form breaks Discord's rules ({problem:?}")?;
                match field {
                    Some(field) => write!(f, " in field {})", field + 1),
                    None => f.write_str(")"),
                }
            }
            ProblemKind::FormNotFirst => {
                f.write_str("a form must be the first answer, with only conditions before it")
            }
            ProblemKind::ReplyAfterClosedForm => {
                f.write_str("nothing can be replied to after a form that was not sent")
            }
            ProblemKind::MemoryNeedsServer => {
                f.write_str("the variable is kept per server, and no server is known here")
            }
            ProblemKind::MemoryNeedsUser => {
                f.write_str("the variable is kept per user, and no user is known here")
            }
            ProblemKind::NotANumber(prop) => write!(f, "{prop:?} is not a number"),
            ProblemKind::RankingNotPerUser => {
                f.write_str("a ranking needs a number variable kept per user")
            }
            ProblemKind::BadOption { option, problem } => {
                let why = match problem {
                    OptionProblem::Name => "a name needs 1-32 lower-case letters, digits, - or _",
                    OptionProblem::Duplicate => "another option has this name",
                    OptionProblem::Description => "a description needs 1-100 characters",
                    OptionProblem::Type => "an option cannot have this type",
                    OptionProblem::RequiredAfterOptional => {
                        "a required option must come before the optional ones"
                    }
                    OptionProblem::TooMany => "a command has at most 25 options",
                };
                write!(f, "option {}: {why}", option + 1)
            }
            ProblemKind::BadCode { input, problem } => {
                let why = match problem {
                    CodeProblem::Function => "the function needs a Rust name like give_points",
                    CodeProblem::Name => "an input needs its own Rust name, other than ctx",
                    CodeProblem::Type => "an input cannot have this type",
                    CodeProblem::Value => "the value does not give the input's type",
                };
                match input {
                    Some(input) => write!(f, "input {}: {why}", input + 1),
                    None => f.write_str(why),
                }
            }
        }
    }
}
