//! Memory variables in a node's form: picking one, making one and its settings (D-109).

use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath, Sizable as _, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use rustbot_core::registry::valid_memory_name;
use rustbot_core::{MemoryScope, MemoryType};

use crate::i18n::{t, t_with};
use crate::ui::SMALL;

use super::Properties;
use super::look::label;

pub(super) struct NewMemory {
    input: Entity<InputState>,
    pub(super) error: Option<String>,
    _changes: Subscription,
}

/// A memory variable's settings (D-107, D-109), shared by every node that uses it.
pub(super) struct MemoryForm {
    pub(super) ix: usize,
    pub(super) ty: Entity<SelectState<Vec<SharedString>>>,
    scope: Entity<SelectState<Vec<SharedString>>>,
    pub(super) initial: Entity<InputState>,
    /// The starting value typed for a number is not one, so it is not saved.
    pub(super) bad_initial: bool,
    _changes: [Subscription; 3],
}

/// The memory types, in the order the form lists them.
const MEMORY_TYPES: [MemoryType; 2] = [MemoryType::Number, MemoryType::Text];

impl Properties {
    pub(super) fn build_memory_form(
        &self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> MemoryForm {
        let var = self.state.read(cx).project.manifest.memory[ix].clone();
        let types: Vec<SharedString> = MEMORY_TYPES.map(|ty| memory_type_name(ty).into()).into();
        let scopes: Vec<SharedString> = MemoryScope::ALL.map(|s| scope_name(s).into()).into();
        let at = |found: Option<usize>| found.map(IndexPath::new);
        let ty_at = at(MEMORY_TYPES.iter().position(|ty| *ty == var.ty));
        let scope_at = at(MemoryScope::ALL.iter().position(|s| *s == var.scope));
        let ty = cx.new(|cx| SelectState::new(types, ty_at, window, cx));
        let scope = cx.new(|cx| SelectState::new(scopes, scope_at, window, cx));
        let initial = cx.new(|cx| InputState::new(window, cx).default_value(var.initial));
        let changes = [
            cx.subscribe_in(&ty, window, move |this, _, event, window, cx| {
                let SelectEvent::Confirm(Some(label)) = event else {
                    return;
                };
                let Some(ty) = MEMORY_TYPES
                    .into_iter()
                    .find(|ty| memory_type_name(*ty) == label.as_ref())
                else {
                    return;
                };
                let Some(form) = &mut this.memory else { return };
                // A starting value that is not a number goes when the variable becomes one,
                // and one that was refused as a number is a fine text.
                let mut value = form.initial.read(cx).value().to_string();
                if ty == MemoryType::Number && !is_number_or_empty(&value) {
                    value.clear();
                    form.initial
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                form.bad_initial = false;
                this.state.update(cx, |state, cx| {
                    state.change_memory(
                        ix,
                        |var| {
                            var.ty = ty;
                            var.initial = value;
                        },
                        cx,
                    );
                });
            }),
            cx.subscribe_in(&scope, window, move |this, _, event, _, cx| {
                let SelectEvent::Confirm(Some(label)) = event else {
                    return;
                };
                if let Some(scope) = MemoryScope::ALL
                    .into_iter()
                    .find(|scope| scope_name(*scope) == label.as_ref())
                {
                    this.state.update(cx, |state, cx| {
                        state.change_memory(ix, |var| var.scope = scope, cx);
                    });
                }
            }),
            cx.subscribe_in(&initial, window, move |this, input, event, _, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let value = input.read(cx).value().to_string();
                let number = this
                    .state
                    .read(cx)
                    .project
                    .manifest
                    .memory
                    .get(ix)
                    .is_some_and(|var| var.ty == MemoryType::Number);
                let bad = number && !is_number_or_empty(&value);
                if let Some(form) = &mut this.memory {
                    form.bad_initial = bad;
                }
                if !bad {
                    this.state.update(cx, |state, cx| {
                        state.change_memory(ix, |var| var.initial = value, cx);
                    });
                }
                cx.notify();
            }),
        ];
        MemoryForm {
            ix,
            ty,
            scope,
            initial,
            bad_initial: false,
            _changes: changes,
        }
    }

    /// Escape in the name field of "New variable…" gives up.
    fn cancel_new_memory(&mut self, _: &Escape, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.new_memory = None;
        cx.notify();
    }

    /// "New variable…" was picked: asks for the name.
    pub(super) fn start_new_memory(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("new-memory-placeholder")));
        input.update(cx, |input, cx| input.focus(window, cx));
        let changes = cx.subscribe_in(&input, window, |this, input, event, _, cx| match event {
            InputEvent::PressEnter { .. } => {
                let name = input.read(cx).value().trim().to_owned();
                this.create_memory(&name, cx);
            }
            // Leaving an empty field gives up.
            InputEvent::Blur if input.read(cx).value().trim().is_empty() => {
                this.new_memory = None;
                cx.notify();
            }
            _ => {}
        });
        self.new_memory = Some(NewMemory {
            input,
            error: None,
            _changes: changes,
        });
        cx.notify();
    }

    /// Makes memory variable `name` and picks it for the shown node (D-109). It holds text
    /// when "Set" already has text typed, else a number.
    fn create_memory(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        let memory = &self.state.read(cx).project.manifest.memory;
        let error = if !valid_memory_name(name) {
            Some(t("new-memory-invalid"))
        } else if memory.iter().any(|var| var.name == name) {
            Some(t("new-memory-taken"))
        } else {
            None
        };
        if let Some(error) = error {
            if let Some(new) = &mut self.new_memory {
                new.error = Some(error);
            }
            cx.notify();
            return;
        }
        let value = self.text("value", cx);
        let ty = if is_number_or_empty(&value) || !rustbot_core::template::is_literal(&value) {
            MemoryType::Number
        } else {
            MemoryType::Text
        };
        self.new_memory = None;
        self.state
            .update(cx, |state, cx| state.add_memory(name, ty, cx));
        self.fresh = true;
        self.write("variable", name.to_owned(), cx);
    }

    /// The "Variable" list, the name field of "New variable…", and the picked variable's
    /// settings (D-109).
    pub(super) fn render_memory_picker(
        &self,
        ix: usize,
        node_id: &str,
        cx: &Context<'_, Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme();
        let new = self.new_memory.as_ref().map(|new| {
            v_flex()
                .gap(px(2.))
                .on_action(cx.listener(Self::cancel_new_memory))
                .child(Input::new(&new.input).small())
                .child(
                    div()
                        .text_size(SMALL)
                        .text_color(theme.muted_foreground)
                        .child(t("memory-new-hint")),
                )
                .children(
                    new.error
                        .clone()
                        .map(|error| div().text_size(SMALL).text_color(theme.danger).child(error)),
                )
        });
        v_flex()
            .gap(px(6.))
            .child(self.render_picker(ix, node_id, cx))
            .children(new)
            .children(
                self.memory
                    .as_ref()
                    .filter(|_| self.new_memory.is_none())
                    .map(|form| self.render_memory_form(form, cx)),
            )
            .into_any_element()
    }

    fn render_memory_form(
        &self,
        form: &MemoryForm,
        cx: &Context<'_, Self>,
    ) -> gpui_kit::AnyElement {
        let name = self
            .state
            .read(cx)
            .project
            .manifest
            .memory
            .get(form.ix)
            .map_or_else(String::new, |var| var.name.clone());
        let theme = cx.theme();
        let note = |text: String, error: bool| {
            div()
                .text_size(SMALL)
                .text_color(if error {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(text)
        };
        v_flex()
            .gap(px(6.))
            .pl(px(8.))
            .border_l_2()
            .border_color(theme.border)
            .child(note(t("memory-shared-hint"), false))
            .child(label(t("memory-type"), cx))
            .child(
                Select::new(&form.ty)
                    .small()
                    .placeholder(t("select-placeholder")),
            )
            .child(label(t("memory-scope"), cx))
            .child(
                Select::new(&form.scope)
                    .small()
                    .placeholder(t("select-placeholder")),
            )
            .child(label(t("memory-initial"), cx))
            .child(Input::new(&form.initial).small())
            .children(
                form.bad_initial
                    .then(|| note(t("memory-initial-not-number"), true)),
            )
            .child(note(t_with("memory-read-hint", &[("name", &name)]), false))
            .into_any_element()
    }
}

fn memory_type_name(ty: MemoryType) -> String {
    t(match ty {
        MemoryType::Number => "type-number",
        MemoryType::Text => "type-text",
    })
}

fn scope_name(scope: MemoryScope) -> String {
    t(match scope {
        MemoryScope::Global => "memory-scope-global",
        MemoryScope::Server => "memory-scope-server",
        MemoryScope::User => "memory-scope-user",
        MemoryScope::Member => "memory-scope-member",
    })
}

fn is_number_or_empty(text: &str) -> bool {
    text.trim().is_empty() || rustbot_core::template::number(text).is_some()
}
