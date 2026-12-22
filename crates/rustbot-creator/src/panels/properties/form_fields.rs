//! The text fields of "Show form" (D-112).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled as _, Subscription,
    Window, div, px,
};

use crate::i18n::t;
use crate::ui::SMALL;

use super::Properties;
use super::items::{item_typing, set_key};
use super::look::{card, list_header, remove_button};

/// The typed parts of a form's text field (D-112); "long" and "required" are drawn from
/// the graph.
pub(super) struct FieldRow {
    /// The last name the graph's uses of the field had ([`Properties::uses_follow`]).
    pub(super) known: String,
    pub(super) name: Entity<InputState>,
    pub(super) label: Entity<InputState>,
    pub(super) placeholder: Entity<InputState>,
    pub(super) min: Entity<InputState>,
    pub(super) max: Entity<InputState>,
    _changes: Vec<Subscription>,
}

/// A form field's typed keys, in the order of [`FieldRow`]'s inputs.
pub(super) const FIELD_KEYS: [&str; 5] = ["name", "label", "placeholder", "min", "max"];

impl Properties {
    /// The rows of the shown form's text fields (D-112).
    pub(super) fn field_rows(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<FieldRow> {
        self.current_items("fields", cx)
            .into_iter()
            .enumerate()
            .map(|(ix, item)| {
                let mut changes = Vec::new();
                let inputs = FIELD_KEYS.map(|key| {
                    let value = item
                        .get(key)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let input = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(value)
                            .placeholder(t(&format!("form-field-{key}")))
                    });
                    changes.push(item_typing("fields", ix, key, &input, window, cx));
                    input
                });
                let [name, label, placeholder, min, max] = inputs;
                // After the field has its new name.
                changes.push(cx.subscribe(&name, move |this, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.field_renamed(ix, cx);
                    }
                }));
                FieldRow {
                    known: name.read(cx).value().to_string(),
                    name,
                    label,
                    placeholder,
                    min,
                    max,
                    _changes: changes,
                }
            })
            .collect()
    }

    /// The shown form's field `ix` has a new name, which its uses follow.
    fn field_renamed(&mut self, ix: usize, cx: &mut Context<'_, Self>) {
        let names = |items: &[serde_json::Value]| -> Vec<String> {
            let name = |item: &serde_json::Value| Some(item.get("name")?.as_str()?.to_owned());
            let names = items.iter().map(name);
            names.map(Option::unwrap_or_default).collect()
        };
        let mine = names(&self.current_items("fields", cx));
        // Another form's field of that name has the uses after it, so they are left.
        let theirs: Vec<String> = {
            let state = self.state.read(cx);
            let shown = self.shown.as_ref().map(|(_, node)| node);
            let nodes = state.open_file().map(|file| file.graph.nodes.iter());
            nodes
                .into_iter()
                .flatten()
                .filter(|(id, node)| Some(*id) != shown && node.kind == "core.show_form")
                .filter_map(|(_, node)| node.props.get("fields")?.as_array())
                .flat_map(|items| names(items))
                .collect()
        };
        let Some(known) = self.form_fields.get(ix).map(|row| row.known.clone()) else {
            return;
        };
        if let Some(known) = self.uses_follow("field", &mine, &theirs, ix, &known, cx) {
            self.form_fields[ix].known = known;
        }
    }

    /// Adds a text field with a free name, `field3`, and a label such as "Field 3" in the
    /// app's language (D-112).
    fn add_form_field(&mut self, cx: &mut Context<'_, Self>) {
        let base = t("form-field-default-label");
        self.edit_items("fields", true, cx, |items| {
            let taken = |name: &str| {
                items
                    .iter()
                    .any(|item| item.get("name") == Some(&name.into()))
            };
            let next = (1..=items.len() + 1)
                .find(|n| !taken(&format!("field{n}")))
                .unwrap_or(1);
            items.push(serde_json::json!({
                "name": format!("field{next}"),
                "label": format!("{base} {next}"),
                "required": true,
            }));
        });
    }

    pub(super) fn render_form_fields(
        &self,
        label_text: String,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let items = self.current_items("fields", cx);
        let add = Button::new("field-add")
            .ghost()
            .xsmall()
            .icon(Icon::new(IconName::Plus))
            .label(t("form-field-add"))
            .disabled(items.len() >= 5)
            .on_click(cx.listener(|this, _, _, cx| this.add_form_field(cx)));
        v_flex()
            .gap(px(6.))
            .child(list_header(label_text, items.len(), add, cx))
            .children(
                self.form_fields
                    .iter()
                    .zip(&items)
                    .enumerate()
                    .map(|(ix, (row, item))| {
                        let flag =
                            |key: &str| item.get(key) == Some(&serde_json::Value::Bool(true));
                        let switch = |key: &'static str, id: &'static str| {
                            Switch::new((id, ix))
                                .small()
                                .checked(flag(key))
                                .label(t(&format!("form-field-{key}")))
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    let checked = *checked;
                                    this.edit_items("fields", true, cx, |items| {
                                        set_key(items, ix, key, checked);
                                    });
                                }))
                        };
                        let remove = cx.listener(move |this, _, _, cx| {
                            this.edit_items("fields", true, cx, |items| {
                                if ix < items.len() {
                                    items.remove(ix);
                                }
                            });
                        });
                        card(cx)
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(div().w(px(96.)).child(Input::new(&row.name).small()))
                                    .child(div().flex_1().child(Input::new(&row.label).small()))
                                    .child(remove_button(("field-remove", ix), remove)),
                            )
                            .child(Input::new(&row.placeholder).small())
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(div().flex_1().child(Input::new(&row.min).small()))
                                    .child(div().flex_1().child(Input::new(&row.max).small())),
                            )
                            .child(
                                h_flex()
                                    .gap(px(16.))
                                    .child(switch("long", "field-long"))
                                    .child(switch("required", "field-required")),
                            )
                    }),
            )
            .child(
                div()
                    .text_size(SMALL)
                    .text_color(theme.muted_foreground)
                    .child(t("form-fields-hint")),
            )
    }
}
