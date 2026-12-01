//! The app's type scale, its icons, and chrome shared by several screens (D-222, D-223).
//!
//! gpui-kit sizes text in rems of the font size setting, and its small sizes are made for
//! 16 px: at the default 13 px, `text_xs` is 9.75 px. These sizes give 12 px secondary
//! text and 11 px labels at 13 px, and still follow the setting.

use std::borrow::Cow;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    App, AssetSource, FontWeight, IntoElement, ParentElement as _, Rems, SharedString, Styled as _,
    div, px, rems,
};

/// Secondary text: hints, paths, counts and the status bar.
pub(crate) const SMALL: Rems = rems(12. / 13.);
/// Labels in capitals, such as a side panel's name.
pub(crate) const CAPS: Rems = rems(11. / 13.);
/// A title over a form, such as the selected node's name.
pub(crate) const TITLE: Rems = rems(14. / 13.);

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
            IconName::ListChecks,
            IconName::Package,
            IconName::Scan,
            IconName::Server,
            IconName::Settings,
            IconName::Shield,
            IconName::Store,
            IconName::Trash,
            IconName::Undo2,
            IconName::Close,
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
