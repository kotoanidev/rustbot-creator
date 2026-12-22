//! The app's type scale, its icons, and chrome shared by several screens (D-222, D-223).
//!
//! gpui-kit sizes text in rems of the font size setting, and its small sizes are made for
//! 16 px: at the default 13 px, `text_xs` is 9.75 px. These sizes give 12 px secondary
//! text and 11 px labels at 13 px, and still follow the setting.

use std::borrow::Cow;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AssetSource, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Rems, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px, rems,
};

/// Secondary text: hints, paths, counts and the status bar.
pub(crate) const SMALL: Rems = rems(12. / 13.);
/// Labels in capitals, such as a side panel's name.
pub(crate) const CAPS: Rems = rems(11. / 13.);
/// A title over a form, such as the selected node's name.
pub(crate) const TITLE: Rems = rems(14. / 13.);

/// What a keyring error says to the user.
pub(crate) fn keyring_error(error: &rustbot_secrets::Error) -> String {
    use rustbot_secrets::Error;
    let key = match error {
        Error::Missing(_) => "error-keyring-missing",
        Error::Locked(_) => "error-keyring-locked",
        Error::Other(_) => "error-keyring",
    };
    crate::i18n::t_with(key, &[("error", &error.to_string())])
}

/// Empties the field of a secret that is kept elsewhere now, unless another was typed
/// since.
pub(crate) fn clear_kept(
    field: &Entity<InputState>,
    kept: &str,
    window: &mut Window,
    cx: &mut App,
) {
    field.update(cx, |field, cx| {
        if field.value().trim() == kept {
            field.set_value("", window, cx);
        }
    });
}

/// The header of a side panel: its name in capitals (D-222). The dock's own title bar is
/// left out, since it adds a menu with nothing in it.
pub(crate) fn panel_header(name: &str, cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .h(px(32.))
        .flex_shrink_0()
        .px(px(12.))
        .text_size(CAPS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(name.to_uppercase())
}

/// A titled part of a side panel's form, under a line across the panel (D-222). It
/// expects the form's 12 px side padding.
pub(crate) fn group(title: String, cx: &App) -> gpui_kit::Div {
    v_flex()
        .gap(px(6.))
        .mx(px(-12.))
        .mt(px(6.))
        .px(px(12.))
        .pt(px(10.))
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .h(px(22.))
                .flex()
                .items_center()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

/// A page of its own, such as Settings: on the canvas's colour, scrolling, its content in
/// a column of a width that is easy to read.
pub(crate) fn page(id: &'static str, content: Div, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .bg(crate::panels::canvas_color(theme))
        .text_color(theme.foreground)
        .child(
            content
                .w_full()
                .max_w(px(980.))
                .px(px(40.))
                .py(px(28.))
                .gap(px(28.)),
        )
}

/// `button` on a row that is clickable itself: a click on it is not a click on the row.
pub(crate) fn on_row(button: impl IntoElement) -> impl IntoElement {
    // The button hears of the click first, and what is under it never does.
    div()
        .id("on-row")
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(button)
}

/// The name of a page or a part of it.
pub(crate) fn heading(text: String) -> Div {
    div()
        .text_size(TITLE)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

/// Quiet text: a hint or a state.
pub(crate) fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(SMALL)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Rows in one frame, with lines between them.
pub(crate) fn list(rows: impl IntoIterator<Item = Div>, cx: &App) -> Div {
    let theme = cx.theme();
    let border = theme.border;
    let rows = rows.into_iter().enumerate();
    v_flex()
        .bg(theme.background)
        .border_1()
        .border_color(border)
        .rounded(px(8.))
        .overflow_hidden()
        .children(
            rows.map(move |(ix, row)| {
                row.when(ix > 0, |row| row.border_t_1().border_color(border))
            }),
        )
}

/// A row of a [`list`]: a name with a hint under it, and after them what changes it.
pub(crate) fn row(name: impl IntoElement, about: Option<Div>) -> Div {
    h_flex()
        .min_h(px(48.))
        .px(px(14.))
        .py(px(8.))
        .gap(px(16.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(name)
                .children(about),
        )
}

/// How far a thing to do is: done, or its number, brighter when it is its turn.
pub(crate) fn step_mark(number: usize, done: bool, current: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let mark = div()
        .size(px(20.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center();
    if done {
        return mark.child(
            Icon::new(IconName::CircleCheck)
                .size(px(18.))
                .text_color(theme.success),
        );
    }
    let (color, background) = if current {
        (theme.primary_foreground, theme.primary)
    } else {
        (theme.muted_foreground, theme.secondary)
    };
    mark.rounded_full()
        .bg(background)
        .text_color(color)
        .text_size(CAPS)
        .child(number.to_string())
}

/// Whether something was found, as an icon.
pub(crate) fn state_mark(found: bool, cx: &App) -> Icon {
    let theme = cx.theme();
    let (icon, color) = if found {
        (IconName::CircleCheck, theme.success)
    } else {
        (IconName::TriangleAlert, theme.warning)
    };
    Icon::new(icon).size(px(16.)).text_color(color)
}

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        ArrowRight,
        Braces,
        ClipboardList,
        Cloud,
        Code,
        Database,
        Dices,
        DoorOpen,
        Equal,
        FileCode,
        Gavel,
        GitBranch,
        Hash,
        Heart,
        Hourglass,
        Image,
        LayoutTemplate,
        ListChecks,
        Lock,
        MessageSquare,
        MessageSquareText,
        MessagesSquare,
        MousePointerClick,
        Package,
        Pencil,
        Pin,
        PinOff,
        Power,
        Scan,
        Server,
        Shield,
        ShieldCheck,
        SquareSlash,
        Store,
        Tag,
        Terminal,
        Timer,
        Trash,
        Trophy,
        UserMinus,
        UserPlus,
        UserX,
        Zap
    ]
);

/// gpui-kit's icons, and the few more the app draws.
pub(crate) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        // gpui-kit's own source fails on a path it does not have, so it is asked last.
        match ExtraIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource as _;
    use gpui_kit::assets::IconName;

    /// Every icon the app names loads, from gpui-kit's set or the app's own.
    #[test]
    fn the_icons_load() {
        let nodes = rustbot_core::Registry::with_core();
        let nodes = nodes
            .iter()
            .map(|kind| crate::summary::icon(&kind.id, Some(kind.category)));
        for icon in [
            IconName::ArrowLeft,
            IconName::ArrowRight,
            IconName::Bot,
            IconName::Braces,
            IconName::ChevronDown,
            IconName::ChevronRight,
            IconName::DoorOpen,
            IconName::ExternalLink,
            IconName::Eye,
            IconName::GitBranch,
            IconName::File,
            IconName::FolderOpen,
            IconName::Image,
            IconName::LayoutTemplate,
            IconName::ListChecks,
            IconName::Package,
            IconName::Palette,
            IconName::Scan,
            IconName::Server,
            IconName::Settings,
            IconName::Shield,
            IconName::Store,
            IconName::Trash,
            IconName::Undo2,
            IconName::CircleCheck,
            IconName::CircleX,
            IconName::Close,
            IconName::RefreshCw,
            IconName::TriangleAlert,
            IconName::Zap,
        ]
        .into_iter()
        .chain(nodes)
        {
            let path = icon.path();
            assert!(super::Assets.load(&path).unwrap().is_some(), "{path}");
        }
    }
}
