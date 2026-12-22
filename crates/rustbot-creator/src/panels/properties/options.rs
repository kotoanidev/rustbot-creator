//! A command's options (D-076), and the uses that follow a renamed one.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, IndexPath, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div, px,
};
use rustbot_core::registry::{CommandOption, DataType};

use crate::i18n::t;

use super::look::{card, list_header, remove_button};
use super::{Properties, type_index, type_names};

/// The editable parts of one command option; its "required" box is drawn from the graph.
pub(super) struct OptionRow {
    /// The last name the graph's uses of the option had ([`Properties::uses_follow`]).
    known: String,
    pub(super) name: Entity<InputState>,
    pub(super) description: Entity<InputState>,
    ty: Entity<SelectState<Vec<SharedString>>>,
    _changes: [Subscription; 3],
}

impl Properties {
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

    pub(super) fn build_options(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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
    pub(super) fn sync_options(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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

    /// A command's options, each in a card (D-076, D-222).
    pub(super) fn render_options(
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
    pub(super) fn uses_follow(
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
}
