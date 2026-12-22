//! Lists kept as JSON in a node, such as a message's buttons and menu (D-098, D-099).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div, px,
};
use rustbot_core::registry::ButtonStyle;
use rustbot_core::{GraphFile, NodeId, Registry};

use crate::i18n::t;
use crate::ui::SMALL;

use super::Properties;
use super::code_inputs::code_type_index;
use super::form_fields::FIELD_KEYS;
use super::look::{card, list_header, remove_button};

/// The editable parts of one button or menu option (D-098, D-099). A button also has a
/// colour and, for a link, an address.
pub(super) struct ItemRow {
    label: Entity<InputState>,
    style: Option<Entity<SelectState<Vec<SharedString>>>>,
    url: Option<Entity<InputState>>,
    _changes: Vec<Subscription>,
}

impl Properties {
    /// The shown node's buttons or menu options, as the graph has them.
    pub(super) fn current_items(&self, prop: &str, cx: &gpui_kit::App) -> Vec<serde_json::Value> {
        let Some((_, node)) = &self.shown else {
            return Vec::new();
        };
        let state = self.state.read(cx);
        match state
            .open_file()
            .and_then(|file| file.graph.nodes.get(node))
            .and_then(|node| node.props.get(prop))
        {
            Some(serde_json::Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    pub(super) fn item_rows(
        &self,
        prop: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<ItemRow> {
        self.current_items(prop, cx)
            .into_iter()
            .enumerate()
            .map(|(ix, item)| {
                let text = |key: &str| {
                    item.get(key)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                let label = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(text("label"))
                        .placeholder(t("item-label-placeholder"))
                });
                let mut changes = vec![item_typing(prop, ix, "label", &label, window, cx)];
                let (style, url) = if prop == "buttons" {
                    let selected = style_index(&text("style")).map(IndexPath::new);
                    let style = cx.new(|cx| SelectState::new(style_names(), selected, window, cx));
                    changes.push(
                        cx.subscribe_in(&style, window, move |this, _, event, _, cx| {
                            let SelectEvent::Confirm(Some(chosen)) = event else {
                                return;
                            };
                            let Some(style) = style_names().iter().position(|name| name == chosen)
                            else {
                                return;
                            };
                            this.edit_items("buttons", true, cx, |items| {
                                set_key(items, ix, "style", style_value(ButtonStyle::ALL[style]));
                            });
                        }),
                    );
                    let url = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(text("url"))
                            .placeholder("https://…")
                    });
                    changes.push(item_typing(prop, ix, "url", &url, window, cx));
                    (Some(style), Some(url))
                } else {
                    (None, None)
                };
                ItemRow {
                    label,
                    style,
                    url,
                    _changes: changes,
                }
            })
            .collect()
    }

    /// Rebuilds the buttons' and options' rows when some were added or removed, and
    /// otherwise brings their text and colour up to date.
    pub(super) fn sync_items(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let fields = self.current_items("fields", cx);
        if fields.len() == self.form_fields.len() {
            for (row, item) in self.form_fields.iter_mut().zip(&fields) {
                // Changed elsewhere, e.g. by an undo, which takes the uses back too.
                let name = item.get("name").and_then(serde_json::Value::as_str);
                let name = name.unwrap_or_default();
                if row.name.read(cx).value() != name {
                    name.clone_into(&mut row.known);
                }
                let inputs = [&row.name, &row.label, &row.placeholder, &row.min, &row.max];
                for (input, key) in inputs.into_iter().zip(FIELD_KEYS) {
                    let value = item
                        .get(key)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    if input.read(cx).value() != value.as_str() {
                        input.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
            }
        } else {
            self.form_fields = self.field_rows(window, cx);
        }
        let inputs = self.current_items("inputs", cx);
        if inputs.len() == self.code_inputs.len() {
            for (row, item) in self.code_inputs.iter().zip(&inputs) {
                let text = |key: &str| {
                    item.get(key)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                for (input, key) in [(&row.name, "name"), (&row.value, "value")] {
                    let value = text(key);
                    if input.read(cx).value() != value.as_str() {
                        input.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
                let selected = code_type_index(&text("type")).map(IndexPath::new);
                if row.ty.read(cx).selected_index(cx) != selected {
                    row.ty.update(cx, |select, cx| {
                        select.set_selected_index(selected, window, cx);
                    });
                }
            }
        } else {
            self.code_inputs = self.code_rows(window, cx);
        }
        for prop in ["buttons", "menu"] {
            let items = self.current_items(prop, cx);
            let rows = if prop == "buttons" {
                &self.buttons
            } else {
                &self.menu
            };
            if items.len() != rows.len() {
                let rows = self.item_rows(prop, window, cx);
                if prop == "buttons" {
                    self.buttons = rows;
                } else {
                    self.menu = rows;
                }
                continue;
            }
            for (row, item) in rows.iter().zip(&items) {
                let text = |key: &str| {
                    item.get(key)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                for (input, key) in [(Some(&row.label), "label"), (row.url.as_ref(), "url")] {
                    let Some(input) = input else { continue };
                    let value = text(key);
                    if input.read(cx).value() != value.as_str() {
                        input.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
                if let Some(style) = &row.style {
                    let selected = style_index(&text("style")).map(IndexPath::new);
                    if style.read(cx).selected_index(cx) != selected {
                        style.update(cx, |select, cx| {
                            select.set_selected_index(selected, window, cx);
                        });
                    }
                }
            }
        }
    }

    /// Changes the shown node's buttons or menu options with `change`. The wires from the
    /// outputs of removed ones go too.
    pub(super) fn edit_items(
        &mut self,
        prop: &str,
        undoable: bool,
        cx: &mut Context<'_, Self>,
        change: impl FnOnce(&mut Vec<serde_json::Value>),
    ) {
        let Some((_, node)) = self.shown.clone() else {
            return;
        };
        let prop = prop.to_owned();
        self.state.update(cx, |state, cx| {
            state.edit(undoable, cx, |file, registry| {
                let Some(shown) = file.graph.nodes.get_mut(&node) else {
                    return;
                };
                let mut items = match shown.props.get(&prop) {
                    Some(serde_json::Value::Array(items)) => items.clone(),
                    _ => Vec::new(),
                };
                change(&mut items);
                shown.props.insert(prop, serde_json::Value::Array(items));
                prune_wires(file, registry, &node);
            });
        });
    }

    /// Adds a button or menu option with the next free id, `b3` or `o3`, and a label such
    /// as "Button 3" in the app's language.
    fn add_item(&mut self, prop: &'static str, cx: &mut Context<'_, Self>) {
        let (prefix, base) = if prop == "buttons" {
            ('b', t("button-default"))
        } else {
            ('o', t("menu-option-default"))
        };
        self.edit_items(prop, true, cx, |items| {
            let next = items
                .iter()
                .filter_map(|item| {
                    item.get("id")?
                        .as_str()?
                        .strip_prefix(prefix)?
                        .parse::<u32>()
                        .ok()
                })
                .max()
                .unwrap_or(0)
                + 1;
            let mut item = serde_json::json!({
                "id": format!("{prefix}{next}"),
                "label": format!("{base} {next}"),
            });
            if prop == "buttons" {
                item["style"] = style_value(ButtonStyle::Primary).into();
            }
            items.push(item);
        });
    }

    /// The buttons' or menu options' rows, with "Add" (D-098, D-099).
    pub(super) fn render_items(
        &self,
        prop: &'static str,
        label_text: String,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let items = self.current_items(prop, cx);
        let (rows, most, add, remove) = if prop == "buttons" {
            (&self.buttons, 5, "button-add", "button-remove")
        } else {
            (&self.menu, 25, "menu-option-add", "menu-option-remove")
        };
        let add = Button::new(add)
            .ghost()
            .xsmall()
            .icon(Icon::new(IconName::Plus))
            .label(t(add))
            .disabled(items.len() >= most)
            .on_click(cx.listener(move |this, _, _, cx| this.add_item(prop, cx)));
        v_flex()
            .gap(px(6.))
            .child(list_header(label_text, items.len(), add, cx))
            .children(
                rows.iter()
                    .zip(&items)
                    .enumerate()
                    .map(|(ix, (row, item))| {
                        let link =
                            item.get("style").and_then(serde_json::Value::as_str) == Some("link");
                        let on_remove = cx.listener(move |this, _, _, cx| {
                            this.edit_items(prop, true, cx, |items| {
                                if ix < items.len() {
                                    items.remove(ix);
                                }
                            });
                        });
                        card(cx)
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(div().flex_1().child(Input::new(&row.label).small()))
                                    .children(row.style.as_ref().map(|style| {
                                        div().w(px(104.)).child(
                                            Select::new(style)
                                                .small()
                                                .placeholder(t("select-placeholder")),
                                        )
                                    }))
                                    .child(remove_button((remove, ix), on_remove)),
                            )
                            .children(
                                row.url
                                    .as_ref()
                                    .filter(|_| link)
                                    .map(|url| Input::new(url).small()),
                            )
                    }),
            )
    }

    /// The "wait" field of a message (D-097) or a form (D-111), with what it means.
    pub(super) fn render_wait(
        &self,
        ix: usize,
        node_id: &str,
        variables: &[String],
        this: &gpui_kit::WeakEntity<Self>,
        cx: &Context<'_, Self>,
    ) -> gpui_kit::AnyElement {
        let hint = if node_id == "core-show_form" {
            "form-wait-hint"
        } else {
            "wait-hint"
        };
        v_flex()
            .gap(px(2.))
            .child(self.render_text_field(ix, node_id, variables, this, cx))
            .child(
                div()
                    .text_size(SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child(t(hint)),
            )
            .into_any_element()
    }
}

/// The subscription that writes `key` of item `ix` of `prop` as `input` is typed in.
pub(super) fn item_typing(
    prop: &'static str,
    ix: usize,
    key: &'static str,
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<'_, Properties>,
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        move |this, input, event, _, cx| match event {
            InputEvent::Focus => this.fresh = true,
            InputEvent::Change => {
                let value = input.read(cx).value().to_string();
                let undoable = std::mem::take(&mut this.fresh);
                this.edit_items(prop, undoable, cx, |items| set_key(items, ix, key, value));
            }
            _ => {}
        },
    )
}

/// Sets `key` of item `ix`; an item that is not an object, from a hand-edited file, is
/// left alone, and Problems reports it.
pub(super) fn set_key(
    items: &mut [serde_json::Value],
    ix: usize,
    key: &str,
    value: impl Into<serde_json::Value>,
) {
    if let Some(item) = items.get_mut(ix).and_then(serde_json::Value::as_object_mut) {
        item.insert(key.to_owned(), value.into());
    }
}

/// Drops the wires from outputs `node` no longer has, e.g. a removed button's.
pub(super) fn prune_wires(file: &mut GraphFile, registry: &Registry, node: &NodeId) {
    let Some(shown) = file.graph.nodes.get(node) else {
        return;
    };
    let pins: Vec<String> = registry
        .pins(shown)
        .into_iter()
        .map(|pin| pin.name)
        .collect();
    file.graph
        .edges
        .retain(|edge| &edge.from.node != node || pins.contains(&edge.from.pin));
}

/// A button style as the graph file has it, e.g. `success`.
fn style_value(style: ButtonStyle) -> &'static str {
    match style {
        ButtonStyle::Primary => "primary",
        ButtonStyle::Secondary => "secondary",
        ButtonStyle::Success => "success",
        ButtonStyle::Danger => "danger",
        ButtonStyle::Link => "link",
    }
}

fn style_index(value: &str) -> Option<usize> {
    ButtonStyle::ALL
        .iter()
        .position(|style| style_value(*style) == value)
}

/// The button styles' names, in the order of [`ButtonStyle::ALL`].
fn style_names() -> Vec<SharedString> {
    ButtonStyle::ALL
        .iter()
        .map(|style| t(&format!("button-style-{}", style_value(*style))).into())
        .collect()
}
