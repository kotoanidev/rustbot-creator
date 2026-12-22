//! The side bar's form (D-066): the selected node's fields, with the settings of the memory
//! variable it uses (D-109), or the bot's settings when no node is selected: its token,
//! kept in the system keyring (D-020), and the test server (D-055, D-065).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{
    Escape, InlineToken, InlineTokenContext, Input, InputContent, InputEvent, InputState,
    InputToken, Textarea, TextareaState,
};
use gpui_kit::component::link::Link;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, relative, rems,
};
use rustbot_core::registry::{
    ButtonStyle, CodeInput, CommandOption, DataType, MenuOption, PropKind, valid_memory_name,
};
use rustbot_core::{GraphFile, MemoryScope, MemoryType, NodeId, Registry};

use crate::i18n::{t, t_or, t_with};
use crate::state::AppState;
use crate::ui::{SMALL, TITLE};

#[allow(clippy::struct_excessive_bools)] // each section folds on its own
pub(crate) struct Properties {
    focus: FocusHandle,
    state: Entity<AppState>,
    /// The node the fields belong to: `(graph index, node id)`.
    shown: Option<(usize, NodeId)>,
    fields: Vec<Field>,
    pickers: Vec<Picker>,
    /// The switches' props, drawn from the graph.
    checks: Vec<String>,
    /// Whether the "Embed" section is open (D-087).
    embed_open: bool,
    /// Whether the "Buttons and menu" section is open (D-098).
    clicks_open: bool,
    /// Whether "Preview in Discord" is open; it starts open and stays as set (D-224).
    preview_open: bool,
    /// The shown message's buttons and menu options (D-098, D-099).
    buttons: Vec<ItemRow>,
    menu: Vec<ItemRow>,
    /// The shown form's text fields (D-112).
    form_fields: Vec<FieldRow>,
    /// The shown "Custom code" node's inputs (D-176).
    code_inputs: Vec<CodeRow>,
    /// The form's fields in the node type's order.
    layout: Vec<Slot>,
    /// The prop holding the shown node's command options, if it has one (D-076).
    options_prop: Option<String>,
    options: Vec<OptionRow>,
    /// The next change starts a new undo step: set when a field gains the focus.
    fresh: bool,
    bot: Option<BotForm>,
    /// The settings of the memory variable the shown node uses (D-109).
    memory: Option<MemoryForm>,
    /// The name field of "New variable…" (D-109).
    new_memory: Option<NewMemory>,
}

struct NewMemory {
    input: Entity<InputState>,
    error: Option<String>,
    _changes: Subscription,
}

/// A memory variable's settings (D-107, D-109), shared by every node that uses it.
struct MemoryForm {
    ix: usize,
    ty: Entity<SelectState<Vec<SharedString>>>,
    scope: Entity<SelectState<Vec<SharedString>>>,
    initial: Entity<InputState>,
    /// The starting value typed for a number is not one, so it is not saved.
    bad_initial: bool,
    _changes: [Subscription; 3],
}

/// The memory types, in the order the form lists them.
const MEMORY_TYPES: [MemoryType; 2] = [MemoryType::Number, MemoryType::Text];

super::dock_panel!(
    Properties,
    "Properties",
    "panel-properties",
    // It draws its own header (D-222).
    fn title_bar(&self, _: &gpui_kit::App) -> bool {
        false
    }
);

struct Field {
    prop: String,
    templates: bool,
    input: Editor,
    _changes: Subscription,
}

/// Fields that take a message's text, over several lines (D-222).
const MULTI_LINE: [&str; 2] = ["content", "embed_description"];

/// A text field's editor: one line, or several for a message's text. In a template, each
/// `{…}` variable is one chip, kept as its text (D-047, D-222).
#[derive(Clone)]
enum Editor {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl Editor {
    fn value(&self, cx: &App) -> SharedString {
        match self {
            Self::Line(input) => input.read(cx).value(),
            Self::Area(area) => area.read(cx).value(),
        }
    }

    /// Shows `value`, as after an undo, with its variables as chips.
    fn set_value(&self, value: String, templates: bool, window: &mut Window, cx: &mut App) {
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

    fn insert(&self, text: String, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(input) => input.update(cx, |input, cx| input.insert(text, window, cx)),
            Self::Area(area) => area.update(cx, |area, cx| area.insert(text, window, cx)),
        }
    }

    #[cfg(test)]
    fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Line(input) => input.update(cx, |input, cx| input.focus(window, cx)),
            Self::Area(area) => area.update(cx, |area, cx| area.focus(window, cx)),
        }
    }

    fn element(&self) -> gpui_kit::AnyElement {
        match self {
            Self::Line(input) => Input::new(input).token(chip).into_any_element(),
            Self::Area(area) => Textarea::new(area).token(chip).into_any_element(),
        }
    }
}

/// The `{…}` variables of a template as byte ranges and paths, read as
/// [`rustbot_core::template::parse`] reads them: `{{` and `}}` are text, and a variable
/// has no empty part. One not closed yet ends the list.
fn variable_spans(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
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
fn tokens(text: &SharedString) -> Option<InputContent> {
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

/// Where a form field is kept.
#[derive(Clone, Copy)]
enum Slot {
    Text(usize),
    Pick(usize),
    Check(usize),
    Options,
    Buttons,
    Menu,
    FormFields,
    CodeInputs,
}

/// The editable parts of a "Custom code" input (D-176).
struct CodeRow {
    name: Entity<InputState>,
    ty: Entity<SelectState<Vec<SharedString>>>,
    value: Entity<InputState>,
    _changes: Vec<Subscription>,
}

/// The typed parts of a form's text field (D-112); "long" and "required" are drawn from
/// the graph.
struct FieldRow {
    /// The last name the graph's uses of the field had ([`Properties::uses_follow`]).
    known: String,
    name: Entity<InputState>,
    label: Entity<InputState>,
    placeholder: Entity<InputState>,
    min: Entity<InputState>,
    max: Entity<InputState>,
    _changes: Vec<Subscription>,
}

/// A form field's typed keys, in the order of [`FieldRow`]'s inputs.
const FIELD_KEYS: [&str; 5] = ["name", "label", "placeholder", "min", "max"];

/// The fields of the "Buttons and menu" section, in the node type's order (D-097–D-100).
const CLICK_PROPS: [&str; 6] = [
    "buttons",
    "menu",
    "menu_placeholder",
    "wait",
    "only_author",
    "not_yours",
];

/// The editable parts of one button or menu option (D-098, D-099). A button also has a
/// colour and, for a link, an address.
struct ItemRow {
    label: Entity<InputState>,
    style: Option<Entity<SelectState<Vec<SharedString>>>>,
    url: Option<Entity<InputState>>,
    _changes: Vec<Subscription>,
}

/// A field picked from a list: a variable of a type (D-078), or one value of a fixed list.
struct Picker {
    prop: String,
    kind: PropKind,
    /// What each entry writes into the graph, in list order.
    values: Vec<String>,
    labels: Vec<SharedString>,
    /// A role field ends its list with "Role with ID…", which shows `id` (D-080).
    id: Option<Entity<InputState>>,
    id_chosen: bool,
    select: Entity<SelectState<Vec<SharedString>>>,
    _changes: Vec<Subscription>,
}

/// The editable parts of one command option; its "required" box is drawn from the graph.
struct OptionRow {
    /// The last name the graph's uses of the option had ([`Properties::uses_follow`]).
    known: String,
    name: Entity<InputState>,
    description: Entity<InputState>,
    ty: Entity<SelectState<Vec<SharedString>>>,
    _changes: [Subscription; 3],
}

struct BotForm {
    token: Entity<InputState>,
    server: Entity<InputState>,
    /// What the form last found or did, e.g. "a token is saved"; `true` for an error.
    token_status: (String, bool),
    server_status: Option<(String, bool)>,
    license: Entity<SelectState<Vec<SharedString>>>,
    /// "GitHub" (D-179–D-182).
    github: Entity<super::GitHubSection>,
    _changes: [Subscription; 3],
}

impl Properties {
    pub(crate) fn new(
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        cx.observe_in(&state, window, |this, _, window, cx| this.sync(window, cx))
            .detach();
        let mut this = Self {
            focus: cx.focus_handle(),
            state,
            shown: None,
            fields: Vec::new(),
            pickers: Vec::new(),
            checks: Vec::new(),
            embed_open: false,
            clicks_open: false,
            preview_open: true,
            buttons: Vec::new(),
            menu: Vec::new(),
            form_fields: Vec::new(),
            code_inputs: Vec::new(),
            layout: Vec::new(),
            options_prop: None,
            options: Vec::new(),
            fresh: true,
            bot: None,
            memory: None,
            new_memory: None,
        };
        this.sync(window, cx);
        this
    }

    /// Rebuilds the fields when another node is selected, and refreshes their text after
    /// an undo.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let state = self.state.read(cx);
        let target = state
            .open_graph
            .zip(state.selected_node.clone())
            .filter(|(_, node)| {
                state
                    .open_file()
                    .is_some_and(|file| file.graph.nodes.contains_key(node))
            });
        if target != self.shown {
            self.shown = target;
            self.embed_open = false;
            self.clicks_open = false;
            self.new_memory = None;
            self.build_fields(window, cx);
        } else if let (Some((_, node)), Some(file)) = (&self.shown, state.open_file()) {
            let values: Vec<String> = self
                .fields
                .iter()
                .map(|field| prop_text(file, node, &field.prop))
                .collect();
            for (field, value) in self.fields.iter().zip(values) {
                if field.input.value(cx) != value.as_str() {
                    field.input.set_value(value, field.templates, window, cx);
                }
            }
            if !self.sync_pickers(window, cx) {
                self.build_fields(window, cx);
            }
            self.sync_options(window, cx);
            self.sync_items(window, cx);
        }
        if self.shown.is_none() && self.bot.is_none() {
            self.bot = Some(self.build_bot_form(window, cx));
        }
        let state = self.state.read(cx);
        let memory = self.shown.as_ref().and_then(|(_, node)| {
            let props = &state.open_file()?.graph.nodes.get(node)?.props;
            let name = props.get("variable")?.as_str()?;
            let memory = &state.project.manifest.memory;
            memory.iter().position(|var| var.name == name)
        });
        if memory != self.memory.as_ref().map(|form| form.ix) {
            self.memory = memory.map(|ix| self.build_memory_form(ix, window, cx));
        }
        cx.notify();
    }

    fn build_memory_form(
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
                // A starting value that is not a number goes when the variable becomes one.
                let clear = ty == MemoryType::Number
                    && this
                        .memory
                        .as_ref()
                        .is_some_and(|form| !is_number_or_empty(&form.initial.read(cx).value()));
                if clear && let Some(form) = &this.memory {
                    form.initial
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                this.state.update(cx, |state, cx| {
                    state.change_memory(
                        ix,
                        |var| {
                            var.ty = ty;
                            if clear {
                                var.initial.clear();
                            }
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
    fn start_new_memory(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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
    fn render_memory_picker(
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

    fn build_fields(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.fields.clear();
        self.pickers.clear();
        self.checks.clear();
        self.layout.clear();
        self.options_prop = None;
        self.options.clear();
        self.buttons.clear();
        self.menu.clear();
        self.form_fields.clear();
        let Some((_, node)) = self.shown.clone() else {
            return;
        };
        let state = self.state.read(cx);
        let Some(file) = state.open_file() else {
            return;
        };
        let Some(kind) = state.registry.get(&file.graph.nodes[&node].kind) else {
            return;
        };
        let props: Vec<(String, PropKind, String)> = kind
            .props
            .iter()
            .map(|prop| {
                (
                    prop.name.clone(),
                    prop.kind,
                    prop_text(file, &node, &prop.name),
                )
            })
            .collect();
        for (prop, kind, value) in props {
            // A filled-in embed shows its section (D-087).
            self.embed_open |= prop.starts_with("embed_") && !value.is_empty();
            self.clicks_open |= CLICK_PROPS.contains(&prop.as_str())
                && !matches!(value.as_str(), "" | "[]" | "false");
            match kind {
                PropKind::Bool => {
                    self.layout.push(Slot::Check(self.checks.len()));
                    self.checks.push(prop);
                }
                PropKind::Text { .. } | PropKind::Number { .. } | PropKind::Color => {
                    // A number or colour may come from a variable too (D-084).
                    let templates = kind != PropKind::Text { templates: false };
                    self.layout.push(Slot::Text(self.fields.len()));
                    let field = Self::text_field(prop, templates, value, window, cx);
                    self.fields.push(field);
                }
                PropKind::Variable(_) | PropKind::Choice(_) | PropKind::Memory => {
                    self.layout.push(Slot::Pick(self.pickers.len()));
                    let picker = self.picker(prop, kind, &value, window, cx);
                    self.pickers.push(picker);
                }
                PropKind::Options => {
                    self.layout.push(Slot::Options);
                    self.options_prop = Some(prop);
                }
                PropKind::Buttons => self.layout.push(Slot::Buttons),
                PropKind::MenuOptions => self.layout.push(Slot::Menu),
                PropKind::FormFields => self.layout.push(Slot::FormFields),
                PropKind::CodeInputs => self.layout.push(Slot::CodeInputs),
            }
        }
        self.build_options(window, cx);
        self.buttons = self.item_rows("buttons", window, cx);
        self.menu = self.item_rows("menu", window, cx);
        self.form_fields = self.field_rows(window, cx);
        self.code_inputs = self.code_rows(window, cx);
    }

    /// The shown node's buttons or menu options, as the graph has them.
    fn current_items(&self, prop: &str, cx: &gpui_kit::App) -> Vec<serde_json::Value> {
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

    fn item_rows(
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

    /// The "wait" field of a message (D-097) or a form (D-111), with what it means.
    fn render_wait(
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

    /// The rows of the shown form's text fields (D-112).
    fn field_rows(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Vec<FieldRow> {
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

    /// The rows of the shown "Custom code" node's inputs (D-176).
    fn code_rows(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Vec<CodeRow> {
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

    fn render_code_inputs(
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

    /// The shown command's option `ix` has a new name, which its uses follow.
    fn option_renamed(&mut self, ix: usize, cx: &mut Context<'_, Self>) {
        let options = self.current_options(cx).into_iter();
        let names: Vec<String> = options.map(|option| option.name).collect();
        let Some(known) = self.options.get(ix).map(|row| row.known.clone()) else {
            return;
        };
        if let Some(known) = self.uses_follow("option", &names, &[], ix, &known, cx) {
            self.options[ix].known = known;
        }
    }

    /// Makes the graph's uses of `<group>.<known>` follow the name item `ix` has now in
    /// `names`, in the same undo step as its typing. Names half typed, or taken by another
    /// item, wait; what is in `elsewhere` or has two owners is left alone. Returns the
    /// name the uses have now, unless it is `known` still.
    fn uses_follow(
        &self,
        group: &str,
        names: &[String],
        elsewhere: &[String],
        ix: usize,
        known: &str,
        cx: &mut Context<'_, Self>,
    ) -> Option<String> {
        let name = names.get(ix)?;
        let taken = |wanted: &str| {
            let mut others = names.iter().enumerate();
            others.any(|(other, name)| other != ix && name == wanted)
                || elsewhere.iter().any(|name| name == wanted)
        };
        if name == known || taken(name) || !rustbot_core::registry::valid_option_name(name) {
            return None;
        }
        if !taken(known) {
            self.state.update(cx, |state, cx| {
                state.edit(false, cx, |file, registry| {
                    registry.rename_variable(&mut file.graph, group, known, name);
                });
            });
        }
        Some(name.clone())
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

    fn render_form_fields(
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

    /// Rebuilds the buttons' and options' rows when some were added or removed, and
    /// otherwise brings their text and colour up to date.
    fn sync_items(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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
    fn edit_items(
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

    fn text_field(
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
                    InputEvent::Focus => this.fresh = true,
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
                        InputEvent::Focus => this.fresh = true,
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
            _changes: changes,
        }
    }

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

    fn picker(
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
    fn pick(&mut self, ix: usize, entry: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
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
    fn sync_pickers(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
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

    /// The shown node's command options, as the graph has them.
    fn current_options(&self, cx: &gpui_kit::App) -> Vec<CommandOption> {
        let (Some((_, node)), Some(prop)) = (&self.shown, &self.options_prop) else {
            return Vec::new();
        };
        let state = self.state.read(cx);
        let value = state
            .open_file()
            .and_then(|file| file.graph.nodes.get(node))
            .and_then(|node| node.props.get(prop));
        CommandOption::list(value)
    }

    fn build_options(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let names = type_names();
        self.options = self
            .current_options(cx)
            .into_iter()
            .enumerate()
            .map(|(ix, option)| {
                let known = option.name.clone();
                let mut text = |value: String, placeholder: &str, cx: &mut Context<'_, Self>| {
                    let placeholder = t(placeholder);
                    cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(value)
                            .placeholder(placeholder)
                    })
                };
                let name = text(option.name, "option-name-placeholder", cx);
                let description = text(option.description, "option-description-placeholder", cx);
                let selected = type_index(option.ty).map(IndexPath::new);
                let ty = cx.new(|cx| SelectState::new(names.clone(), selected, window, cx));
                let typing =
                    |input: &Entity<InputState>,
                     set: fn(&mut CommandOption, String),
                     cx: &mut Context<'_, Self>| {
                        cx.subscribe_in(input, window, move |this, input, event, _, cx| match event
                        {
                            InputEvent::Focus => this.fresh = true,
                            InputEvent::Change => {
                                let value = input.read(cx).value().to_string();
                                let undoable = std::mem::take(&mut this.fresh);
                                this.edit_options(undoable, cx, |options| {
                                    if let Some(option) = options.get_mut(ix) {
                                        set(option, value);
                                    }
                                });
                                this.option_renamed(ix, cx);
                            }
                            _ => {}
                        })
                    };
                let name_changes = typing(&name, |option, value| option.name = value, cx);
                let description_changes =
                    typing(&description, |option, value| option.description = value, cx);
                let type_changes = cx.subscribe_in(&ty, window, move |this, _, event, _, cx| {
                    let SelectEvent::Confirm(Some(chosen)) = event else {
                        return;
                    };
                    let Some(ty) = type_names()
                        .iter()
                        .position(|name| name == chosen)
                        .map(|i| CommandOption::TYPES[i])
                    else {
                        return;
                    };
                    this.edit_options(true, cx, |options| {
                        if let Some(option) = options.get_mut(ix) {
                            option.ty = ty;
                        }
                    });
                });
                OptionRow {
                    known,
                    name,
                    description,
                    ty,
                    _changes: [name_changes, description_changes, type_changes],
                }
            })
            .collect();
    }

    /// Rebuilds the rows when options were added or removed, e.g. by undo, and otherwise
    /// brings their text and type up to date.
    fn sync_options(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let options = self.current_options(cx);
        if options.len() != self.options.len() {
            self.build_options(window, cx);
            return;
        }
        for (row, option) in self.options.iter_mut().zip(options) {
            // Changed elsewhere, e.g. by an undo, which takes the uses back too.
            if row.name.read(cx).value() != option.name.as_str() {
                row.known.clone_from(&option.name);
            }
            for (input, value) in [
                (&row.name, option.name),
                (&row.description, option.description),
            ] {
                if input.read(cx).value() != value.as_str() {
                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                }
            }
            let selected = type_index(option.ty).map(IndexPath::new);
            if row.ty.read(cx).selected_index(cx) != selected {
                row.ty.update(cx, |select, cx| {
                    select.set_selected_index(selected, window, cx);
                });
            }
        }
    }

    /// Changes the shown node's command options with `change`.
    fn edit_options(
        &mut self,
        undoable: bool,
        cx: &mut Context<'_, Self>,
        change: impl FnOnce(&mut Vec<CommandOption>),
    ) {
        let (Some((_, node)), Some(prop)) = (self.shown.clone(), self.options_prop.clone()) else {
            return;
        };
        self.state.update(cx, |state, cx| {
            state.edit(undoable, cx, |file, _| {
                let Some(node) = file.graph.nodes.get_mut(&node) else {
                    return;
                };
                let mut options = CommandOption::list(node.props.get(&prop));
                change(&mut options);
                let value = serde_json::to_value(options).expect("options serialize");
                node.props.insert(prop, value);
            });
        });
    }

    /// Adds an option with the first free name, `option1`, `option2`, … in the app's
    /// language. Its description is left for the user; Problems asks for it.
    fn add_option(&mut self, cx: &mut Context<'_, Self>) {
        self.edit_options(true, cx, |options| {
            let base = t("option-default-name");
            // One of the first len + 1 names is always free.
            let name = (1..=options.len() + 1)
                .map(|n| format!("{base}{n}"))
                .find(|name| options.iter().all(|option| &option.name != name))
                .expect("a free name");
            options.push(CommandOption {
                name,
                ty: DataType::Text,
                description: String::new(),
                required: false,
            });
        });
    }

    /// The form's rows in the node type's order, with the `embed_…` fields under a header
    /// that opens and closes them (D-087).
    fn rows(
        &self,
        file: &GraphFile,
        node: &NodeId,
        node_id: &str,
        variables: &[String],
        this: &gpui_kit::WeakEntity<Self>,
        cx: &Context<'_, Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let mut rows = Vec::new();
        let mut header = false;
        let mut clicks_header = false;
        let props = &file.graph.nodes[node].props;
        let (embed_meta, clicks_meta) = section_metas(props);
        for slot in &self.layout {
            let prop = match *slot {
                Slot::Text(ix) => &self.fields[ix].prop,
                Slot::Pick(ix) => &self.pickers[ix].prop,
                Slot::Check(ix) => &self.checks[ix],
                Slot::Options => "",
                Slot::Buttons => "buttons",
                Slot::Menu => "menu",
                Slot::FormFields => "fields",
                Slot::CodeInputs => "inputs",
            };
            // A form's "wait" is its own, not a click's (D-111).
            if CLICK_PROPS.contains(&prop) && node_id != "core-show_form" {
                if !clicks_header {
                    clicks_header = true;
                    let meta = clicks_meta.clone();
                    rows.push(section(
                        "clicks-section",
                        self.clicks_open,
                        meta,
                        cx,
                        |this| {
                            this.clicks_open = !this.clicks_open;
                        },
                    ));
                }
                let hidden = match prop {
                    "menu_placeholder" => MenuOption::list(props.get("menu")).is_empty(),
                    "not_yours" => props.get("only_author") != Some(&serde_json::Value::Bool(true)),
                    _ => false,
                };
                if !self.clicks_open || hidden {
                    continue;
                }
            }
            if prop.starts_with("embed_") {
                if !header {
                    header = true;
                    let meta = embed_meta.clone();
                    rows.push(section(
                        "embed-section",
                        self.embed_open,
                        meta,
                        cx,
                        |this| {
                            this.embed_open = !this.embed_open;
                        },
                    ));
                }
                if !self.embed_open {
                    continue;
                }
            }
            rows.push(match *slot {
                Slot::Text(ix) if self.fields[ix].prop == "wait" => {
                    self.render_wait(ix, node_id, variables, this, cx)
                }
                Slot::FormFields => {
                    let name = t_or(&format!("prop-{node_id}-fields"), "fields");
                    self.render_form_fields(name, cx).into_any_element()
                }
                Slot::CodeInputs => {
                    let name = t_or(&format!("prop-{node_id}-inputs"), "inputs");
                    self.render_code_inputs(name, cx).into_any_element()
                }
                Slot::Text(ix) => self
                    .render_text_field(ix, node_id, variables, this, cx)
                    .into_any_element(),
                Slot::Buttons | Slot::Menu => {
                    let prop = if matches!(*slot, Slot::Buttons) {
                        "buttons"
                    } else {
                        "menu"
                    };
                    let name = t_or(&format!("prop-{node_id}-{prop}"), prop);
                    self.render_items(prop, name, cx).into_any_element()
                }
                Slot::Pick(ix) if self.pickers[ix].kind == PropKind::Memory => {
                    self.render_memory_picker(ix, node_id, cx)
                }
                Slot::Pick(ix) => self.render_picker(ix, node_id, cx).into_any_element(),
                Slot::Check(ix) => {
                    let checked =
                        props.get(&self.checks[ix]) == Some(&serde_json::Value::Bool(true));
                    self.render_switch(ix, checked, node_id, cx)
                }
                Slot::Options => {
                    let prop = self.options_prop.clone().unwrap_or_default();
                    let name = t_or(&format!("prop-{node_id}-{prop}"), &prop);
                    self.render_options(name, cx).into_any_element()
                }
            });
        }
        rows
    }

    /// Switch `ix`, with its name on the left as in Settings (D-222).
    fn render_switch(
        &self,
        ix: usize,
        checked: bool,
        node_id: &str,
        cx: &Context<'_, Self>,
    ) -> gpui_kit::AnyElement {
        let prop = self.checks[ix].clone();
        let name = t_or(&format!("prop-{node_id}-{prop}"), &prop);
        let switch = Switch::new(("prop-check", ix))
            .checked(checked)
            .accessibility_label(name.clone())
            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                this.fresh = true;
                this.write(&prop, *checked, cx);
                // Others get a private answer, in the app's language (D-100).
                if prop == "only_author" && *checked && this.text("not_yours", cx).is_empty() {
                    this.write("not_yours", t("not-yours-default"), cx);
                }
            }));
        h_flex()
            .min_h(px(28.))
            .gap(px(12.))
            .justify_between()
            .child(div().min_w_0().child(name))
            .child(switch)
            .into_any_element()
    }

    /// Picker `ix` with its label and, after "Role with ID…", the ID's field (D-080).
    fn render_picker(&self, ix: usize, node_id: &str, cx: &App) -> impl IntoElement + use<> {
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

    /// Text field `ix` with its label and, for templates, the {x} variable menu (D-078).
    fn render_text_field(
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
                    .child(label(name, cx))
                    .children(picker),
            )
            .child(field.input.element())
    }

    /// A command's options, each in a card (D-076, D-222).
    fn render_options(
        &self,
        label_text: String,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let options = self.current_options(cx);
        let add = Button::new("option-add")
            .ghost()
            .xsmall()
            .icon(Icon::new(IconName::Plus))
            .label(t("option-add"))
            .on_click(cx.listener(|this, _, _, cx| this.add_option(cx)));
        v_flex()
            .gap(px(6.))
            .child(list_header(label_text, options.len(), add, cx))
            .children(
                self.options
                    .iter()
                    .zip(options)
                    .enumerate()
                    .map(|(ix, (row, option))| {
                        let required = Switch::new(("option-required", ix))
                            .small()
                            .checked(option.required)
                            .label(t("option-required"))
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                let checked = *checked;
                                this.edit_options(true, cx, |options| {
                                    if let Some(option) = options.get_mut(ix) {
                                        option.required = checked;
                                    }
                                });
                            }));
                        let remove = cx.listener(move |this, _, _, cx| {
                            this.edit_options(true, cx, |options| {
                                if ix < options.len() {
                                    options.remove(ix);
                                }
                            });
                        });
                        card(cx)
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(div().flex_1().child(Input::new(&row.name).small()))
                                    .child(
                                        div().w(px(112.)).child(
                                            Select::new(&row.ty)
                                                .small()
                                                .placeholder(t("select-placeholder")),
                                        ),
                                    ),
                            )
                            .child(Input::new(&row.description).small())
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(required)
                                    .child(remove_button(("option-remove", ix), remove)),
                            )
                    }),
            )
    }

    /// Inserts `variable`, e.g. `{user.name}`, at the cursor of text field `ix` (D-078), as
    /// an undo step of its own.
    fn insert_variable(
        &mut self,
        ix: usize,
        variable: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(field) = self.fields.get(ix) else {
            return;
        };
        let input = field.input.clone();
        self.fresh = true;
        input.insert(variable.to_owned(), window, cx);
    }

    /// Writes a field into the graph; the first change after focusing is one undo step.
    fn write(
        &mut self,
        prop: &str,
        value: impl Into<serde_json::Value>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((_, node)) = self.shown.clone() else {
            return;
        };
        let undoable = std::mem::take(&mut self.fresh);
        self.state.update(cx, |state, cx| {
            state.edit(undoable, cx, |file, registry| {
                if let Some(shown) = file.graph.nodes.get_mut(&node) {
                    shown.props.insert(prop.to_owned(), value.into());
                }
                // Clearing "wait" removes "timeout" (D-097).
                prune_wires(file, registry, &node);
            });
        });
    }

    /// The shown node's field `prop` as text.
    fn text(&self, prop: &str, cx: &gpui_kit::App) -> String {
        let state = self.state.read(cx);
        match (&self.shown, state.open_file()) {
            (Some((_, node)), Some(file)) => prop_text(file, node, prop),
            _ => String::new(),
        }
    }

    /// The buttons' or menu options' rows, with "Add" (D-098, D-099).
    fn render_items(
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

    /// "Preview in Discord" (D-224). It follows a short form, and under a long one it stays
    /// in view while the form scrolls, so that it shows what is being typed.
    fn render_preview(
        &self,
        node: &rustbot_core::Node,
        graph: &rustbot_core::Graph,
        cx: &Context<'_, Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !crate::preview::has_preview(node) {
            return None;
        }
        let header = section("preview-section", self.preview_open, None, cx, |this| {
            this.preview_open = !this.preview_open;
        });
        let preview = self.preview_open.then(|| {
            let preview = if node.kind == "core.slash_command" {
                crate::preview::command_entry(node, cx)
            } else {
                let bot = &self.state.read(cx).project.manifest.bot.name;
                crate::preview::message(node, graph, bot, cx)
            };
            div()
                .id("preview-scroll")
                .min_h_0()
                .pt(px(4.))
                .pb(px(12.))
                .overflow_y_scroll()
                .child(preview)
        });
        Some(
            v_flex()
                .flex_shrink_0()
                .max_h(relative(0.5))
                .px(px(12.))
                .child(header)
                .children(preview)
                .into_any_element(),
        )
    }

    fn build_bot_form(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> BotForm {
        let token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t("bot-token-placeholder"))
        });
        let state = self.state.read(cx);
        let server_id = self
            .bot_dir(cx)
            .and_then(|dir| rustbot_runner::test_server(&dir).ok().flatten())
            .unwrap_or_default();
        let project = state.project.manifest.id;
        // A license typed into project.toml by hand stays on offer (D-136).
        let current = state.project.manifest.bot.license.clone();
        let mut licenses: Vec<&str> = crate::export::LICENSES.to_vec();
        if !licenses.contains(&current.as_str()) {
            licenses.push(&current);
        }
        let license_at = licenses
            .iter()
            .position(|l| *l == current)
            .map(IndexPath::new);
        // Each label with its value: "None" is translated in the language of the moment,
        // which may change before one is picked.
        let choices: Vec<(SharedString, String)> = licenses
            .into_iter()
            .map(|license| (license_name(license), license.to_owned()))
            .collect();
        let labels: Vec<SharedString> = choices.iter().map(|(label, _)| label.clone()).collect();
        let license = cx.new(|cx| SelectState::new(labels, license_at, window, cx));
        let license_changes = cx.subscribe(&license, move |this, _, event, cx| {
            let SelectEvent::Confirm(Some(label)) = event else {
                return;
            };
            let Some((_, license)) = choices.iter().find(|(shown, _)| shown == label) else {
                return;
            };
            this.state
                .update(cx, |state, cx| state.set_license(license, cx));
        });
        let server = cx.new(|cx| InputState::new(window, cx).default_value(server_id));
        let token_changes = cx.subscribe_in(&token, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.save_token(window, cx);
            }
        });
        let server_changes = cx.subscribe_in(&server, window, |this, _, event, _, cx| {
            if let InputEvent::PressEnter { .. } | InputEvent::Blur = event {
                this.save_server(cx);
            }
        });
        // Whether a token is stored; the keyring may be slow or ask to be unlocked.
        let check = cx.background_spawn(async move { rustbot_secrets::bot_token(project) });
        cx.spawn(async move |this, cx| {
            let found = check.await.map(|token| token.is_some());
            let _ = this.update(cx, |this, cx| {
                this.token_found(found, cx);
            });
        })
        .detach();
        BotForm {
            token,
            server,
            token_status: (t("bot-token-checking"), false),
            server_status: None,
            license,
            github: cx.new(|cx| super::GitHubSection::new(self.state.clone(), window, cx)),
            _changes: [token_changes, server_changes, license_changes],
        }
    }

    fn bot_dir(&self, cx: &gpui_kit::App) -> Option<std::path::PathBuf> {
        let state = self.state.read(cx);
        Some(state.toolchain.as_ref()?.bot_dir(&state.project))
    }

    /// Stores the typed token in the keyring and clears the field, so it is not kept in
    /// the window.
    fn save_token(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(bot) = &self.bot else { return };
        let token = bot.token.read(cx).value().trim().to_owned();
        if token.is_empty() {
            return;
        }
        bot.token
            .update(cx, |input, cx| input.set_value("", window, cx));
        let project = self.state.read(cx).project.manifest.id;
        let save =
            cx.background_spawn(async move { rustbot_secrets::set_bot_token(project, &token) });
        cx.spawn(async move |this, cx| {
            let saved = save.await.map(|()| true);
            let _ = this.update(cx, |this, cx| this.token_found(saved, cx));
        })
        .detach();
    }

    /// Shows whether a token is stored, and tells the project tree (D-222).
    fn token_found(
        &mut self,
        found: Result<bool, rustbot_secrets::Error>,
        cx: &mut Context<'_, Self>,
    ) {
        let saved = found.as_ref().ok().copied();
        self.state.update(cx, |state, cx| {
            state.token_saved = saved;
            cx.notify();
        });
        if let Some(bot) = &mut self.bot {
            bot.token_status = token_status(found);
            cx.notify();
        }
    }

    fn save_server(&mut self, cx: &mut Context<'_, Self>) {
        let Some(dir) = self.bot_dir(cx) else { return };
        let Some(bot) = &mut self.bot else { return };
        let id = bot.server.read(cx).value().trim().to_owned();
        let result =
            rustbot_runner::set_test_server(&dir, Some(id.as_str()).filter(|id| !id.is_empty()));
        bot.server_status = Some(match result {
            Ok(()) => (t("bot-test-server-saved"), false),
            Err(rustbot_runner::Error::InvalidServerId(id)) => {
                (t_with("error-server-id", &[("id", &id)]), true)
            }
            Err(e) => (e.to_string(), true),
        });
        cx.notify();
    }

    fn render_bot_form(
        bot: &BotForm,
        hosted: &crate::host::Hosted,
        published: &crate::publish::Published,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let status = |(text, error): (String, bool)| {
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
            .child(
                h_flex().child(
                    Button::new("connect-discord")
                        .outline()
                        .label(t("guide-open"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state
                                .update(cx, |_, cx| cx.emit(crate::state::OpenGuide));
                        })),
                ),
            )
            .child(label(t("bot-token"), cx))
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(div().flex_1().child(Input::new(&bot.token)))
                    .child(
                        Button::new("save-token")
                            .primary()
                            .label(t("save"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_token(window, cx)),
                            ),
                    ),
            )
            .child(status(bot.token_status.clone()))
            .child(label(t("bot-test-server"), cx))
            .child(Input::new(&bot.server))
            .child(status((t("bot-test-server-hint"), false)))
            .children(bot.server_status.clone().map(status))
            .child(label(t("bot-license"), cx))
            .child(
                Select::new(&bot.license)
                    .small()
                    .placeholder(t("select-placeholder")),
            )
            .children(crate::host::AVAILABLE.then(|| hosting_section(hosted, cx)))
            .children(
                published
                    .address
                    .is_some()
                    .then(|| cloud_section(published, cx)),
            )
            .child(bot.github.clone())
    }
}

/// "Hosting on this PC" in the bot settings (D-142).
fn hosting_section(hosted: &crate::host::Hosted, cx: &Context<'_, Properties>) -> gpui_kit::Div {
    use rustbot_runner::service::State;
    let theme = cx.theme();
    let section = crate::ui::group(t("host-section"), cx);
    let Some(text) = hosted.label() else {
        return section
            .child(
                div()
                    .text_size(SMALL)
                    .text_color(theme.muted_foreground)
                    .child(t("host-none")),
            )
            .child(
                h_flex().child(
                    Button::new("host-here")
                        .label(t("host"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::host::host(this.state.clone(), window, cx);
                        })),
                ),
            );
    };
    // While Run tests the bot, its hosted copy must stay stopped (D-141).
    let switch = match hosted.state {
        _ if hosted.paused => None,
        Some(State::Running | State::Starting) => Some((t("stop"), false)),
        _ => Some((t("host-start"), true)),
    };
    section.child(text).child(
        h_flex()
            .gap(px(8.))
            .child(
                Button::new("host-update")
                    .primary()
                    .label(t("host-update"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        crate::host::host(this.state.clone(), window, cx);
                    })),
            )
            .children(switch.map(|(label, on)| {
                Button::new("host-switch")
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::host::switch(&this.state, on, cx);
                    }))
            }))
            .child(
                Button::new("host-remove")
                    .label(t("host-remove-button"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        crate::host::remove(this.state.clone(), window, cx);
                    })),
            ),
    )
}

/// "RustBot Cloud" in the bot settings (D-171, D-174): signing in, publishing, the
/// published bot's state and its memory backups.
fn cloud_section(
    published: &crate::publish::Published,
    cx: &Context<'_, Properties>,
) -> gpui_kit::Div {
    let theme = cx.theme();
    let hint = |text: String| {
        div()
            .text_size(SMALL)
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let section = crate::ui::group(t("cloud-section"), cx);
    if !published.signed_in() {
        return cloud_sign_in(section, published, cx);
    }
    let who = published.user.as_ref().map_or_else(
        || t("cloud-signed-in-unknown"),
        |name| t_with("cloud-signed-in-as", &[("name", name)]),
    );
    let section = section.child(
        h_flex().gap(px(8.)).child(hint(who)).child(
            Button::new("cloud-sign-out")
                .ghost()
                .xsmall()
                .label(t("cloud-sign-out"))
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::publish::sign_out(&this.state, cx);
                })),
        ),
    );
    let Some(label) = published.label() else {
        return section.child(hint(t("cloud-none"))).child(
            Button::new("cloud-publish")
                .primary()
                .label(t("cloud-publish"))
                .on_click(cx.listener(|this, _, window, cx| {
                    crate::publish::publish(this.state.clone(), window, cx);
                })),
        );
    };
    let memory = published
        .bot
        .as_ref()
        .and_then(|bot| bot.memory_kb)
        .map(|kb| {
            t_with(
                "cloud-memory",
                &[("mb", &format!("{}.{}", kb / 1024, kb % 1024 * 10 / 1024))],
            )
        });
    // While Run tests the bot, its Cloud copy must stay stopped (D-173).
    let switch = if published.paused {
        None
    } else if published.running() {
        Some((t("stop"), false))
    } else {
        Some((t("host-start"), true))
    };
    let backups = cloud_backups(published, cx);
    let no_backups = backups.is_empty().then(|| hint(t("cloud-no-backups")));
    section
        .child(label)
        .children(memory.map(hint))
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("cloud-update")
                        .primary()
                        .label(t("host-update"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::publish::publish(this.state.clone(), window, cx);
                        })),
                )
                .children(switch.map(|(label, on)| {
                    Button::new("cloud-switch")
                        .label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::publish::switch(this.state.clone(), on, window, cx);
                        }))
                }))
                .child(
                    Button::new("cloud-delete")
                        .label(t("cloud-delete-button"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::publish::delete(this.state.clone(), window, cx);
                        })),
                ),
        )
        .child(div().text_size(SMALL).pt(px(4.)).child(t("cloud-backups")))
        .children(no_backups)
        .children(backups)
}

/// Signed out: what Cloud is, and "Sign in with Discord" (D-160).
fn cloud_sign_in(
    section: gpui_kit::Div,
    published: &crate::publish::Published,
    cx: &Context<'_, Properties>,
) -> gpui_kit::Div {
    let label = if published.signing_in {
        t("cloud-signing-in")
    } else {
        t("cloud-sign-in")
    };
    section
        .child(
            div()
                .text_size(SMALL)
                .text_color(cx.theme().muted_foreground)
                .child(t("cloud-about")),
        )
        .child(
            Button::new("cloud-sign-in")
                .label(label)
                .disabled(published.signing_in)
                .on_click(cx.listener(|this, _, window, cx| {
                    crate::publish::sign_in(this.state.clone(), window, cx);
                })),
        )
}

/// The Cloud bot's memory backups, each with Restore and Download (D-174).
fn cloud_backups(
    published: &crate::publish::Published,
    cx: &Context<'_, Properties>,
) -> Vec<gpui_kit::Div> {
    published
        .backups
        .iter()
        .enumerate()
        .map(|(ix, backup)| {
            let (restore, download) = (backup.id.clone(), backup.id.clone());
            h_flex()
                .gap(px(8.))
                .child(div().text_size(SMALL).flex_1().child(format!(
                    "{} · {} KB",
                    backup_time(&backup.time),
                    backup.size.div_ceil(1024)
                )))
                .child(
                    Button::new(("cloud-restore", ix))
                        .ghost()
                        .xsmall()
                        .label(t("cloud-restore-button"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::publish::restore(
                                this.state.clone(),
                                restore.clone(),
                                window,
                                cx,
                            );
                        })),
                )
                .child(
                    Button::new(("cloud-download", ix))
                        .ghost()
                        .xsmall()
                        .label(t("cloud-download"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::publish::download(
                                this.state.clone(),
                                download.clone(),
                                window,
                                cx,
                            );
                        })),
                )
        })
        .collect()
}

/// `2026-11-24T15:19:49Z` as `2026-11-24 15:19 UTC`.
fn backup_time(time: &str) -> String {
    match (time.get(..10), time.get(11..16)) {
        (Some(day), Some(clock)) => format!("{day} {clock} UTC"),
        _ => time.to_owned(),
    }
}

/// A license as the bot settings show it: its SPDX expression, or "None".
fn license_name(license: &str) -> SharedString {
    if license.is_empty() {
        t("license-none").into()
    } else {
        SharedString::from(license.to_owned())
    }
}

/// A header that opens and closes a section of the form, titled by the Fluent message
/// `id`, with what it holds at its end (D-087, D-098, D-222). It spans the panel, under a
/// line.
fn section(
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
fn section_metas(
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
fn list_header(name: String, count: usize, add: Button, cx: &App) -> impl IntoElement {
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
fn card(cx: &App) -> gpui_kit::Div {
    v_flex()
        .gap(px(6.))
        .p(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().border)
}

/// "Remove" for one item of a list: a bin, named by its tooltip.
fn remove_button(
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
fn form_header(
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
fn about(node: &rustbot_core::Node) -> Option<String> {
    match node.props.get("name").and_then(serde_json::Value::as_str) {
        Some(name) if node.kind == "core.slash_command" => {
            Some(t_with("about-core-slash_command", &[("name", name)]))
        }
        _ => Some(t_or(&format!("about-{}", node.kind.replace('.', "-")), ""))
            .filter(|about| !about.is_empty()),
    }
}

fn token_status(found: Result<bool, rustbot_secrets::Error>) -> (String, bool) {
    match found {
        Ok(true) => (t("bot-token-saved"), false),
        Ok(false) => (t("bot-token-missing"), false),
        Err(e) => (t_with("error-keyring", &[("error", &e.to_string())]), true),
    }
}

/// A field's name over it (D-222), quieter than what is typed in.
fn label(text: String, cx: &App) -> impl IntoElement {
    div()
        .h(px(22.))
        .flex()
        .items_center()
        .text_size(SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// A field's text; anything that is not a string shows as JSON.
fn prop_text(file: &GraphFile, node: &NodeId, prop: &str) -> String {
    match file
        .graph
        .nodes
        .get(node)
        .and_then(|node| node.props.get(prop))
    {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// The variables a template of `node` can use, e.g. `{user.name}` or `{option.reason}`, and
/// the memory (D-108).
fn variables(file: &GraphFile, registry: &Registry, node: &NodeId) -> Vec<String> {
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

/// A type's name in the app's language.
fn type_name(ty: DataType) -> SharedString {
    t(&format!("type-{}", data_type_value(ty))).into()
}

/// A type as graph files have it, e.g. `user`.
fn data_type_value(ty: DataType) -> &'static str {
    match ty {
        DataType::Text => "text",
        DataType::Number => "number",
        DataType::Bool => "bool",
        DataType::User => "user",
        DataType::Channel => "channel",
        DataType::Role => "role",
        DataType::Server => "server",
    }
}

/// The "Custom code" input types' names, in the order of [`CodeInput::TYPES`].
fn code_type_names() -> Vec<SharedString> {
    CodeInput::TYPES.iter().map(|ty| type_name(*ty)).collect()
}

fn code_type_index(value: &str) -> Option<usize> {
    CodeInput::TYPES
        .iter()
        .position(|ty| data_type_value(*ty) == value)
}

/// The option types' names, in the order of [`CommandOption::TYPES`].
fn type_names() -> Vec<SharedString> {
    CommandOption::TYPES
        .iter()
        .map(|ty| type_name(*ty))
        .collect()
}

/// The subscription that writes `key` of item `ix` of `prop` as `input` is typed in.
fn item_typing(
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
fn set_key(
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
fn prune_wires(file: &mut GraphFile, registry: &Registry, node: &NodeId) {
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

fn type_index(ty: DataType) -> Option<usize> {
    CommandOption::TYPES.iter().position(|t| *t == ty)
}

impl Render for Properties {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let mut preview = None;
        let body = match (&self.shown, state.open_file()) {
            (Some((_, node)), Some(file)) => {
                let kind = &file.graph.nodes[node].kind;
                let node_id = kind.replace('.', "-");
                let variables = variables(file, &state.registry, node);
                let this = cx.entity().downgrade();
                // Privileged intents are switched on by hand in the portal (D-095).
                let intents = state
                    .registry
                    .get(kind)
                    .map_or_else(Vec::new, |t| t.intents.clone());
                let notes: Vec<_> = [
                    ("GUILD_MEMBERS", "intent-note-members"),
                    ("MESSAGE_CONTENT", "intent-note-content"),
                ]
                .into_iter()
                .filter(|(intent, _)| intents.iter().any(|i| i == intent))
                .map(|(_, note)| {
                    v_flex()
                        .gap(px(2.))
                        .text_size(SMALL)
                        .text_color(cx.theme().muted_foreground)
                        .child(t(note))
                        .child(
                            Link::new(("intent-portal", note.len()))
                                .href("https://discord.com/developers/applications")
                                .child(t("intent-note-link")),
                        )
                })
                .collect();
                let shown = &file.graph.nodes[node];
                let node_type = state.registry.get(kind);
                let category = node_type.map(|node_type| node_type.category);
                let header = form_header(
                    crate::summary::icon(kind, category),
                    super::editor::category_color(category, cx),
                    super::editor::node_title(shown, node_type),
                    about(shown),
                    cx,
                );
                preview = self.render_preview(shown, &file.graph, cx);
                v_flex()
                    .child(header)
                    .child(
                        v_flex()
                            .gap(px(10.))
                            .p(px(12.))
                            .children(self.rows(file, node, &node_id, &variables, &this, cx))
                            .children(notes),
                    )
                    .into_any_element()
            }
            _ => match self.bot.as_ref().filter(|_| state.bot_selected) {
                Some(bot) => {
                    let app = self.state.read(cx);
                    let header = form_header(
                        IconName::Bot,
                        cx.theme().foreground,
                        t("bot-settings"),
                        None,
                        cx,
                    );
                    v_flex()
                        .child(header)
                        .child(div().p(px(12.)).child(Self::render_bot_form(
                            bot,
                            &app.hosted,
                            &app.published,
                            cx,
                        )))
                        .into_any_element()
                }
                None => div()
                    .px(px(12.))
                    .child(super::placeholder(t("properties-empty"), cx))
                    .into_any_element(),
            },
        };
        v_flex()
            .size_full()
            .child(crate::ui::panel_header(&t("panel-properties"), cx))
            .child(
                div()
                    .id("properties-scroll")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .children(preview)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    use rustbot_core::NodeId;
    use rustbot_core::registry::{CommandOption, DataType};

    use super::Properties;
    use crate::state::AppState;

    /// A field's chips are the variables the bot fills in: doubled braces are text, a path
    /// is trimmed, and an unclosed or empty variable or one over two lines is no chip.
    #[test]
    fn variables_are_found_as_the_parser_reads_them() {
        let spans = |text: &str| super::variable_spans(text);
        assert_eq!(
            spans("Pong, {user.name}!"),
            [(6..17, "user.name".to_owned())]
        );
        assert_eq!(spans("{{literal}} {a}"), [(12..15, "a".to_owned())]);
        assert_eq!(spans("{ user . name }"), [(0..15, "user.name".to_owned())]);
        assert_eq!(spans("{user.} {open"), []);
        assert_eq!(spans("a{b\nc}d"), []);
        let content = super::tokens(&"Hi {user.mention}".into()).unwrap();
        assert_eq!(content.tokens()[0].token().label().as_ref(), "user.mention");
    }

    /// "+ Add option" adds a text option with a free name; typing its description writes it,
    /// undo takes the option back out, and "Remove" deletes it (D-076).
    #[gpui_kit::test]
    fn the_options_list_edits_the_command(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, _| {
                app.selected_node = Some(NodeId("n1".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        let options = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                CommandOption::list(
                    file.graph.nodes[&NodeId("n1".to_owned())]
                        .props
                        .get("options"),
                )
            })
        };
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("option-add", cx);
        });
        let name = format!("{}1", crate::i18n::t("option-default-name"));
        assert_eq!(
            options(cx),
            vec![CommandOption {
                name: name.clone(),
                ty: DataType::Text,
                description: String::new(),
                required: false,
            }]
        );

        cx.update(|window, cx| {
            let field = properties.read(cx).options[0].description.clone();
            field.update(cx, |input, cx| input.focus(window, cx));
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.input("Who to ban", cx));
        assert_eq!(options(cx)[0].description, "Who to ban");

        // The reply uses the option; its uses follow the name, also through an empty one,
        // and one undo takes both back.
        let id = |id: &str| NodeId(id.to_owned());
        let content = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                file.graph.nodes[&id("n2")].props["content"].clone()
            })
        };
        let before = format!("Hi {{option.{name}}}");
        // Only an active window tells its fields that they have the focus.
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.update(|window, cx| {
            state.update(cx, |state, cx| {
                state.edit(true, cx, |file, _| {
                    let reply = file.graph.nodes.get_mut(&id("n2")).unwrap();
                    let content = before.clone().into();
                    reply.props.insert("content".to_owned(), content);
                });
            });
            let field = properties.read(cx).options[0].name.clone();
            field.update(cx, |input, cx| input.focus(window, cx));
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.press("ctrl-a", cx));
        cx.update(|window, cx| window.press("backspace", cx));
        assert_eq!(
            (options(cx)[0].name.as_str(), content(cx)),
            ("", before.clone().into())
        );
        cx.update(|window, cx| window.input("who", cx));
        assert_eq!(content(cx), "Hi {option.who}");
        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });
        assert_eq!(
            (options(cx)[0].name.clone(), content(cx)),
            (name, before.into())
        );
        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });

        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });
        assert_eq!(options(cx)[0].description, "");
        let shown = cx.read(|cx| properties.read(cx).options[0].description.read(cx).value());
        assert_eq!(shown.as_str(), "");

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("option-remove", 0usize), cx);
        });
        assert_eq!(options(cx), Vec::new());
        assert_eq!(cx.read(|cx| properties.read(cx).options.len()), 0);
    }

    /// "Add input" adds a text input with a free name, and "Create function" writes the
    /// function with it into `src/lib.rs`, once (D-176).
    #[gpui_kit::test]
    fn custom_code_adds_inputs_and_creates_its_function(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let node = serde_json::json!({"type": "core.custom_code", "props": {
            "function": "give_points", "inputs": [], "result": "number"}});
        let n3 = NodeId("n3".to_owned());
        project.graphs[0]
            .graph
            .nodes
            .insert(n3.clone(), serde_json::from_value(node).unwrap());
        let lib = project.root.join("src/lib.rs");
        cx.update(gpui_kit::init);
        let mut state = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, _| app.selected_node = Some(n3.clone()));
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("code-input-add", cx);
        });
        let inputs = cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            file.graph.nodes[&NodeId("n3".to_owned())].props["inputs"].clone()
        });
        assert_eq!(
            inputs,
            serde_json::json!([{"name": "input1", "type": "text", "value": ""}])
        );
        for _ in 0..2 {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click("code-create", cx);
            });
        }
        let code = std::fs::read_to_string(&lib).unwrap();
        assert_eq!(
            code.matches("pub async fn give_points(").count(),
            1,
            "{code}"
        );
        assert!(code.contains("    input1: String,\n) -> Result<f64, djs_rs::HandlerError>"));
        let logs = cx.read(|cx| state.read(cx).logs.len());
        assert!(logs >= 2);
    }

    /// A user field lists the user variables; a role field also offers "Role with ID…",
    /// whose field writes the typed ID; undo brings the list back (D-078, D-080).
    #[gpui_kit::test]
    fn pickers_write_variables_and_ids(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, cx| {
                app.edit(false, cx, |file, registry| {
                    let options = serde_json::json!([
                        { "name": "cel", "type": "user", "description": "Who" },
                        { "name": "rola", "type": "role", "description": "Role" }
                    ]);
                    file.graph
                        .nodes
                        .get_mut(&NodeId("n1".to_owned()))
                        .unwrap()
                        .props
                        .insert("options".to_owned(), options);
                    crate::canvas::add_node(file, registry, "core.has_role", [0., 0.]);
                });
                app.selected_node = Some(NodeId("n3".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        let prop = |cx: &mut gpui_kit::VisualTestContext, name: &str| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                file.graph.nodes[&NodeId("n3".to_owned())].props[name].clone()
            })
        };
        let values = cx.read(|cx| properties.read(cx).pickers[0].values.clone());
        assert_eq!(values, ["user", "option.cel"]);
        let labels = cx.read(|cx| properties.read(cx).pickers[1].labels.clone());
        assert_eq!(labels.len(), 2, "option.rola and Role with ID…");

        cx.update(|window, cx| {
            properties.update(cx, |this, cx| this.pick(0, 1, window, cx));
            properties.update(cx, |this, cx| this.pick(1, 1, window, cx));
            window.render_frame(cx);
        });
        assert_eq!(prop(cx, "user"), "option.cel");
        assert!(cx.read(|cx| properties.read(cx).pickers[1].id_chosen));
        // Typed key by key: a part of an ID keeps the field open (the owner's report).
        for (typed, value) in [
            ("1", "1"),
            ("2345", "12345"),
            ("6789012345678", "123456789012345678"),
        ] {
            cx.update(|window, cx| window.input(typed, cx));
            assert_eq!(prop(cx, "role"), value);
            assert!(
                cx.read(|cx| properties.read(cx).pickers[1].id_chosen),
                "{value}"
            );
        }

        cx.update(|window, cx| {
            properties.update(cx, |this, cx| this.pick(1, 0, window, cx));
            window.render_frame(cx);
        });
        assert_eq!(prop(cx, "role"), "option.rola");
        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });
        assert_eq!(prop(cx, "role"), "123456789012345678");
        assert!(cx.read(|cx| properties.read(cx).pickers[1].id_chosen));
    }

    /// {x} inserts the chosen variable at the cursor, as one undo step (D-078).
    #[gpui_kit::test]
    fn a_variable_goes_in_at_the_cursor(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, _| {
                app.selected_node = Some(NodeId("n2".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        cx.update(|window, cx| {
            let field = properties.read(cx).fields[0].input.clone();
            field.focus(window, cx);
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.press("home", cx));
        cx.update(|window, cx| {
            properties.update(cx, |this, cx| {
                this.insert_variable(0, "{user.mention} ", window, cx);
            });
        });
        let content = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                file.graph.nodes[&NodeId("n2".to_owned())].props["content"].clone()
            })
        };
        assert_eq!(content(cx), "{user.mention} Pong, {user.name}!");
        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });
        assert_eq!(content(cx), "Pong, {user.name}!");
    }

    /// Typing into the reply's field changes the graph; Ctrl+Z in the canvas puts the old
    /// text back into the field too.
    /// The reply's embed fields stay folded until the header opens them, and the
    /// "only the author" switch writes `true`, as one undo step (D-086, D-087).
    #[gpui_kit::test]
    fn the_embed_section_folds_and_the_switch_writes(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, _| {
                app.selected_node = Some(NodeId("n2".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        let shown = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                properties.update(cx, |this, cx| {
                    let (file, node) = (
                        this.state.read(cx).open_file().unwrap().clone(),
                        NodeId("n2".to_owned()),
                    );
                    let this_entity = cx.entity().downgrade();
                    this.rows(&file, &node, "core-reply", &[], &this_entity, cx)
                        .len()
                })
            })
        };
        // Message, the switch and the folded "Embed" and "Buttons and menu" headers.
        assert_eq!(shown(cx), 4);
        cx.update(|window, cx| window.click("embed-section", cx));
        assert_eq!(shown(cx), 9);

        cx.update(|window, cx| {
            properties.update(cx, |this, cx| {
                this.fresh = true;
                this.write("private", true, cx);
            });
            window.render_frame(cx);
        });
        let private = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                file.graph.nodes[&NodeId("n2".to_owned())]
                    .props
                    .get("private")
                    .cloned()
            })
        };
        assert_eq!(private(cx), Some(serde_json::Value::Bool(true)));
        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });
        assert_eq!(private(cx), None);
    }

    /// "Buttons and menu" adds buttons, each an output of the node; removing one takes its
    /// wire along, and "only the author" fills in the answer for others (D-098, D-100).
    #[gpui_kit::test]
    fn buttons_add_outputs_and_take_their_wires_along(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (_properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, _| {
                app.selected_node = Some(NodeId("n2".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        let n2 = NodeId("n2".to_owned());
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        cx.update(|window, cx| window.click("clicks-section", cx));
        for _ in 0..2 {
            cx.update(|window, cx| window.click("button-add", cx));
        }
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                let node = &state.open_file().unwrap().graph.nodes[&n2];
                let pins: Vec<String> = state
                    .registry
                    .pins(node)
                    .into_iter()
                    .map(|pin| pin.name)
                    .collect();
                assert_eq!(pins, ["run", "then", "b1", "b2"]);
                state.edit(true, cx, |file, registry| {
                    let n3 = crate::canvas::add_node(file, registry, "core.reply", [0., 0.]);
                    file.graph.edges.push(rustbot_core::Edge {
                        from: rustbot_core::PinRef {
                            node: n2.clone(),
                            pin: "b2".to_owned(),
                        },
                        to: rustbot_core::PinRef {
                            node: n3,
                            pin: "run".to_owned(),
                        },
                    });
                });
            });
        });
        let graph = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| state.read(cx).open_file().unwrap().graph.clone())
        };
        assert_eq!(graph(cx).edges.len(), 2);
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        cx.update(|window, cx| window.click(("button-remove", 1_usize), cx));
        let after = graph(cx);
        assert_eq!(
            after.nodes[&n2].props["buttons"].as_array().unwrap().len(),
            1
        );
        assert_eq!(after.edges.len(), 1, "the wire from b2 went with it");

        // "private" is the first switch, "only_author" the second.
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        cx.update(|window, cx| window.click(("prop-check", 1_usize), cx));
        let props = graph(cx).nodes[&n2].props.clone();
        assert_eq!(props["only_author"], serde_json::Value::Bool(true));
        assert_eq!(props["not_yours"], crate::i18n::t("not-yours-default"));

        // One undo for the switch and its answer, one for the removal.
        cx.update(|window, cx| {
            state.update(cx, |state, cx| {
                state.undo(false, cx);
                state.undo(false, cx);
            });
            window.render_frame(cx);
        });
        let back = graph(cx);
        assert_eq!(back.nodes[&n2].props.get("only_author"), None);
        assert_eq!(
            back.nodes[&n2].props["buttons"].as_array().unwrap().len(),
            2
        );
        assert_eq!(back.edges.len(), 2);
    }

    #[gpui_kit::test]
    fn a_field_edits_the_node_and_follows_undo(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, _| {
                app.selected_node = Some(NodeId("n2".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        cx.update(|window, cx| {
            let field = properties.read(cx).fields[0].input.clone();
            field.focus(window, cx);
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.press("end", cx));
        cx.update(|window, cx| window.input(" Hi", cx));
        let content = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                file.graph.nodes[&NodeId("n2".to_owned())].props["content"].clone()
            })
        };
        assert_eq!(content(cx), "Pong, {user.name}! Hi");

        cx.update(|window, cx| {
            state.update(cx, |state, cx| state.undo(false, cx));
            window.render_frame(cx);
        });
        assert_eq!(content(cx), "Pong, {user.name}!");
        let shown = cx.read(|cx| properties.read(cx).fields[0].input.value(cx));
        assert_eq!(shown.as_str(), "Pong, {user.name}!");
    }

    /// "New variable…" makes a variable under a valid, free name and picks it; its
    /// settings show under the list, and a number refuses a starting text (D-109).
    #[gpui_kit::test]
    fn memory_variables_are_made_in_the_node(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, cx| {
                app.edit(false, cx, |file, registry| {
                    crate::canvas::add_node(file, registry, "core.memory_change", [0., 0.]);
                });
                app.selected_node = Some(NodeId("n3".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        let labels = cx.read(|cx| properties.read(cx).pickers[0].labels.clone());
        assert_eq!(labels, [crate::i18n::t("memory-new")]);
        // Escape gives up, also with a name typed in.
        cx.update(|window, cx| {
            properties.update(cx, |this, cx| this.pick(0, 0, window, cx));
            window.render_frame(cx);
        });
        cx.update(|window, cx| {
            window.input("gold", cx);
            window.press("escape", cx);
        });
        assert!(cx.read(|cx| properties.read(cx).new_memory.is_none()));
        for (name, error) in [("XP", true), ("xp", false)] {
            cx.update(|window, cx| {
                properties.update(cx, |this, cx| this.pick(0, 0, window, cx));
                window.render_frame(cx);
            });
            cx.update(|window, cx| {
                window.input(name, cx);
                window.press("enter", cx);
            });
            let failed = cx.read(|cx| {
                let new = properties.read(cx).new_memory.as_ref();
                new.is_some_and(|new| new.error.is_some())
            });
            assert_eq!(failed, error, "{name}");
        }
        cx.read(|cx| {
            let state = state.read(cx);
            let var = &state.project.manifest.memory[0];
            assert_eq!(
                (var.name.as_str(), var.ty),
                ("xp", rustbot_core::MemoryType::Number)
            );
            let node = &state.open_file().unwrap().graph.nodes[&NodeId("n3".to_owned())];
            assert_eq!(node.props["variable"], "xp");
        });
        assert!(cx.read(|cx| properties.read(cx).memory.is_some()));

        let initial = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| state.read(cx).project.manifest.memory[0].initial.clone())
        };
        cx.update(|window, cx| {
            let field = properties.read(cx).memory.as_ref().unwrap().initial.clone();
            field.update(cx, |input, cx| input.focus(window, cx));
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.input("5", cx));
        assert_eq!(initial(cx), "5");
        cx.update(|window, cx| window.input("x", cx));
        assert_eq!(initial(cx), "5");
        assert!(cx.read(|cx| properties.read(cx).memory.as_ref().unwrap().bad_initial));

        // A node without a variable has no settings to show.
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.selected_node = Some(NodeId("n1".to_owned()));
                cx.notify();
            });
        });
        assert!(cx.read(|cx| properties.read(cx).memory.is_none()));
    }

    /// "+ Add field" adds text fields with free names, up to 5; typing and the switches
    /// write them, and "Remove" takes one out (D-112).
    #[gpui_kit::test]
    fn form_fields_are_edited_in_the_form(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (properties, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, cx| {
                app.edit(false, cx, |file, registry| {
                    crate::canvas::add_node(file, registry, "core.show_form", [0., 0.]);
                });
                app.selected_node = Some(NodeId("n3".to_owned()));
            });
            state = Some(app.clone());
            Properties::new(app, window, cx)
        });
        let state = state.unwrap();
        let fields = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let file = state.read(cx).open_file().unwrap();
                rustbot_core::registry::FormField::list(
                    file.graph.nodes[&NodeId("n3".to_owned())]
                        .props
                        .get("fields"),
                )
            })
        };
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        for _ in 0..6 {
            cx.update(|window, cx| {
                window.click("field-add", cx);
                window.render_frame(cx);
            });
        }
        let names: Vec<String> = fields(cx).into_iter().map(|field| field.name).collect();
        assert_eq!(names, ["field1", "field2", "field3", "field4", "field5"]);
        assert!(fields(cx)[0].required);

        cx.update(|window, cx| {
            let input = properties.read(cx).form_fields[0].name.clone();
            input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
            window.render_frame(cx);
        });
        cx.update(|window, cx| window.input("reason", cx));
        cx.update(|window, cx| {
            window.click(("field-long", 0_usize), cx);
            window.click(("field-remove", 4_usize), cx);
            window.render_frame(cx);
        });
        let first = &fields(cx)[0];
        assert_eq!((first.name.as_str(), first.long), ("reason", true));
        assert_eq!(fields(cx).len(), 4);
        assert_eq!(cx.read(|cx| properties.read(cx).form_fields.len()), 4);
    }
}
