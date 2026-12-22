//! What the forms are drawn with (D-222).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    App, ClickEvent, Context, Div, ElementId, FontWeight, IntoElement, ParentElement as _,
    Styled as _, Window, div, px, rems,
};

use crate::i18n::{t, t_or, t_with};
use crate::ui::{SMALL, TITLE};

use super::Properties;

/// A header that opens and closes a section of the form, titled by the Fluent message
/// `id`, with what it holds at its end (D-087, D-098, D-222). It spans the panel, under a
/// line.
pub(super) fn section(
    id: &'static str,
    open: bool,
    meta: Option<String>,
    cx: &Context<'_, Properties>,
    toggle: fn(&mut Properties),
) -> gpui_kit::AnyElement {
    let theme = cx.theme();
    let arrow = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    div()
        .mx(px(-12.))
        .border_t_1()
        .border_color(theme.border)
        .child(
            Button::new(id)
                .ghost()
                .w_full()
                .h(px(34.))
                .px(px(10.))
                .rounded_none()
                .child(
                    Icon::new(arrow)
                        .with_size(px(14.))
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .text_size(rems(1.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(t(id)),
                )
                .child(div().flex_1())
                .children(meta.map(|meta| {
                    div()
                        .text_size(SMALL)
                        .text_color(theme.muted_foreground)
                        .child(meta)
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(this);
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// What the folded Embed and "Buttons and menu" hold (D-222): "none" for an empty
/// embed, and the number of buttons and menu options, or "none".
pub(super) fn section_metas(
    props: &std::collections::BTreeMap<String, serde_json::Value>,
) -> (Option<String>, Option<String>) {
    let count = |prop: &str| {
        props
            .get(prop)
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len)
    };
    let clicks = count("buttons") + count("menu");
    let clicks = if clicks == 0 {
        t("section-empty")
    } else {
        clicks.to_string()
    };
    let embed = props
        .iter()
        .all(|(prop, value)| {
            !prop.starts_with("embed_") || matches!(value.as_str(), Some("") | None)
        })
        .then(|| t("section-empty"));
    (embed, Some(clicks))
}

/// A list's name, how many it holds and its "Add" (D-222).
pub(super) fn list_header(name: String, count: usize, add: Button, cx: &App) -> impl IntoElement {
    h_flex()
        .gap(px(6.))
        .child(label(name, cx))
        .children((count > 0).then(|| {
            div()
                .text_size(SMALL)
                .text_color(cx.theme().muted_foreground)
                .child(count.to_string())
        }))
        .child(div().flex_1())
        .child(add)
}

/// The box around one item of a list, such as a command's option (D-222).
pub(super) fn card(cx: &App) -> gpui_kit::Div {
    v_flex()
        .gap(px(6.))
        .p(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().border)
}

/// "Remove" for one item of a list: a bin, named by its tooltip.
pub(super) fn remove_button(
    id: impl Into<ElementId>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(Icon::new(IconName::Trash))
        .tooltip(t("option-remove"))
        .on_click(on_click)
}

/// The name and what it is over a form (D-222): the selected node's, or the bot's.
pub(super) fn form_header(
    icon: IconName,
    color: gpui_kit::Hsla,
    title: String,
    about: Option<String>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .gap(px(4.))
        .px(px(12.))
        .pt(px(2.))
        .pb(px(12.))
        .border_b_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .gap(px(8.))
                .child(Icon::new(icon).with_size(px(16.)).text_color(color))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                ),
        )
        .children(about.map(|about| {
            div()
                .text_size(SMALL)
                .text_color(theme.muted_foreground)
                .child(about)
        }))
}

/// What `node` does, in a sentence; a command says how it is called.
pub(super) fn about(node: &rustbot_core::Node) -> Option<String> {
    match node.props.get("name").and_then(serde_json::Value::as_str) {
        Some(name) if node.kind == "core.slash_command" => {
            Some(t_with("about-core-slash_command", &[("name", name)]))
        }
        _ => Some(t_or(&format!("about-{}", node.kind.replace('.', "-")), ""))
            .filter(|about| !about.is_empty()),
    }
}

/// A field's name over it (D-222), quieter than what is typed in.
pub(super) fn label(text: String, cx: &App) -> Div {
    div()
        .min_h(px(22.))
        .flex()
        .items_center()
        .text_size(SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        // A long one wraps.
        .child(div().min_w_0().child(text))
}
