//! Fields picked from a list: a variable of a type (D-078), or one value of a fixed list.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, Sizable as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Subscription, Window, px,
};
use rustbot_core::registry::{DataType, PropKind};

use crate::i18n::{t, t_or, t_with};

use super::look::label;
use super::{Properties, prop_text};

/// A field picked from a list: a variable of a type (D-078), or one value of a fixed list.
pub(super) struct Picker {
    pub(super) prop: String,
    pub(super) kind: PropKind,
    /// What each entry writes into the graph, in list order.
    pub(super) values: Vec<String>,
    pub(super) labels: Vec<SharedString>,
    /// A role field ends its list with "Role with ID…", which shows `id` (D-080).
    id: Option<Entity<InputState>>,
    pub(super) id_chosen: bool,
    select: Entity<SelectState<Vec<SharedString>>>,
    _changes: Vec<Subscription>,
}

impl Properties {
    /// The entries a picker offers now: what each writes, and its label.
    fn entries(&self, kind: PropKind, cx: &gpui_kit::App) -> (Vec<String>, Vec<SharedString>) {
        let values: Vec<String> = match kind {
            PropKind::Variable(ty) => {
                let state = self.state.read(cx);
                let node = self.shown.as_ref().map(|(_, node)| node);
                state
                    .open_file()
                    .zip(node)
                    .map_or_else(Vec::new, |(file, node)| {
                        // After a click that always works, only the click's variables (D-097).
                        state
                            .registry
                            .scope_at(&file.graph, node)
                            .into_iter()
                            .filter(|var| var.ty == ty)
                            .map(|var| var.name)
                            .collect()
                    })
            }
            PropKind::Choice(choices) => choices.values().iter().map(|&v| v.to_owned()).collect(),
            PropKind::Memory => {
                let memory = self.state.read(cx).registry.memory();
                memory.iter().map(|var| var.name.clone()).collect()
            }
            PropKind::Text { .. }
            | PropKind::Options
            | PropKind::Number { .. }
            | PropKind::Bool
            | PropKind::Color
            | PropKind::Buttons
            | PropKind::MenuOptions
            | PropKind::FormFields
            | PropKind::CodeInputs => Vec::new(),
        };
        let mut labels: Vec<SharedString> = values
            .iter()
            .map(|value| match kind {
                PropKind::Variable(_) => variable_label(value).into(),
                PropKind::Choice(choices) => choice_label(choices, value).into(),
                PropKind::Text { .. }
                | PropKind::Options
                | PropKind::Number { .. }
                | PropKind::Bool
                | PropKind::Color
                | PropKind::Buttons
                | PropKind::MenuOptions
                | PropKind::FormFields
                | PropKind::CodeInputs
                | PropKind::Memory => value.clone().into(),
            })
            .collect();
        match kind {
            PropKind::Variable(DataType::Role) => labels.push(t("var-role-id").into()),
            PropKind::Variable(DataType::Channel) => labels.push(t("var-channel-id").into()),
            PropKind::Memory => labels.push(t("memory-new").into()),
            _ => {}
        }
        (values, labels)
    }

    pub(super) fn picker(
        &self,
        prop: String,
        kind: PropKind,
        value: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Picker {
        let (values, labels) = self.entries(kind, cx);
        // Roles and channels may be typed as IDs (D-080, D-088).
        let takes_id = matches!(kind, PropKind::Variable(DataType::Role | DataType::Channel));
        // Anything typed that is not a listed variable is an ID, whole or still being typed.
        let id_chosen = takes_id && !value.is_empty() && !values.iter().any(|v| v == value);
        let selected = if id_chosen {
            Some(values.len())
        } else {
            values.iter().position(|v| v == value)
        };
        let select =
            cx.new(|cx| SelectState::new(labels.clone(), selected.map(IndexPath::new), window, cx));
        let ix = self.pickers.len();
        let mut changes =
            vec![
                cx.subscribe_in(&select, window, move |this, _, event, window, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event {
                        let entry = this.pickers[ix].labels.iter().position(|l| l == label);
                        if let Some(entry) = entry {
                            this.pick(ix, entry, window, cx);
                        }
                    }
                }),
            ];
        let id = takes_id.then(|| {
            let shown = if id_chosen {
                value.to_owned()
            } else {
                String::new()
            };
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(shown)
                    .placeholder(t(if kind == PropKind::Variable(DataType::Role) {
                        "role-id-placeholder"
                    } else {
                        "channel-id-placeholder"
                    }))
            });
            let name = prop.clone();
            changes.push(
                cx.subscribe_in(
                    &input,
                    window,
                    move |this, input, event, _, cx| match event {
                        InputEvent::Focus => this.fresh = true,
                        InputEvent::Change => {
                            let value = input.read(cx).value().trim().to_owned();
                            this.write(&name, value, cx);
                        }
                        _ => {}
                    },
                ),
            );
            input
        });
        Picker {
            prop,
            kind,
            values,
            labels,
            id,
            id_chosen,
            select,
            _changes: changes,
        }
    }

    /// Picker `ix` took entry `entry`: a value, or "Role with ID…", which writes the typed
    /// ID. Each pick is an undo step of its own.
    pub(super) fn pick(
        &mut self,
        ix: usize,
        entry: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(picker) = self.pickers.get_mut(ix) else {
            return;
        };
        if picker.kind == PropKind::Memory && entry >= picker.values.len() {
            self.start_new_memory(window, cx);
            return;
        }
        self.new_memory = None;
        picker.id_chosen = entry >= picker.values.len();
        let value = if let Some(value) = picker.values.get(entry) {
            value.clone()
        } else {
            let id = picker.id.clone();
            id.map_or_else(String::new, |id| {
                id.update(cx, |input, cx| input.focus(window, cx));
                id.read(cx).value().trim().to_owned()
            })
        };
        let prop = self.pickers[ix].prop.clone();
        self.fresh = true;
        self.write(&prop, value, cx);
    }

    /// Brings the pickers up to date after an undo. `false` when their lists changed, e.g. a
    /// command option was added, and the form must be built again.
    pub(super) fn sync_pickers(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let Some((_, node)) = self.shown.clone() else {
            return true;
        };
        let kinds: Vec<Option<PropKind>> = {
            let state = self.state.read(cx);
            let Some(file) = state.open_file() else {
                return true;
            };
            let kind = state.registry.get(&file.graph.nodes[&node].kind);
            self.pickers
                .iter()
                .map(|picker| {
                    kind.and_then(|k| k.props.iter().find(|p| p.name == picker.prop))
                        .map(|p| p.kind)
                })
                .collect()
        };
        let creating = self.new_memory.is_some();
        for (ix, kind) in kinds.into_iter().enumerate() {
            let Some(kind) = kind else { return false };
            if self.entries(kind, cx).1 != self.pickers[ix].labels {
                return false;
            }
            let value = {
                let state = self.state.read(cx);
                state.open_file().map_or_else(String::new, |file| {
                    prop_text(file, &node, &self.pickers[ix].prop)
                })
            };
            let picker = &mut self.pickers[ix];
            // A typed value that is no listed variable is an ID, whole or still being typed;
            // an empty one keeps "Role with ID…" open if it was chosen.
            let id_chosen =
                picker.id.is_some() && !value.is_empty() && !picker.values.contains(&value);
            picker.id_chosen = id_chosen || (picker.id_chosen && value.is_empty());
            let selected = if picker.id_chosen || (picker.kind == PropKind::Memory && creating) {
                Some(picker.values.len())
            } else {
                picker.values.iter().position(|v| *v == value)
            };
            if picker.select.read(cx).selected_index(cx) != selected.map(IndexPath::new) {
                picker.select.update(cx, |select, cx| {
                    select.set_selected_index(selected.map(IndexPath::new), window, cx);
                });
            }
            if let Some(id) = &picker.id
                && id_chosen
                && id.read(cx).value() != value.as_str()
            {
                id.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
        true
    }

    /// Picker `ix` with its label and, after "Role with ID…", the ID's field (D-080).
    pub(super) fn render_picker(
        &self,
        ix: usize,
        node_id: &str,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let picker = &self.pickers[ix];
        let name = t_or(&format!("prop-{node_id}-{}", picker.prop), &picker.prop);
        v_flex()
            .gap(px(2.))
            .child(label(name, cx))
            .child(
                Select::new(&picker.select)
                    .small()
                    .placeholder(t("select-placeholder")),
            )
            .children(
                picker
                    .id
                    .as_ref()
                    .filter(|_| picker.id_chosen)
                    .map(|id| Input::new(id).small()),
            )
    }
}

/// A variable as a picker lists it: "Command author", "Option: target" (D-078).
fn variable_label(name: &str) -> String {
    match name {
        "user" => t("var-user"),
        "channel" => t("var-channel"),
        "server" => t("var-server"),
        "created_channel" => t("var-created-channel"),
        "created_thread" => t("var-created-thread"),
        "created_role" => t("var-created-role"),
        _ => match name.strip_prefix("option.") {
            Some(option) => t_with("var-option", &[("name", option)]),
            None => name.to_owned(),
        },
    }
}

/// A fixed list's value in the app's language, e.g. "Ban members".
pub(crate) fn choice_label(choices: rustbot_core::registry::Choices, value: &str) -> String {
    let list = match choices {
        rustbot_core::registry::Choices::Permission => "permission",
        rustbot_core::registry::Choices::Comparison => "comparison",
        rustbot_core::registry::Choices::DeleteMessages => "delete_messages",
        rustbot_core::registry::Choices::MessageTarget => "message_target",
        rustbot_core::registry::Choices::ChannelVisibility => "channel_visibility",
        rustbot_core::registry::Choices::ThreadStart => "thread_start",
        rustbot_core::registry::Choices::CodeResult => "code_result",
    };
    t_or(&format!("choice-{list}-{value}"), value)
}
