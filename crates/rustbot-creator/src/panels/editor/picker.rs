//! The searchable node list (D-067), opened by a right-click, a double click, "Add a node"
//! or a wire dropped on empty canvas. The nodes are in groups by what they are, the arrow
//! keys move through them, and the one they are on is explained at the bottom.

use std::rc::Rc;

use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, Icon, IndexPath, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Styled as _, Window, div, point, px, rems,
};
use rustbot_core::registry::{Category, Direction, NodeType, Pin};
use rustbot_core::{GraphKind, PinRef};

use super::view::snap;
use super::wire::Pull;
use super::{Editor, category_color, node_name};
use crate::canvas;
use crate::i18n::{t, t_with};
use crate::ui::{SMALL, hint};

/// How wide the list is, and the room its search and the explanation take.
const WIDTH: f32 = 300.;
const AROUND: f32 = 100.;

/// The open list. With `wire`, it has only nodes that fit that pin, and wires the new node
/// to it.
pub(super) struct Picker {
    at: [f32; 2],
    wire: Option<Pull>,
    list: Entity<CommandState>,
    entries: Vec<Entry>,
    /// The entries the search finds, in groups, as the list shows them.
    found: Rc<Vec<(Category, Vec<Entry>)>>,
}

/// A node type to add.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    kind: String,
    category: Category,
    name: String,
    about: String,
}

/// What a node of type `kind` does, in a sentence.
fn about(kind: &str) -> String {
    // A command is explained by its name, which a new one does not have yet.
    let id = format!("about-{}", kind.replace('.', "-"));
    let text = t_with(&id, &[("name", "…")]);
    if text == id { String::new() } else { text }
}

fn category_name(category: Category) -> String {
    match category {
        Category::Trigger => t("picker-trigger"),
        Category::Action => t("picker-action"),
        Category::Logic => t("picker-logic"),
        Category::Data => t("picker-data"),
    }
}

/// How well `entry` answers `query` (in lower case); less is better, and `None` is not at
/// all.
fn rank(entry: &Entry, query: &str) -> Option<u8> {
    let name = entry.name.to_lowercase();
    if name.starts_with(query) {
        Some(0)
    } else if name.contains(query) {
        Some(1)
    } else if entry.kind.to_lowercase().contains(query) {
        Some(2)
    } else {
        entry.about.to_lowercase().contains(query).then_some(3)
    }
}

/// What `query` finds, in groups: the group with the best answer first, and the best
/// answers first in each. Without a query, everything by name.
fn find(entries: &[Entry], query: &str) -> Vec<(Category, Vec<Entry>)> {
    let query = query.trim().to_lowercase();
    let mut groups: Vec<(u8, Category, Vec<Entry>)> = [
        Category::Trigger,
        Category::Action,
        Category::Logic,
        Category::Data,
    ]
    .into_iter()
    .filter_map(|category| {
        let mut ranked: Vec<(u8, &Entry)> = entries
            .iter()
            .filter(|entry| entry.category == category)
            .filter_map(|entry| Some((rank(entry, &query)?, entry)))
            .collect();
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        let best = ranked.first()?.0;
        let entries = ranked.into_iter().map(|(_, entry)| entry.clone()).collect();
        Some((best, category, entries))
    })
    .collect();
    groups.sort_by_key(|(best, _, _)| *best);
    groups
        .into_iter()
        .map(|(_, category, entries)| (category, entries))
        .collect()
}

impl Editor {
    pub(super) fn open_picker(
        &mut self,
        at: [f32; 2],
        wire: Option<Pull>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let list = cx.new(|cx| CommandState::new(window, cx));
        list.update(cx, |list, cx| list.focus(window, cx));
        let entries = self.offered(wire.as_ref().map(|pull| &pull.pin), cx);
        self.menu = None;
        self.picker = Some(Picker {
            at,
            wire,
            list,
            found: Rc::new(find(&entries, "")),
            entries,
        });
        cx.notify();
    }

    /// Closes the list, and gives the keyboard back to the canvas.
    pub(super) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.picker.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// The node types that work in the open graph and, with `wire`, fit that pin.
    fn offered(&self, wire: Option<&Pin>, cx: &Context<'_, Self>) -> Vec<Entry> {
        let state = self.state.read(cx);
        let Some(file) = state.open_file() else {
            return Vec::new();
        };
        // The graph's trigger: a graph has one, and some nodes work under some only (D-094).
        let trigger = file.graph.nodes.values().find_map(|node| {
            let kind = state.registry.get(&node.kind)?;
            (kind.category == Category::Trigger).then_some(kind.id.as_str())
        });
        // With buttons or a menu, nodes that work after a click are offered too (D-097).
        let clicks = file
            .graph
            .nodes
            .values()
            .any(|node| !rustbot_core::registry::click_items(node).is_empty());
        let works = |node: &NodeType| {
            if node.category == Category::Trigger {
                // One that was deleted can be added again, or another in its place.
                let command = node.id == "core.slash_command";
                return trigger.is_none() && command == (file.kind == GraphKind::Command);
            }
            trigger.is_none_or(|trigger| {
                node.triggers.is_empty()
                    || node
                        .triggers
                        .iter()
                        .any(|t| t == trigger || (clicks && t == "core.click"))
            })
        };
        state
            .registry
            .iter()
            .filter(|node| works(node))
            .filter(|node| wire.is_none_or(|pin| canvas::fitting_pin(node, pin).is_some()))
            .map(|node| Entry {
                kind: node.id.clone(),
                category: node.category,
                name: node_name(&node.id),
                about: about(&node.id),
            })
            .collect()
    }

    /// Adds the node at `at` in the list, wired to the pin the list was opened from.
    fn pick(&mut self, at: IndexPath, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        self.focus.focus(window, cx);
        let entry = picker
            .found
            .get(at.section)
            .and_then(|(_, entries)| entries.get(at.row));
        let Some(Entry { kind, .. }) = entry else {
            return cx.notify();
        };
        let mut added = None;
        self.state.update(cx, |state, cx| {
            state.edit(true, cx, |file, registry| {
                // The new node's title, where its run and a lone output are, sits under the
                // pointer, on the wire's side.
                let left = match &picker.wire {
                    Some(pull) if pull.pin.direction == Direction::In => canvas::WIDTH,
                    _ => 0.,
                };
                let at = [
                    snap(picker.at[0] - left),
                    snap(picker.at[1] - canvas::HEADER / 2.),
                ];
                let id = canvas::add_node(file, registry, kind, at);
                if let Some(pull) = &picker.wire {
                    let target = registry
                        .get(kind)
                        .and_then(|node| canvas::fitting_pin(node, &pull.pin));
                    if let Some(target) = target {
                        let to = PinRef {
                            node: id.clone(),
                            pin: target.name.clone(),
                        };
                        // The list was opened without Shift, or with nothing to replace.
                        if let Some(held) = pull.replaced(false) {
                            canvas::disconnect(file, held);
                        }
                        canvas::connect(file, (&pull.from, &pull.pin), &to);
                    }
                }
                added = Some(id);
            });
        });
        self.select_one(added, cx);
    }

    pub(super) fn render_picker(
        &self,
        picker: &Picker,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        // It opens away from the nearer edge of the canvas, stays inside it, and scrolls
        // when the room is short. Before the canvas is first painted its size is unknown.
        let size = self.view.get().size;
        let at = self.pan + point(self.scaled(picker.at[0]), self.scaled(picker.at[1]));
        let up = size.height > px(0.) && at.y > size.height / 2.;
        let room = if up { at.y } else { size.height - at.y } - px(8.);
        let left = if size.width > px(0.) {
            at.x.min(size.width - px(WIDTH + 8.)).max(px(8.))
        } else {
            at.x
        };
        let rows = (room - px(AROUND)).max(px(80.)).min(px(420.));
        let groups = picker.found.iter().map(|(category, entries)| {
            let color = category_color(Some(*category), cx);
            let items = entries.iter().map(move |entry| {
                let icon = crate::summary::icon(&entry.kind, Some(entry.category));
                let name = entry.name.clone();
                CommandItem::new().label(name.clone()).child(move |_, _| {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(8.))
                        .text_size(rems(1.))
                        .child(Icon::new(icon).size(px(15.)).text_color(color))
                        .child(div().min_w_0().truncate().child(name.clone()))
                })
            });
            CommandGroup::new()
                .label(category_name(*category))
                .items(items)
        });
        let this = cx.entity().downgrade();
        let (confirm, cancel) = (this.clone(), this.clone());
        let found = picker.found.clone();
        let mut command = Command::new(&picker.list)
            .filterable(false)
            .placeholder(t("picker-search"))
            .max_h(rows)
            .w(px(WIDTH))
            .shadow_md()
            .empty(|_, _, cx| div().p(px(12.)).child(hint(t("picker-empty"), cx)))
            .footer(move |list, _, cx| {
                let on = list.selected_index().and_then(|at| {
                    let (_, entries) = found.get(at.section)?;
                    entries.get(at.row)
                });
                let about = on.map_or_else(String::new, |entry| entry.about.clone());
                div().when(!about.is_empty(), |footer| {
                    footer
                        .px(px(12.))
                        .py(px(8.))
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .text_size(SMALL)
                        .text_color(cx.theme().muted_foreground)
                        .child(about)
                })
            })
            .on_query(move |query, _, cx| {
                let query = query.to_owned();
                let _ = this.update(cx, |this, cx| {
                    if let Some(picker) = &mut this.picker {
                        picker.found = Rc::new(find(&picker.entries, &query));
                    }
                    cx.notify();
                });
            })
            .on_confirm(move |at, window, cx| {
                let _ = confirm.update(cx, |this, cx| this.pick(at, window, cx));
            })
            .on_cancel(move |window, cx| {
                let _ = cancel.update(cx, |this, cx| this.close_picker(window, cx));
            });
        for group in groups {
            command = command.group(group);
        }
        div()
            .id("picker")
            .absolute()
            .left(left)
            .map(|this| {
                if up {
                    this.bottom(size.height - at.y)
                } else {
                    this.top(at.y)
                }
            })
            .occlude()
            // At once, also with something typed, which the list would clear first.
            .capture_action(cx.listener(
                |this, _: &gpui_kit::base::actions::Cancel, window, cx| {
                    this.close_picker(window, cx);
                    cx.stop_propagation();
                },
            ))
            // Clicks in the list are not clicks on the canvas.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(command)
    }
}

#[cfg(test)]
mod tests {
    use super::{Category, Entry, find};

    /// The group with the best answer comes first, so Enter adds it; a node is also found
    /// by its type and by what it does.
    #[test]
    fn the_best_answer_is_first() {
        let entry = |kind: &str, category, name: &str, about: &str| Entry {
            kind: kind.to_owned(),
            category,
            name: name.to_owned(),
            about: about.to_owned(),
        };
        let entries = [
            entry("core.ban", Category::Action, "Ban", "Bans the user."),
            entry("core.unban", Category::Action, "Unban", "Lifts a ban."),
            entry(
                "core.wait",
                Category::Logic,
                "Wait",
                "Waits, e.g. to unban.",
            ),
        ];
        let names = |query: &str| -> Vec<String> {
            let found = find(&entries, query).into_iter();
            found.flat_map(|(_, e)| e).map(|e| e.name).collect()
        };
        assert_eq!(names(""), ["Ban", "Unban", "Wait"]);
        assert_eq!(names("unb"), ["Unban", "Wait"]);
        assert_eq!(names(" WAIT "), ["Wait"]);
        assert_eq!(names("nothing"), [""; 0]);
    }
}
