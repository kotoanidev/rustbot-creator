//! Text fields, whose template variables are chips (D-047, D-222).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{
    InlineToken, InlineTokenContext, Input, InputContent, InputEvent, InputState, InputToken,
    Position, Textarea, TextareaState,
};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use rustbot_core::{GraphFile, NodeId, Registry};

use crate::i18n::{t, t_or};

use super::Properties;
use super::look::label;

pub(super) struct Field {
    pub(super) prop: String,
    pub(super) templates: bool,
    pub(super) input: Editor,
    /// The user has been in the field since its text was last set, so its cursor is where
    /// they put it.
    pub(super) placed: bool,
    _changes: Subscription,
}

/// Fields that take a message's text, over several lines (D-222).
const MULTI_LINE: [&str; 2] = ["content", "embed_description"];

/// A text field's editor: one line, or several for a message's text. In a template, each
/// `{…}` variable is one chip, kept as its text (D-047, D-222).
#[derive(Clone)]
pub(super) enum Editor {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl Editor {
    pub(super) fn value(&self, cx: &App) -> SharedString {
        match self {
            Self::Line(input) => input.read(cx).value(),
            Self::Area(area) => area.read(cx).value(),
        }
    }

    /// Shows `value`, as after an undo, with its variables as chips.
    pub(super) fn set_value(
        &self,
        value: String,
        templates: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        match self {
            Self::Line(input) => input.update(cx, |input, cx| {
                input.set_value(value, window, cx);
                if templates {
                    mark_line(input, cx);
                }
            }),
            Self::Area(area) => area.update(cx, |area, cx| {
                area.set_value(value, window, cx);
                mark_area(area, cx);
            }),
        }
    }

    /// Inserts `text` at the cursor, or with `at_end` after everything else.
    pub(super) fn insert(&self, text: String, at_end: bool, window: &mut Window, cx: &mut App) {
        let value = self.value(cx);
        let line = value.matches('\n').count().try_into().unwrap_or(u32::MAX);
        let end = at_end.then(|| Position::new(line, u32::MAX));
        match self {
            Self::Line(input) => input.update(cx, |input, cx| {
                if let Some(end) = end {
                    input.set_cursor_position(end, window, cx);
                }
                input.insert(text, window, cx);
            }),
            Self::Area(area) => area.update(cx, |area, cx| {
                if let Some(end) = end {
                    area.set_cursor_position(end, window, cx);
                }
                area.insert(text, window, cx);
            }),
        }
    }

    #[cfg(test)]
    pub(super) fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(input) => input.update(cx, |input, cx| input.focus(window, cx)),
            Self::Area(area) => area.update(cx, |area, cx| area.focus(window, cx)),
        }
    }

    pub(super) fn element(&self) -> gpui_kit::AnyElement {
        match self {
            Self::Line(input) => Input::new(input).token(chip).into_any_element(),
            Self::Area(area) => Textarea::new(area).token(chip).into_any_element(),
        }
    }
}

impl Properties {
    pub(super) fn text_field(
        prop: String,
        templates: bool,
        value: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Field {
        let name = prop.clone();
        let (input, changes) = if templates && MULTI_LINE.contains(&prop.as_str()) {
            let area = cx.new(|cx| {
                let mut area = TextareaState::new(window, cx)
                    .auto_grow(3, 12)
                    .default_value(value);
                mark_area(&mut area, cx);
                area
            });
            let changes =
                cx.subscribe_in(&area, window, move |this, area, event, _, cx| match event {
                    InputEvent::Focus => this.entered(&name),
                    InputEvent::Change => {
                        let value = area.read(cx).value().to_string();
                        this.write(&name, value, cx);
                        area.update(cx, mark_area);
                    }
                    _ => {}
                });
            (Editor::Area(area), changes)
        } else {
            let input = cx.new(|cx| {
                let mut input = InputState::new(window, cx).default_value(value);
                if templates {
                    mark_line(&mut input, cx);
                }
                input
            });
            let changes =
                cx.subscribe_in(
                    &input,
                    window,
                    move |this, input, event, _, cx| match event {
                        InputEvent::Focus => this.entered(&name),
                        InputEvent::Change => {
                            let value = input.read(cx).value().to_string();
                            this.write(&name, value, cx);
                            if templates {
                                input.update(cx, mark_line);
                            }
                        }
                        _ => {}
                    },
                );
            (Editor::Line(input), changes)
        };
        Field {
            prop,
            templates,
            input,
            placed: false,
            _changes: changes,
        }
    }

    /// The user went into the text field of `prop`: what they type is a new undo step.
    fn entered(&mut self, prop: &str) {
        self.fresh = true;
        if let Some(field) = self.fields.iter_mut().find(|field| field.prop == prop) {
            field.placed = true;
        }
    }

    /// Text field `ix` with its label and, for templates, the {x} variable menu (D-078).
    pub(super) fn render_text_field(
        &self,
        ix: usize,
        node_id: &str,
        variables: &[String],
        this: &gpui_kit::WeakEntity<Self>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let field = &self.fields[ix];
        let name = t_or(&format!("prop-{node_id}-{}", field.prop), &field.prop);
        let picker = (field.templates && !variables.is_empty()).then(|| {
            let (variables, this) = (variables.to_vec(), this.clone());
            Button::new(("insert-variable", ix))
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Braces))
                .label(t("variable-insert"))
                .dropdown_menu(move |mut menu, _, _| {
                    for variable in &variables {
                        let (this, variable) = (this.clone(), variable.clone());
                        let item =
                            PopupMenuItem::new(variable.clone()).on_click(move |_, window, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.insert_variable(ix, &variable, window, cx);
                                });
                            });
                        menu = menu.item(item);
                    }
                    menu
                })
        });
        v_flex()
            .gap(px(2.))
            .child(
                h_flex()
                    .justify_between()
                    // A long name wraps, and leaves the button its room.
                    .child(label(name, cx).flex_1().min_w_0())
                    .children(picker.map(|picker| div().flex_shrink_0().child(picker))),
            )
            .child(field.input.element())
    }

    /// Inserts `variable`, e.g. `{user.name}`, at the cursor of text field `ix` (D-078), or
    /// at the end of one the user has not been in, as an undo step of its own.
    pub(super) fn insert_variable(
        &mut self,
        ix: usize,
        variable: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(field) = self.fields.get(ix) else {
            return;
        };
        let (input, at_end) = (field.input.clone(), !field.placed);
        self.fresh = true;
        input.insert(variable.to_owned(), at_end, window, cx);
    }
}

/// The `{…}` variables of a template as byte ranges and paths, read as
/// [`rustbot_core::template::parse`] reads them: `{{` and `}}` are text, and a variable
/// has no empty part. One not closed yet ends the list.
pub(super) fn variable_spans(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'{' | b'}' if bytes.get(at + 1) == Some(&bytes[at]) => at += 2,
            b'{' => {
                let Some(len) = text[at + 1..].find('}') else {
                    break;
                };
                let end = at + len + 2;
                let path = &text[at + 1..end - 1];
                let parts: Vec<&str> = path.split('.').map(str::trim).collect();
                // A chip is one line of plain text.
                if !parts.iter().any(|part| part.is_empty()) && !path.chars().any(char::is_control)
                {
                    spans.push((at..end, parts.join(".")));
                }
                at = end;
            }
            _ => at += 1,
        }
    }
    spans
}

/// `text` with its variables as tokens.
pub(super) fn tokens(text: &SharedString) -> Option<InputContent> {
    let spans = variable_spans(text);
    spans
        .into_iter()
        .try_fold(InputContent::new(text.clone()), |content, (range, path)| {
            let token = InlineToken::new(path.clone(), &text[range.clone()]).with_label(path);
            content.with_token(range, token).ok()
        })
}

// shortcut: a token that would cut the selection, such as a variable closed just before
// the cursor moved into it, waits for the next change; fine while chips are made as one
// types.
fn mark_line(input: &mut InputState, cx: &mut Context<'_, InputState>) {
    if let Some(content) = tokens(&input.value()) {
        let _ = input.set_tokens(content, cx);
    }
}

fn mark_area(area: &mut TextareaState, cx: &mut Context<'_, TextareaState>) {
    if let Some(content) = tokens(&area.value()) {
        let _ = area.set_tokens(content, cx);
    }
}

/// A variable in a field, drawn as on the canvas's nodes (C-061).
fn chip(token: &InlineTokenContext, _: &mut Window, cx: &mut App) -> InputToken {
    let theme = cx.theme();
    let chip = InputToken::new(token)
        .text_color(theme.link)
        .font_family(theme.mono_font_family.clone());
    if token.is_selected() {
        chip
    } else {
        chip.bg(theme.primary.opacity(0.16))
            .border_color(theme.primary.opacity(0.24))
    }
}

/// The variables a template of `node` can use, e.g. `{user.name}` or `{option.reason}`, and
/// the memory (D-108).
pub(super) fn variables(file: &GraphFile, registry: &Registry, node: &NodeId) -> Vec<String> {
    let mut found = Vec::new();
    found.extend(
        registry
            .memory()
            .iter()
            .map(|var| format!("{{memory.{}}}", var.name)),
    );
    for variable in registry.scope_at(&file.graph, node) {
        let fields = variable.ty.fields();
        if fields.is_empty() {
            found.push(format!("{{{}}}", variable.name));
        }
        found.extend(
            fields
                .iter()
                .map(|field| format!("{{{}.{field}}}", variable.name)),
        );
    }
    found
}
