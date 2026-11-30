//! The built-in `core.` node types.

use crate::registry::{
    Category, Choices, DataType, Direction, NodeType, Pin, PinKind, Prop, PropKind, Variable,
};

pub(crate) fn all() -> Vec<NodeType> {
    vec![
        slash_command(),
        event("core.member_join", &["user", "server"], &["GUILD_MEMBERS"]),
        event("core.member_leave", &["user", "server"], &["GUILD_MEMBERS"]),
        message_event(),
        event("core.ready", &[], &[]),
        event(
            "core.reaction_add",
            &["user", "channel", "server", "emoji"],
            &["GUILD_MESSAGE_REACTIONS"],
        ),
        event(
            "core.reaction_remove",
            &["user", "channel", "server", "emoji"],
            &["GUILD_MESSAGE_REACTIONS"],
        ),
        reply(),
        send_message(),
        delete_message(),
        has_permission(),
        has_role(),
        compare(),
        ban(),
        kick(),
        timeout(),
        role_action("core.add_role"),
        role_action("core.remove_role"),
        send_dm(),
        message_action("core.react", vec![text("emoji", true)]),
        message_action("core.pin", Vec::new()),
        message_action("core.unpin", Vec::new()),
        edit_message(),
        moderation(
            "core.set_nickname",
            "manage_nicknames",
            // Empty: back to the user's own name.
            vec![prop("nickname", PropKind::Text { templates: true }, false)],
        ),
        wait(),
        memory_node("core.memory_set", vec![text_template("value", false)]),
        memory_node("core.memory_change", vec![text_template("amount", true)]),
        memory_node("core.memory_reset", Vec::new()),
        show_form(),
        create_channel(),
        delete(
            "core.delete_channel",
            "channel",
            DataType::Channel,
            "manage_channels",
        ),
        create_thread(),
        add_to_thread(),
        create_role(),
        delete("core.delete_role", "role", DataType::Role, "manage_roles"),
        ranking(),
        random(),
        cooldown(),
        custom_code(),
    ]
}

/// "Random number" (D-213): a whole number from `min` to `max`, both included, as
/// `{random}` for the nodes after it.
fn random() -> NodeType {
    NodeType {
        id: "core.random".to_owned(),
        category: Category::Data,
        pins: vec![flow("run", Direction::In), flow("then", Direction::Out)],
        props: vec![text_template("min", true), text_template("max", true)],
        provides: vec![var("random", DataType::Number)],
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// "Cooldown" (D-213): "then" at most once every `minutes`, else "waiting". The time is
/// kept in a number memory variable, whose scope is the cooldown's; `{cooldown}` is the
/// minutes left, 0 on "then".
fn cooldown() -> NodeType {
    NodeType {
        id: "core.cooldown".to_owned(),
        category: Category::Logic,
        pins: vec![
            flow("run", Direction::In),
            flow("then", Direction::Out),
            flow("waiting", Direction::Out),
        ],
        props: vec![
            prop("variable", PropKind::Memory, true),
            prop("user", PropKind::Variable(DataType::User), false),
            prop("minutes", PropKind::Number { max: 43_200 }, true),
        ],
        provides: vec![var("cooldown", DataType::Number)],
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// "Custom code" (D-176): calls a function of the user's own code in `src/` with the
/// inputs, and keeps its result as `{code.<function>}`.
fn custom_code() -> NodeType {
    NodeType {
        id: "core.custom_code".to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props: vec![
            text("function", false),
            prop("inputs", PropKind::CodeInputs, false),
            prop("result", PropKind::Choice(Choices::CodeResult), true),
        ],
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// "Create channel" (D-119–D-121): a text channel, in a category if one is given, seen as
/// the category or only by a chosen user, a chosen role and the bot. It is
/// `created_channel` after it.
fn create_channel() -> NodeType {
    NodeType {
        id: "core.create_channel".to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props: vec![
            text("name", true),
            prop("category", PropKind::Variable(DataType::Channel), false),
            prop(
                "visibility",
                PropKind::Choice(Choices::ChannelVisibility),
                true,
            ),
            prop("user", PropKind::Variable(DataType::User), false),
            prop("role", PropKind::Variable(DataType::Role), false),
            text_template("reason", false),
        ],
        provides: vec![var("created_channel", DataType::Channel)],
        intents: Vec::new(),
        permission: Some("manage_channels".to_owned()),
        triggers: Vec::new(),
    }
}

/// Deletes a channel or a role (D-119), with a reason for the audit log.
fn delete(id: &str, field: &str, ty: DataType, permission: &str) -> NodeType {
    NodeType {
        id: id.to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props: vec![
            prop(field, PropKind::Variable(ty), true),
            text_template("reason", false),
        ],
        provides: Vec::new(),
        intents: Vec::new(),
        permission: Some(permission.to_owned()),
        triggers: Vec::new(),
    }
}

/// "Create thread" (D-119): from the last message the bot sent or the event's, or without
/// one in a channel. It is `created_thread` after it (D-120). Members may start threads by
/// default, so no permission is checked.
fn create_thread() -> NodeType {
    NodeType {
        id: "core.create_thread".to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props: vec![
            text("name", true),
            prop("message", PropKind::Choice(Choices::ThreadStart), true),
            // Needed when it starts in a channel; validation checks that.
            prop("channel", PropKind::Variable(DataType::Channel), false),
            text_template("reason", false),
        ],
        provides: vec![var("created_thread", DataType::Channel)],
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// "Add to thread" (D-119). The bot may see private threads its users cannot, so it needs
/// "Manage threads" unless the thread is the public one just created (C-030).
fn add_to_thread() -> NodeType {
    NodeType {
        id: "core.add_to_thread".to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props: vec![
            prop("thread", PropKind::Variable(DataType::Channel), true),
            prop("user", PropKind::Variable(DataType::User), true),
        ],
        provides: Vec::new(),
        intents: Vec::new(),
        permission: Some("manage_threads".to_owned()),
        triggers: Vec::new(),
    }
}

/// "Create role" (D-119): a role with a name and a colour. It is `created_role` after it
/// (D-120).
fn create_role() -> NodeType {
    NodeType {
        id: "core.create_role".to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props: vec![
            text("name", true),
            prop("color", PropKind::Color, false),
            text_template("reason", false),
        ],
        provides: vec![var("created_role", DataType::Role)],
        intents: Vec::new(),
        permission: Some("manage_roles".to_owned()),
        triggers: Vec::new(),
    }
}

/// "Ranking" (D-122): the users with the most of a number variable, as `{ranking}` lines.
/// Empty "count" lists 10.
fn ranking() -> NodeType {
    NodeType {
        id: "core.ranking".to_owned(),
        category: Category::Data,
        pins: vec![flow("run", Direction::In), flow("then", Direction::Out)],
        props: vec![
            prop("variable", PropKind::Memory, true),
            prop("count", PropKind::Number { max: 25 }, false),
        ],
        provides: vec![var("ranking", DataType::Text)],
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// A node changing a memory variable (D-108): which one, whose value (the user who started
/// this when empty), then `extra`.
fn memory_node(id: &str, extra: Vec<Prop>) -> NodeType {
    let mut props = vec![
        prop("variable", PropKind::Memory, true),
        prop("user", PropKind::Variable(DataType::User), false),
    ];
    props.extend(extra);
    NodeType {
        id: id.to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props,
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

fn text_template(name: &str, required: bool) -> Prop {
    prop(name, PropKind::Text { templates: true }, required)
}

/// Sends a private message to a user (D-102), with the form of "Send to a channel". It may
/// fail, e.g. when the user does not take DMs.
fn send_dm() -> NodeType {
    let mut props = vec![prop("user", PropKind::Variable(DataType::User), true)];
    props.extend(message(Vec::new()));
    NodeType {
        id: "core.send_dm".to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props,
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// An action on a message: the event's or the last one the bot sent (D-103).
fn message_action(id: &str, extra: Vec<Prop>) -> NodeType {
    let mut props = vec![prop(
        "message",
        PropKind::Choice(Choices::MessageTarget),
        true,
    )];
    props.extend(extra);
    NodeType {
        id: id.to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props,
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// New text and embed for a message the bot sent (D-102).
fn edit_message() -> NodeType {
    let template = |name| prop(name, PropKind::Text { templates: true }, false);
    message_action(
        "core.edit_message",
        vec![
            template("content"),
            template("embed_title"),
            template("embed_description"),
            prop("embed_color", PropKind::Color, false),
            template("embed_image"),
            template("embed_footer"),
        ],
    )
}

/// Waits, then goes on (D-102). At most 15 minutes, as long as a command can still reply.
fn wait() -> NodeType {
    NodeType {
        id: "core.wait".to_owned(),
        category: Category::Logic,
        pins: vec![flow("run", Direction::In), flow("then", Direction::Out)],
        props: vec![prop("seconds", PropKind::Number { max: 900 }, true)],
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// "Show form" (D-111-D-114): a modal with text fields, waited for up to 15 minutes; "then"
/// once it is sent, "timeout" if not. Empty "wait" waits the longest.
fn show_form() -> NodeType {
    NodeType {
        id: "core.show_form".to_owned(),
        category: Category::Action,
        pins: vec![
            flow("run", Direction::In),
            flow("then", Direction::Out),
            flow("timeout", Direction::Out),
        ],
        props: vec![
            prop("title", PropKind::Text { templates: false }, true),
            prop("fields", PropKind::FormFields, false),
            prop("wait", PropKind::Number { max: 15 }, false),
        ],
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: vec!["core.slash_command".to_owned(), "core.click".to_owned()],
    }
}

/// "run" in, "then" out, and "error" when Discord refuses (D-082).
fn fallible_pins() -> Vec<Pin> {
    vec![
        flow("run", Direction::In),
        flow("then", Direction::Out),
        flow("error", Direction::Out),
    ]
}

fn slash_command() -> NodeType {
    NodeType {
        id: "core.slash_command".to_owned(),
        category: Category::Trigger,
        pins: vec![flow("then", Direction::Out)],
        props: vec![
            text("name", false),
            text("description", false),
            prop("options", PropKind::Options, false),
        ],
        provides: vec![
            var("user", DataType::User),
            var("channel", DataType::Channel),
            var("server", DataType::Server),
        ],
        // Interactions arrive whatever the intents are.
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// An event trigger (D-091): its graph runs when the event comes, with `provides` filled
/// in from it. `emoji` and `message` are text; the others have the usual fields.
fn event(id: &str, provides: &[&str], intents: &[&str]) -> NodeType {
    let provides = provides
        .iter()
        .map(|&name| {
            let ty = match name {
                "user" => DataType::User,
                "channel" => DataType::Channel,
                "server" => DataType::Server,
                _ => DataType::Text,
            };
            var(name, ty)
        })
        .collect();
    NodeType {
        id: id.to_owned(),
        category: Category::Trigger,
        pins: vec![flow("then", Direction::Out)],
        props: Vec::new(),
        provides,
        intents: intents.iter().map(|&i| i.to_owned()).collect(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// "New message": skips bots unless "Also messages from bots" is on, and always the bot
/// itself (D-093). Reading the text needs the Message Content intent (D-095).
fn message_event() -> NodeType {
    let mut node = event(
        "core.message",
        &["user", "channel", "server", "message"],
        &["GUILD_MESSAGES", "MESSAGE_CONTENT"],
    );
    node.props = vec![prop("include_bots", PropKind::Bool, false)];
    node
}

/// Deletes the message of a "New message" graph (D-094).
fn delete_message() -> NodeType {
    NodeType {
        id: "core.delete_message".to_owned(),
        category: Category::Action,
        pins: vec![flow("run", Direction::In), flow("then", Direction::Out)],
        props: Vec::new(),
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: vec!["core.message".to_owned()],
    }
}

fn reply() -> NodeType {
    NodeType {
        id: "core.reply".to_owned(),
        category: Category::Action,
        pins: vec![flow("run", Direction::In), flow("then", Direction::Out)],
        props: message(vec![prop("private", PropKind::Bool, false)]),
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        // A command's reply, a reply to the message (D-094), or to a click (D-097).
        triggers: vec![
            "core.slash_command".to_owned(),
            "core.message".to_owned(),
            "core.click".to_owned(),
        ],
    }
}

/// Sends a message to a channel (D-073): one of the command's, an option, or an ID (D-088).
fn send_message() -> NodeType {
    let mut props = vec![prop("channel", PropKind::Variable(DataType::Channel), true)];
    props.extend(message(Vec::new()));
    NodeType {
        id: "core.send_message".to_owned(),
        category: Category::Action,
        pins: vec![flow("run", Direction::In), flow("then", Direction::Out)],
        props,
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

/// A message's fields: its text, `extra`, the embed (D-079, D-087), then its buttons and
/// select menu (D-097–D-100). The form groups the `embed_…` fields and the click fields into
/// sections, and the message needs text or an embed.
fn message(extra: Vec<Prop>) -> Vec<Prop> {
    let template = |name| prop(name, PropKind::Text { templates: true }, false);
    let mut props = vec![template("content")];
    props.extend(extra);
    props.extend([
        template("embed_title"),
        template("embed_description"),
        prop("embed_color", PropKind::Color, false),
        template("embed_image"),
        template("embed_footer"),
        prop("buttons", PropKind::Buttons, false),
        prop("menu", PropKind::MenuOptions, false),
        prop(
            "menu_placeholder",
            PropKind::Text { templates: false },
            false,
        ),
        // A day at most: the handler waits that long.
        prop("wait", PropKind::Number { max: 1440 }, false),
        prop("only_author", PropKind::Bool, false),
        prop("not_yours", PropKind::Text { templates: false }, false),
    ]);
    props
}

/// A condition (D-077): it runs, and continues at "yes" or "no".
fn condition(id: &str, props: Vec<Prop>) -> NodeType {
    NodeType {
        id: id.to_owned(),
        category: Category::Logic,
        pins: vec![
            flow("run", Direction::In),
            flow("yes", Direction::Out),
            flow("no", Direction::Out),
        ],
        props,
        provides: Vec::new(),
        intents: Vec::new(),
        permission: None,
        triggers: Vec::new(),
    }
}

fn has_permission() -> NodeType {
    let mut node = condition(
        "core.has_permission",
        vec![
            prop("user", PropKind::Variable(DataType::User), true),
            prop("permission", PropKind::Choice(Choices::Permission), true),
        ],
    );
    // Discord sends a member's permissions with interactions only: commands and clicks.
    node.triggers = vec!["core.slash_command".to_owned(), "core.click".to_owned()];
    node
}

fn has_role() -> NodeType {
    condition(
        "core.has_role",
        vec![
            prop("user", PropKind::Variable(DataType::User), true),
            prop("role", PropKind::Variable(DataType::Role), true),
        ],
    )
}

fn compare() -> NodeType {
    condition(
        "core.compare",
        vec![
            text("left", true),
            prop("operator", PropKind::Choice(Choices::Comparison), true),
            prop("right", PropKind::Text { templates: true }, false),
        ],
    )
}

/// A moderation action (D-073): it continues at "then", or at "error" if Discord refused
/// (D-082). Each takes the user it acts on and a reason for the audit log.
fn moderation(id: &str, permission: &str, mut props: Vec<Prop>) -> NodeType {
    props.insert(0, prop("user", PropKind::Variable(DataType::User), true));
    props.push(prop("reason", PropKind::Text { templates: true }, false));
    NodeType {
        id: id.to_owned(),
        category: Category::Action,
        pins: fallible_pins(),
        props,
        provides: Vec::new(),
        intents: Vec::new(),
        permission: Some(permission.to_owned()),
        triggers: Vec::new(),
    }
}

fn ban() -> NodeType {
    moderation(
        "core.ban",
        "ban_members",
        vec![prop(
            "delete_messages",
            PropKind::Choice(Choices::DeleteMessages),
            true,
        )],
    )
}

fn kick() -> NodeType {
    moderation("core.kick", "kick_members", Vec::new())
}

fn timeout() -> NodeType {
    moderation(
        "core.timeout",
        "moderate_members",
        // Discord's longest timeout: 28 days.
        vec![prop("minutes", PropKind::Number { max: 40_320 }, true)],
    )
}

fn role_action(id: &str) -> NodeType {
    moderation(
        id,
        "manage_roles",
        vec![prop("role", PropKind::Variable(DataType::Role), true)],
    )
}

fn prop(name: &str, kind: PropKind, required: bool) -> Prop {
    Prop {
        name: name.to_owned(),
        kind,
        required,
    }
}

fn flow(name: &str, direction: Direction) -> Pin {
    Pin {
        name: name.to_owned(),
        direction,
        kind: PinKind::Flow,
    }
}

/// A required text field.
fn text(name: &str, templates: bool) -> Prop {
    Prop {
        name: name.to_owned(),
        kind: PropKind::Text { templates },
        required: true,
    }
}

fn var(name: &str, ty: DataType) -> Variable {
    Variable {
        name: name.to_owned(),
        ty,
    }
}
