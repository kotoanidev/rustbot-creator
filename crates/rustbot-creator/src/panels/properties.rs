//! The side bar's form (D-066): the selected node's fields, with the settings of the memory
//! variable it uses (D-109), or the bot's settings when no node is selected: its token,
//! kept in the system keyring (D-020), and the test server (D-055, D-065).

use gpui_kit::assets::IconName;
use gpui_kit::component::link::Link;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};
use rustbot_core::registry::{CommandOption, DataType, MenuOption, PropKind};
use rustbot_core::{GraphFile, NodeId};

use crate::i18n::{t, t_or};
use crate::state::AppState;
use crate::ui::SMALL;

mod bot;
mod code_inputs;
mod form_fields;
mod items;
mod look;
mod memory;
mod options;
mod pickers;
mod text;

use bot::BotForm;
use code_inputs::CodeRow;
use form_fields::FieldRow;
use items::{ItemRow, prune_wires};
use look::{about, form_header, section, section_metas};
use memory::{MemoryForm, NewMemory};
use options::OptionRow;
use pickers::Picker;
pub(crate) use pickers::choice_label;
use text::{Field, variables};

#[allow(clippy::struct_excessive_bools)] // each section folds on its own
pub(crate) struct Properties {
    focus: FocusHandle,
    state: Entity<AppState>,
    /// The language the fields were made in: a list's choices are known by their words.
    language: &'static str,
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

super::dock_panel!(
    Properties,
    "Properties",
    "panel-properties",
    // It draws its own header (D-222).
    fn title_bar(&self, _: &gpui_kit::App) -> bool {
        false
    }
);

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

/// The fields of the "Buttons and menu" section, in the node type's order (D-097–D-100).
const CLICK_PROPS: [&str; 6] = [
    "buttons",
    "menu",
    "menu_placeholder",
    "wait",
    "only_author",
    "not_yours",
];

impl Properties {
    pub(crate) fn new(
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        cx.observe_in(&state, window, |this, _, window, cx| this.sync(window, cx))
            .detach();
        cx.subscribe_in(
            &state,
            window,
            |this, _, _: &crate::state::BotKept, window, cx| this.refresh_bot(window, cx),
        )
        .detach();
        let mut this = Self {
            focus: cx.focus_handle(),
            state,
            language: crate::i18n::language(),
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

    /// Rebuilds the fields when another node is selected or the language changed, and
    /// refreshes their text after an undo.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let language = crate::i18n::language();
        if std::mem::replace(&mut self.language, language) != language {
            self.shown = None;
            self.bot = None;
            self.memory = None;
        }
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
            for (field, value) in self.fields.iter_mut().zip(values) {
                if field.input.value(cx) != value.as_str() {
                    field.input.set_value(value, field.templates, window, cx);
                    field.placed = false;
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

/// The option types' names, in the order of [`CommandOption::TYPES`].
fn type_names() -> Vec<SharedString> {
    CommandOption::TYPES
        .iter()
        .map(|ty| type_name(*ty))
        .collect()
}

fn type_index(ty: DataType) -> Option<usize> {
    CommandOption::TYPES.iter().position(|t| *t == ty)
}

impl Render for Properties {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let mut preview = None;
        // Drawn before `sync` runs, the form may still be of a node that is gone.
        let shown = self.shown.as_ref().and_then(|(graph, node)| {
            let file = state
                .open_file()
                .filter(|_| state.open_graph == Some(*graph))?;
            Some((node, file, file.graph.nodes.get(node)?))
        });
        let body = match shown {
            Some((node, file, shown)) => {
                let kind = &shown.kind;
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
            None => match self.bot.as_ref().filter(|_| state.bot_selected) {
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
mod tests;
