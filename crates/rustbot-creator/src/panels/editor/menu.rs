//! The menu of a right click on a node (C-082) or a wire (C-083): what the keyboard does
//! with what is selected, for those who do not know its shortcuts.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    Context, DismissEvent, Entity, Focusable as _, IntoElement, MouseUpEvent, ParentElement as _,
    Pixels, Point, Styled as _, Subscription, Window, anchored, deferred, div, point, px,
};

use crate::canvas::{self, Hit};
use crate::i18n::t;
use crate::ui::SMALL;

use super::wire::Spot;
use super::{Copied, Editor};

/// The open menu, at `at` in the window.
pub(super) struct NodeMenu {
    menu: Entity<PopupMenu>,
    at: Point<Pixels>,
    _closed: Subscription,
}

impl Editor {
    /// A right click opens a node's or a wire's menu, and elsewhere the list of nodes to
    /// add. What is not selected is selected first, so the menu is always about the
    /// selection.
    pub(super) fn right_click(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let at = self.graph_point(event.position);
        let node = match (self.hit(at, cx), self.spot(at, cx)) {
            (Some(Hit::Node(id)), _) => id,
            (_, Some(Spot::Pin(pin, _))) => pin.node,
            (_, Some(Spot::End(wire, _) | Spot::Wire(wire))) => {
                self.select_wire(wire.clone(), cx);
                let remove = item("canvas-remove-wire", "Delete", true, cx, move |this, cx| {
                    this.remove_wire(&wire, cx);
                });
                return self.show_menu(event.position, [Some(remove)], window, cx);
            }
            _ => return self.open_picker(at, None, window, cx),
        };
        if !self.selected(cx).contains(&node) {
            self.select_one(Some(node), cx);
        }
        self.open_menu(event.position, window, cx);
    }

    /// Shift+F10 opens the menu at the selected node, as a right click on it does.
    pub(super) fn open_menu_by_key(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let app = self.state.read(cx);
        let (Some(file), Some(node)) = (app.open_file(), self.selected(cx).pop_first()) else {
            return cx.propagate();
        };
        let [x, y] = canvas::position(file, &node);
        let corner = point(self.scaled(x), self.scaled(y + canvas::HEADER));
        let at = self.view.get().origin + self.pan + corner;
        self.open_menu(at, window, cx);
    }

    fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<'_, Self>) {
        let nodes = self.selected(cx);
        let app = self.state.read(cx);
        let Some(file) = app.open_file() else {
            return;
        };
        // A trigger is not copied (D-220).
        let copies = !canvas::copy(file, &app.registry, &nodes).is_empty();
        let pastes = cx.has_global::<Copied>();
        let wired = canvas::is_wired(file, &nodes);
        let place = self.graph_point(at);
        let items = [
            Some(item("canvas-copy", "Ctrl+C", copies, cx, Self::copy)),
            Some(item("canvas-cut", "Ctrl+X", copies, cx, Self::cut)),
            Some(item(
                "canvas-paste",
                "Ctrl+V",
                pastes,
                cx,
                move |this, cx| {
                    this.paste_copied(Some(place), cx);
                },
            )),
            Some(item(
                "canvas-duplicate",
                "Ctrl+D",
                copies,
                cx,
                Self::duplicate,
            )),
            None,
            Some(item("canvas-unwire", "", wired, cx, Self::unwire)),
            Some(item("delete", "Delete", true, cx, Self::remove_selected)),
        ];
        self.show_menu(at, items, window, cx);
    }

    /// Shows a menu of `items` at `at`; `None` is a line between them.
    fn show_menu(
        &mut self,
        at: Point<Pixels>,
        items: impl IntoIterator<Item = Option<PopupMenuItem>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let focus = self.focus.clone();
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.action_context(focus);
            items.into_iter().fold(menu, |menu, item| match item {
                Some(item) => menu.item(item),
                None => menu.separator(),
            })
        });
        let closed = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        });
        menu.focus_handle(cx).focus(window, cx);
        self.picker = None;
        self.hover = None;
        self.menu = Some(NodeMenu {
            menu,
            at,
            _closed: closed,
        });
        cx.notify();
    }
}

impl NodeMenu {
    pub(super) fn render(&self) -> impl IntoElement + use<> {
        let menu = anchored()
            .position(self.at)
            .snap_to_window_with_margin(px(8.))
            .child(self.menu.clone());
        deferred(menu).with_priority(1)
    }
}

/// An item that does `run`, with its shortcut `key` at the end.
fn item(
    name: &'static str,
    key: &'static str,
    enabled: bool,
    cx: &Context<'_, Editor>,
    run: impl Fn(&mut Editor, &mut Context<'_, Editor>) + 'static,
) -> PopupMenuItem {
    let editor = cx.entity().downgrade();
    PopupMenuItem::element(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .w_full()
            .justify_between()
            .gap(px(24.))
            .child(t(name))
            .child(div().text_size(SMALL).text_color(muted).child(key))
    })
    .accessibility_label(t(name))
    .disabled(!enabled)
    .on_click(move |_, _, cx| {
        let _ = editor.update(cx, &run);
    })
}
