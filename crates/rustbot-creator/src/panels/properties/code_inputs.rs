//! The inputs of "Custom code" (D-176).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, Icon, IndexPath, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div, px,
};
use rustbot_core::NodeId;
use rustbot_core::registry::CodeInput;

use crate::i18n::{t, t_with};
use crate::state::AppState;
use crate::ui::SMALL;

use super::items::{item_typing, set_key};
use super::look::{card, list_header, remove_button};
use super::{Properties, data_type_value, type_name};

/// The editable parts of a "Custom code" input (D-176).
pub(super) struct CodeRow {
    pub(super) name: Entity<InputState>,
    pub(super) ty: Entity<SelectState<Vec<SharedString>>>,
    pub(super) value: Entity<InputState>,
    _changes: Vec<Subscription>,
}

impl Properties {
    /// The rows of the shown "Custom code" node's inputs (D-176).
    pub(super) fn code_rows(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<CodeRow> {
        self.current_items("inputs", cx)
            .into_iter()
            .enumerate()
            .map(|(ix, item)| {
                let text = |key: &str| {
                    item.get(key)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                let mut input = |key: &str, cx: &mut Context<'_, Self>| {
                    let (value, hint) = (text(key), t(&format!("code-input-{key}")));
                    cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(value)
                            .placeholder(hint)
                    })
                };
                let name = input("name", cx);
                let value = input("value", cx);
                let selected = code_type_index(&text("type")).map(IndexPath::new);
                let ty = cx.new(|cx| SelectState::new(code_type_names(), selected, window, cx));
                let mut changes = vec![
                    item_typing("inputs", ix, "name", &name, window, cx),
                    item_typing("inputs", ix, "value", &value, window, cx),
                ];
                changes.push(cx.subscribe_in(&ty, window, move |this, _, event, _, cx| {
                    let SelectEvent::Confirm(Some(chosen)) = event else {
                        return;
                    };
                    let Some(ty) = code_type_names().iter().position(|name| name == chosen) else {
                        return;
                    };
                    let ty = data_type_value(CodeInput::TYPES[ty]);
                    this.edit_items("inputs", true, cx, |items| set_key(items, ix, "type", ty));
                }));
                CodeRow {
                    name,
                    ty,
                    value,
                    _changes: changes,
                }
            })
            .collect()
    }

    /// Adds a text input with a free name, `input2`.
    fn add_code_input(&mut self, cx: &mut Context<'_, Self>) {
        self.edit_items("inputs", true, cx, |items| {
            let taken = |name: &str| {
                items
                    .iter()
                    .any(|item| item.get("name") == Some(&name.into()))
            };
            let next = (1..=items.len() + 1)
                .find(|n| !taken(&format!("input{n}")))
                .unwrap_or(1);
            items.push(serde_json::json!({
                "name": format!("input{next}"), "type": "text", "value": "",
            }));
        });
    }

    /// "Create function": the shown node's function, added to `src/lib.rs` (D-176).
    fn create_function(&self, cx: &mut Context<'_, Self>) {
        let Some((_, node)) = self.shown.clone() else {
            return;
        };
        // What is typed in `src/lib.rs` is saved first, and the function is added after
        // the code tabs have saved, so neither overwrites the other.
        self.state
            .update(cx, |_, cx| cx.emit(crate::state::SaveCode));
        let state = self.state.clone();
        cx.defer(move |cx| Self::add_function(&state, &node, cx));
    }

    fn add_function(state: &gpui_kit::Entity<AppState>, node: &NodeId, cx: &mut gpui_kit::App) {
        state.update(cx, |state, cx| {
            let stub = state.open_file().and_then(|file| {
                let function = file.graph.nodes.get(node)?.props.get("function")?;
                let function = function.as_str()?.to_owned();
                Some((function, rustbot_codegen::code_stub(file, node)?))
            });
            let Some((function, stub)) = stub else {
                state.log_error(t("code-create-invalid"));
                cx.notify();
                return;
            };
            let root = state.project.root.clone();
            let added = crate::code::add_function(&root, &function, &stub);
            if added.is_ok() {
                // The function, where it can be written (D-177).
                let path = std::path::PathBuf::from("src/lib.rs");
                let code = crate::code::read(&root, &path).unwrap_or_default();
                let line = crate::code::function_line(&code, &function);
                cx.emit(crate::state::OpenCode { path, line });
            }
            match added {
                Ok(true) => state.log(t_with("code-created", &[("function", &function)])),
                Ok(false) => state.log(t_with("code-exists", &[("function", &function)])),
                Err(e) => {
                    state.log_error(t_with("code-create-failed", &[("error", &e.to_string())]));
                }
            }
            cx.notify();
        });
    }

    pub(super) fn render_code_inputs(
        &self,
        label_text: String,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let hint = |id: &str| {
            div()
                .text_size(SMALL)
                .text_color(theme.muted_foreground)
                .child(t(id))
        };
        let add = Button::new("code-input-add")
            .ghost()
            .xsmall()
            .icon(Icon::new(IconName::Plus))
            .label(t("code-input-add"))
            .on_click(cx.listener(|this, _, _, cx| this.add_code_input(cx)));
        v_flex()
            .gap(px(6.))
            .child(list_header(label_text, self.code_inputs.len(), add, cx))
            .children(self.code_inputs.iter().enumerate().map(|(ix, row)| {
                let remove = cx.listener(move |this, _, _, cx| {
                    this.edit_items("inputs", true, cx, |items| {
                        if ix < items.len() {
                            items.remove(ix);
                        }
                    });
                });
                card(cx)
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(div().flex_1().child(Input::new(&row.name).small()))
                            .child(
                                div().w(px(120.)).child(
                                    Select::new(&row.ty)
                                        .small()
                                        .placeholder(t("select-placeholder")),
                                ),
                            )
                            .child(remove_button(("code-input-remove", ix), remove)),
                    )
                    .child(Input::new(&row.value).small())
            }))
            .child(hint("code-inputs-hint"))
            .child(
                Button::new("code-create")
                    .primary()
                    .small()
                    .label(t("code-create"))
                    .on_click(cx.listener(|this, _, _, cx| this.create_function(cx))),
            )
            .child(hint("code-create-hint"))
    }
}

/// The "Custom code" input types' names, in the order of [`CodeInput::TYPES`].
fn code_type_names() -> Vec<SharedString> {
    CodeInput::TYPES.iter().map(|ty| type_name(*ty)).collect()
}

pub(super) fn code_type_index(value: &str) -> Option<usize> {
    CodeInput::TYPES
        .iter()
        .position(|ty| data_type_value(*ty) == value)
}
