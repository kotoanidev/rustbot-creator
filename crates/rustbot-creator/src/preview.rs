//! "Preview in Discord" (D-224): a message node's message, or a command, as Discord shows
//! it, with examples in place of the variables: "Banned @Sam." for
//! "Banned {option.target.mention}.".

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Div, FontStyle, FontWeight, HighlightStyle, Hsla, IntoElement,
    ParentElement as _, StrikethroughStyle, Styled as _, StyledText, UnderlineStyle, div, px, rgb,
    rgba,
};
use rustbot_core::registry::{Button, ButtonStyle, CommandOption, DataType, MenuOption};
use rustbot_core::template::{Segment, parse};
use rustbot_core::{Graph, Node};
use serde_json::Value;

use crate::i18n::{t, t_with};
use crate::ui::SMALL;

mod markdown;

use markdown::{Look, Rules};

/// The node types that send or change a message.
const MESSAGES: [&str; 4] = [
    "core.reply",
    "core.send_message",
    "core.send_dm",
    "core.edit_message",
];

/// The fields of a message with text in them, in the order Discord shows them.
const TEXTS: [&str; 4] = [
    "content",
    "embed_title",
    "embed_description",
    "embed_footer",
];

/// Whether `node` has a preview.
pub(crate) fn has_preview(node: &Node) -> bool {
    MESSAGES.contains(&node.kind.as_str()) || node.kind == "core.slash_command"
}

/// Discord's colours, in its dark or light theme.
struct Palette {
    bg: Hsla,
    text: Hsla,
    name: Hsla,
    muted: Hsla,
    mention: Hsla,
    mention_text: Hsla,
    embed: Hsla,
    edge: Hsla,
    command: Hsla,
    field: Hsla,
    grey: Hsla,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: rgb(0x0031_3338).into(),
                text: rgb(0x00db_dee1).into(),
                name: rgb(0x00f2_f3f5).into(),
                muted: rgb(0x0094_9ba4).into(),
                mention: rgba(0x5865_f24d).into(),
                mention_text: rgb(0x00c9_cdfb).into(),
                embed: rgb(0x002b_2d31).into(),
                edge: rgb(0x001e_1f22).into(),
                command: rgb(0x0000_a8fc).into(),
                field: rgb(0x001e_1f22).into(),
                grey: rgb(0x004e_5058).into(),
            }
        } else {
            Self {
                bg: rgb(0x00ff_ffff).into(),
                text: rgb(0x0031_3338).into(),
                name: rgb(0x0006_0607).into(),
                muted: rgb(0x005c_5e66).into(),
                mention: rgba(0x5865_f226).into(),
                mention_text: rgb(0x0050_5cdc).into(),
                embed: rgb(0x00f2_f3f5).into(),
                edge: rgb(0x00e3_e5e8).into(),
                command: rgb(0x0000_6ce7).into(),
                field: rgb(0x00eb_ebed).into(),
                grey: rgb(0x006d_6f78).into(),
            }
        }
    }
}

/// What a variable shows as.
#[derive(Debug, PartialEq, Eq)]
enum Example {
    /// A mention, as Discord draws it: "@Sam", "#general".
    Mention(String),
    /// A name in plain text.
    Text(String),
    /// A value the preview cannot guess, shown by its path.
    Unknown(String),
}

/// The examples for a graph's variables: the command's author, its options, the server
/// and the channel.
struct Examples {
    options: Vec<CommandOption>,
}

impl Examples {
    fn new(graph: &Graph) -> Self {
        let options = command(graph).map_or_else(Vec::new, |node| {
            CommandOption::list(node.props.get("options"))
        });
        Self { options }
    }

    /// Who or what `path` starts with, and the sign of its mention.
    fn subject(&self, path: &[String]) -> Option<(String, &'static str)> {
        match path.first()?.as_str() {
            "user" => Some((t("preview-author"), "@")),
            "server" => Some((t("preview-server"), "")),
            "channel" => Some((t("preview-channel"), "#")),
            "option" => {
                let name = path.get(1)?;
                let option = self.options.iter().find(|option| &option.name == name)?;
                match option.ty {
                    // Each user option is another person.
                    DataType::User => {
                        let nth = self
                            .options
                            .iter()
                            .take_while(|other| &other.name != name)
                            .filter(|other| other.ty == DataType::User)
                            .count();
                        let people = t("preview-people");
                        let people: Vec<&str> = people.split(", ").collect();
                        Some((people[nth % people.len()].to_owned(), "@"))
                    }
                    DataType::Channel => Some((t("preview-channel"), "#")),
                    DataType::Role => Some((t("preview-role"), "@")),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn example(&self, path: &[String]) -> Example {
        let field = if path.first().map(String::as_str) == Some("option") {
            path.get(2)
        } else {
            path.get(1)
        };
        match (self.subject(path), field.map(String::as_str)) {
            (Some((name, sign)), Some("mention")) => Example::Mention(format!("{sign}{name}")),
            (Some((name, _)), Some("name" | "username" | "display_name" | "global_name")) => {
                Example::Text(name)
            }
            _ => Example::Unknown(path.join(".")),
        }
    }

    /// "target = @Sam" for each option a text names by an example.
    fn used(&self, node: &Node) -> Vec<String> {
        let mut used: Vec<String> = Vec::new();
        for prop in TEXTS {
            let text = node.props.get(prop).and_then(Value::as_str).unwrap_or("");
            for segment in parse(text).unwrap_or_default() {
                let Segment::Var(path) = segment else {
                    continue;
                };
                let (Some("option"), Some(name)) = (path.first().map(String::as_str), path.get(1))
                else {
                    continue;
                };
                if let Some((example, sign)) = self.subject(&path) {
                    let line = format!("{name} = {sign}{example}");
                    if !used.contains(&line) {
                        used.push(line);
                    }
                }
            }
        }
        used
    }
}

fn command(graph: &Graph) -> Option<&Node> {
    graph
        .nodes
        .values()
        .find(|node| node.kind == "core.slash_command")
}

/// The first of the characters that stand for a text's variables while its markdown is
/// read, so that `**{user.name}**` is bold and a `_` in a variable's name is no mark. They
/// are private ones, which nobody types.
const VARIABLES: u32 = 0x000f_0000;

/// `template` with examples in place of its variables and Discord's markdown drawn,
/// wrapping as one paragraph.
fn rich(template: &str, rules: Rules, examples: &Examples, palette: &Palette, edited: bool) -> Div {
    let (source, variables) = with_placeholders(template);
    let mut text = String::new();
    let mut highlights = Vec::new();
    let mut push = |text: &mut String, part: &str, style: HighlightStyle| {
        let start = text.len();
        text.push_str(part);
        if style != HighlightStyle::default() {
            highlights.push((start..text.len(), style));
        }
    };
    for (piece, look) in markdown::pieces(&source, rules) {
        let style = highlight(look, palette);
        let variable = |c: char| {
            let ix = u32::from(c).checked_sub(VARIABLES)?;
            variables.get(usize::try_from(ix).ok()?)
        };
        let mut rest = piece.as_str();
        while let Some((at, c, path)) = rest
            .char_indices()
            .find_map(|(at, c)| Some((at, c, variable(c)?)))
        {
            push(&mut text, &rest[..at], style);
            rest = &rest[at + c.len_utf8()..];
            match examples.example(path) {
                Example::Mention(mention) => push(
                    &mut text,
                    &mention,
                    HighlightStyle {
                        color: Some(palette.mention_text),
                        background_color: Some(palette.mention),
                        font_weight: style.font_weight.or(Some(FontWeight::MEDIUM)),
                        ..style
                    },
                ),
                Example::Text(name) => push(&mut text, &name, style),
                Example::Unknown(path) => push(
                    &mut text,
                    &format!("{{{path}}}"),
                    HighlightStyle {
                        color: Some(palette.muted),
                        ..style
                    },
                ),
            }
        }
        push(&mut text, rest, style);
    }
    if edited {
        push(
            &mut text,
            &format!(" {}", t("preview-edited")),
            HighlightStyle {
                color: Some(palette.muted),
                ..HighlightStyle::default()
            },
        );
    }
    crate::emoji::styled(
        StyledText::new(text.clone()).with_highlights(highlights),
        &text,
    )
}

/// `template` with a character of [`VARIABLES`] for each variable, and their paths. A
/// broken template, which Problems explains, stays as typed.
fn with_placeholders(template: &str) -> (String, Vec<Vec<String>>) {
    let Ok(segments) = parse(template) else {
        return (template.to_owned(), Vec::new());
    };
    let (mut source, mut variables) = (String::new(), Vec::new());
    for segment in segments {
        match segment {
            Segment::Text(part) => source.push_str(&part),
            Segment::Var(path) => {
                let sign = u32::try_from(variables.len())
                    .ok()
                    .and_then(|ix| char::from_u32(VARIABLES + ix));
                source.extend(sign);
                variables.push(path);
            }
        }
    }
    (source, variables)
}

/// How Discord draws `look`.
fn highlight(look: Look, palette: &Palette) -> HighlightStyle {
    HighlightStyle {
        color: if look.link {
            Some(palette.command)
        } else {
            look.muted.then_some(palette.muted)
        },
        font_weight: look.bold.then_some(FontWeight::BOLD),
        font_style: look.italic.then_some(FontStyle::Italic),
        background_color: if look.code {
            Some(palette.field)
        } else {
            look.spoiler.then_some(palette.grey.opacity(0.4))
        },
        underline: look.underline.then(|| UnderlineStyle {
            thickness: px(1.),
            ..UnderlineStyle::default()
        }),
        strikethrough: look.strike.then(|| StrikethroughStyle {
            thickness: px(1.),
            ..StrikethroughStyle::default()
        }),
        fade_out: None,
    }
}

/// The bot's round picture.
fn avatar(size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(0x0058_65f2))
        .flex()
        .items_center()
        .justify_center()
        .child(
            Icon::new(IconName::Bot)
                .with_size(px(size * 0.55))
                .text_color(rgb(0x00ff_ffff)),
        )
}

/// A frame like a Discord channel's, in the app's border.
fn frame(palette: &Palette, cx: &App) -> gpui_kit::Div {
    v_flex()
        .p(px(12.))
        .gap(px(4.))
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(palette.bg)
        .text_color(palette.text)
}

/// A message node's message as Discord shows it, with the example values under it
/// (D-224). `bot` is the bot's name.
pub(crate) fn message(node: &Node, graph: &Graph, bot: &str, cx: &App) -> AnyElement {
    let palette = Palette::new(cx.theme().mode.is_dark());
    let examples = Examples::new(graph);
    let text = |prop: &str| {
        node.props
            .get(prop)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    // A reply to a command shows who used it, as Discord does.
    // shortcut: a reply that only a click leads to shows it too; tell them apart when the
    // registry offers a node's contexts.
    let used = command(graph)
        .and_then(|command| command.props.get("name")?.as_str())
        .filter(|_| node.kind == "core.reply")
        .map(|name| {
            h_flex()
                .gap(px(4.))
                .pl(px(20.))
                .text_size(SMALL)
                .text_color(palette.muted)
                .child(div().size(px(14.)).rounded_full().bg(rgb(0x008a_6f5c)))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.name)
                        .child(t("preview-author")),
                )
                .child(t("preview-used"))
                .child(div().text_color(palette.command).child(format!("/{name}")))
        });
    let content = text("content");
    let edited = node.kind == "core.edit_message";
    let body = v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(
            h_flex()
                .gap(px(4.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.name)
                        .child(bot.to_owned()),
                )
                .child(
                    div()
                        .px(px(4.))
                        .rounded(px(3.))
                        .bg(rgb(0x0058_65f2))
                        .text_color(rgb(0x00ff_ffff))
                        .text_size(gpui_kit::rems(10. / 13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t("preview-app")),
                ),
        )
        .children(
            (!content.is_empty()).then(|| rich(&content, Rules::Full, &examples, &palette, edited)),
        )
        .children(embed(node, &examples, &palette))
        .children(components(node, &palette))
        .children(
            (node.props.get("private") == Some(&Value::Bool(true))).then(|| {
                h_flex()
                    .gap(px(4.))
                    .text_size(SMALL)
                    .text_color(palette.muted)
                    .child(Icon::new(IconName::Eye).with_size(px(12.)))
                    .child(t("preview-only-you"))
            }),
        );
    let used_examples = examples.used(node);
    v_flex()
        .gap(px(6.))
        .child(
            frame(&palette, cx).children(used).child(
                h_flex()
                    .items_start()
                    .gap(px(10.))
                    .child(avatar(36.))
                    .child(body),
            ),
        )
        .children((!used_examples.is_empty()).then(|| {
            div()
                .text_size(SMALL)
                .text_color(cx.theme().muted_foreground)
                .child(t_with(
                    "preview-example",
                    &[("values", &used_examples.join(", "))],
                ))
        }))
        .into_any_element()
}

/// The embed, with its colour on the left, or nothing when it is empty.
fn embed(node: &Node, examples: &Examples, palette: &Palette) -> Option<impl IntoElement> {
    let text = |prop: &str| {
        node.props
            .get(prop)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let (title, description, image, footer) = (
        text("embed_title"),
        text("embed_description"),
        text("embed_image"),
        text("embed_footer"),
    );
    if [&title, &description, &image, &footer]
        .iter()
        .all(|part| part.is_empty())
    {
        return None;
    }
    // A colour from a variable is only known when the bot runs.
    let edge = text("embed_color")
        .strip_prefix('#')
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .map_or(palette.edge, |hex| rgb(hex).into());
    let part = |text: &str, rules: Rules| {
        (!text.is_empty()).then(|| rich(text, rules, examples, palette, false))
    };
    Some(
        h_flex().mt(px(4.)).child(
            v_flex()
                .flex_1()
                .min_w_0()
                .p(px(10.))
                .gap(px(4.))
                .rounded(px(4.))
                .border_l_4()
                .border_color(edge)
                .bg(palette.embed)
                .children(part(&title, Rules::Inline).map(|title| {
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.name)
                        .child(title)
                }))
                .children(part(&description, Rules::Full))
                // The app does not fetch pictures (D-060), so an image is a frame.
                .children((!image.is_empty()).then(|| {
                    h_flex()
                        .h(px(72.))
                        .rounded(px(4.))
                        .bg(palette.field)
                        .justify_center()
                        .gap(px(6.))
                        .text_size(SMALL)
                        .text_color(palette.muted)
                        .child(Icon::new(IconName::Image).with_size(px(16.)))
                        .child(t("preview-image"))
                }))
                .children(part(&footer, Rules::Plain).map(|footer| {
                    div()
                        .text_size(SMALL)
                        .text_color(palette.muted)
                        .child(footer)
                })),
        ),
    )
}

/// The message's buttons and menu, or nothing.
fn components(node: &Node, palette: &Palette) -> Option<impl IntoElement> {
    let buttons = Button::list(node.props.get("buttons"));
    let menu = MenuOption::list(node.props.get("menu"));
    if buttons.is_empty() && menu.is_empty() {
        return None;
    }
    let placeholder = node
        .props
        .get("menu_placeholder")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map_or_else(|| t("preview-menu"), str::to_owned);
    Some(
        v_flex()
            .mt(px(4.))
            .gap(px(6.))
            .children((!buttons.is_empty()).then(|| {
                h_flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(buttons.into_iter().map(|button| {
                        let color: Hsla = match button.style {
                            ButtonStyle::Primary => rgb(0x0058_65f2).into(),
                            ButtonStyle::Success => rgb(0x0024_8046).into(),
                            ButtonStyle::Danger => rgb(0x00da_373c).into(),
                            ButtonStyle::Secondary | ButtonStyle::Link => palette.grey,
                        };
                        h_flex()
                            .h(px(26.))
                            .px(px(12.))
                            .gap(px(4.))
                            .rounded(px(4.))
                            .bg(color)
                            .text_size(SMALL)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0x00ff_ffff))
                            .child(button.label)
                            .children(
                                (button.style == ButtonStyle::Link)
                                    .then(|| Icon::new(IconName::ExternalLink).with_size(px(12.))),
                            )
                    }))
            }))
            .children((!menu.is_empty()).then(|| {
                h_flex()
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(4.))
                    .bg(palette.field)
                    .justify_between()
                    .text_color(palette.muted)
                    .child(placeholder)
                    .child(Icon::new(IconName::ChevronDown).with_size(px(14.)))
            })),
    )
}

/// A command as Discord lists it when someone types "/": its name, its options, required
/// ones brighter, and its description (D-224).
pub(crate) fn command_entry(node: &Node, cx: &App) -> AnyElement {
    let palette = Palette::new(cx.theme().mode.is_dark());
    let text = |prop: &str| {
        node.props
            .get(prop)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let options = CommandOption::list(node.props.get("options"));
    frame(&palette, cx)
        .p(px(10.))
        .child(
            h_flex()
                .flex_wrap()
                .gap(px(6.))
                .child(avatar(20.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.name)
                        .child(format!("/{}", text("name"))),
                )
                .children(options.into_iter().map(|option| {
                    div()
                        .px(px(5.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(palette.muted.opacity(0.4))
                        .text_size(SMALL)
                        .text_color(if option.required {
                            palette.text
                        } else {
                            palette.muted
                        })
                        .child(option.name)
                })),
        )
        .child(
            div()
                .pl(px(26.))
                .text_size(SMALL)
                .text_color(palette.muted)
                .child(text("description")),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use rustbot_core::Graph;

    use super::{Example, Examples};

    fn graph(options: &serde_json::Value) -> Graph {
        serde_json::from_value(serde_json::json!({
            "schema": 1,
            "nodes": {"n1": {"type": "core.slash_command", "props": {"name": "ban", "options": options}}},
            "edges": []
        }))
        .unwrap()
    }

    /// A variable is one sign while the markdown is read, whatever its name has in it.
    #[test]
    fn variables_do_not_disturb_the_markdown() {
        let (source, variables) = super::with_placeholders("**{user.name}** _{option.a_b}_ {{x}}");
        assert_eq!(variables, [vec!["user", "name"], vec!["option", "a_b"]]);
        let pieces = super::markdown::pieces(&source, super::Rules::Full);
        let drawn: Vec<_> = pieces
            .iter()
            .map(|(text, look)| (text.chars().count(), look.bold, look.italic))
            .collect();
        assert_eq!(
            drawn,
            [
                (1, true, false),
                (1, false, false),
                (1, false, true),
                (4, false, false)
            ]
        );
        let broken = "**{user.name";
        assert_eq!(super::with_placeholders(broken).0, broken);
    }

    /// A user option is a person, a second one another; a mention is drawn as one, a
    /// name is plain text, and what the preview cannot guess keeps its path.
    #[test]
    fn variables_become_examples() {
        let graph = graph(&serde_json::json!([
            {"name": "target", "type": "user", "description": "Who"},
            {"name": "reason", "type": "text", "description": "Why"},
            {"name": "witness", "type": "user", "description": "Who saw"},
        ]));
        let examples = Examples::new(&graph);
        let path = |path: &str| path.split('.').map(str::to_owned).collect::<Vec<_>>();
        let Example::Mention(target) = examples.example(&path("option.target.mention")) else {
            panic!("a mention");
        };
        let Example::Mention(witness) = examples.example(&path("option.witness.mention")) else {
            panic!("a mention");
        };
        assert!(target.starts_with('@'));
        assert_ne!(target, witness);
        assert!(matches!(
            examples.example(&path("user.name")),
            Example::Text(_)
        ));
        assert_eq!(
            examples.example(&path("option.reason")),
            Example::Unknown("option.reason".to_owned())
        );
        assert_eq!(
            examples.example(&path("memory.warnings")),
            Example::Unknown("memory.warnings".to_owned())
        );
    }
}
