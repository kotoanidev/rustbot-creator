//! The bot's and the build's output, in the bottom panel.

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::link::Link;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex};
use gpui_kit::{
    AnyElement, ClipboardItem, Context, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, StatefulInteractiveElement as _,
    Styled as _, TextStyleRefinement, Window, div, px,
};

use crate::i18n::{t, t_with};
use crate::state::{AppState, Level, Line, Source};
use crate::ui::SMALL;

/// How many lines are drawn at first, and added by each "Show earlier lines". Drawing takes
/// time for each line, and the app keeps up to 5000 (C-079).
const PAGE: usize = 500;

pub(crate) struct Logs {
    focus: FocusHandle,
    state: Entity<AppState>,
    scroll: ScrollHandle,
    /// New lines are followed until the user scrolls up to read, and again from the end.
    follow: bool,
    /// The number of the first line drawn, the dropped ones counted. It stays while the
    /// user reads.
    first: usize,
}

super::dock_panel!(
    Logs,
    "Logs",
    "panel-logs",
    fn toolbar_buttons(
        &mut self,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<Vec<Button>> {
        let (state, copied) = (self.state.clone(), self.state.clone());
        Some(vec![
            Button::new("logs-copy")
                .ghost()
                .xsmall()
                .icon(IconName::Copy)
                .tooltip(t("logs-copy"))
                .on_click(move |_, _, cx| {
                    let text = all(&copied.read(cx).logs);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }),
            Button::new("logs-clear")
                .ghost()
                .xsmall()
                .icon(IconName::Trash)
                .tooltip(t("logs-clear"))
                .on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| {
                        state.logs.clear();
                        cx.notify();
                    });
                }),
        ])
    }
);

impl Logs {
    pub(crate) fn new(state: Entity<AppState>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            focus: cx.focus_handle(),
            state,
            scroll: ScrollHandle::new(),
            follow: true,
            first: 0,
        }
    }

    /// "Show earlier lines": the line at the top stays there, with more above it.
    fn show_earlier(&mut self, cx: &mut Context<'_, Self>) {
        let dropped = self.state.read(cx).logs_dropped;
        let before = self.first.max(dropped);
        self.first = before.saturating_sub(PAGE).max(dropped);
        self.follow = false;
        // The button is above the lines while some are left.
        let button = usize::from(self.first > dropped);
        self.scroll
            .scroll_to_top_of_item(before - self.first + button);
        cx.notify();
    }
}

/// Every line, for pasting elsewhere, e.g. into a question about an error.
fn all(logs: &[Line]) -> String {
    logs.iter().fold(String::new(), |mut text, line| {
        text.push_str(&line.text);
        text.push('\n');
        text
    })
}

impl Render for Logs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let (logs, dropped) = (&state.logs, state.logs_dropped);
        if logs.is_empty() {
            self.follow = true;
            return super::placeholder(t("logs-empty"), cx).into_any_element();
        }
        let end = dropped + logs.len();
        // The lines read may be gone.
        self.follow |= self.first >= end;
        if self.follow {
            self.first = end.saturating_sub(PAGE);
            self.scroll.scroll_to_bottom();
        }
        let first = self.first.saturating_sub(dropped);
        let theme = cx.theme();
        let earlier = (first > 0).then(|| {
            let count = first.to_string();
            h_flex().pb(px(4.)).child(
                Button::new("logs-earlier")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ArrowUp)
                    .label(t_with("logs-earlier", &[("count", &count)]))
                    .on_click(cx.listener(|this, _, _, cx| this.show_earlier(cx))),
            )
        });
        let to_end = (!self.follow).then(|| {
            Button::new("logs-end")
                .outline()
                .small()
                .icon(IconName::ArrowDown)
                .label(t("logs-end"))
                .bg(theme.background)
                .shadow_sm()
                .absolute()
                .bottom(px(10.))
                .right(px(18.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.follow = true;
                    cx.notify();
                }))
        });
        // shortcut: every line from `first` on is an element; a virtual list would need a
        // selection of its own, over lines that are not drawn.
        let lines = div()
            .id("logs")
            // A click focuses the panel, so Ctrl+C reaches the window's copy of the selection.
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .size_full()
            .overflow_y_scroll()
            // Heard after the panel has scrolled.
            .on_scroll(cx.listener(|this, _, _, cx| {
                let left = this.scroll.max_offset().y + this.scroll.offset().y;
                let follow = left < px(12.);
                if this.follow != follow {
                    this.follow = follow;
                    cx.notify();
                }
            }))
            .p(px(8.))
            .font_family(theme.mono_font_family.clone())
            .text_size(SMALL)
            .children(earlier)
            .children(
                logs.iter()
                    .enumerate()
                    .skip(first)
                    .map(|(ix, line)| render_line(dropped + ix, line, theme)),
            );
        div()
            .relative()
            .size_full()
            .child(lines)
            .children(to_end)
            .into_any_element()
    }
}

/// A line as selectable text, coloured by its level and source (D-075), or a link that
/// opens in the browser when the line is only a web address, like the invite link a bot
/// prints when it is not on its test server (D-072).
// shortcut: only whole-line links are clickable; find links inside lines when bots print them.
fn render_line(ix: usize, line: &Line, theme: &Theme) -> AnyElement {
    if let Some(address) = link(&line.text) {
        return Link::new(("log-link", ix))
            .href(address.to_owned())
            .child(address.to_owned())
            .into_any_element();
    }
    let color = match (line.level, line.source) {
        (Level::Error, _) => theme.danger,
        (Level::Warn, _) => theme.warning,
        // The build's output is quieter than the bot's, so the two are told apart.
        (Level::Info, Source::Build) => theme.muted_foreground,
        (Level::Info, Source::App | Source::Bot) => theme.foreground,
    };
    // The app's own lines, such as "Building the bot…", mark where each step starts.
    let font_weight = (line.source == Source::App).then_some(FontWeight::SEMIBOLD);
    // Each line is its own run; the window's selection spans runs in document order.
    SelectableText::new(("log", ix), line.text.clone())
        .document_order(ix as u64)
        .text_style(TextStyleRefinement {
            color: Some(color),
            font_weight,
            ..TextStyleRefinement::default()
        })
        .into_any_element()
}

/// The web address a line consists of, if it is nothing else.
fn link(line: &str) -> Option<&str> {
    let address = line.trim();
    (address.starts_with("https://") && !address.contains(char::is_whitespace)).then_some(address)
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Modifiers, MouseButton, TestAppContext, point};

    use super::*;

    /// A drag across two lines selects both, and Ctrl+C copies them, through the window
    /// root the app opens (D-075).
    #[gpui_kit::test]
    fn a_selection_spans_lines_and_copies(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let state = cx.new(|cx| AppState::new(project, cx));
            state.update(cx, |state, _| {
                state.log("Building the bot".to_owned());
                state.push(Line::output(Source::Bot, "Ready as bot".to_owned(), false));
            });
            let logs = cx.new(|cx| Logs::new(state, cx));
            Root::new(logs, window, cx)
        });
        draw(cx);
        // From the first character of line 1 to past the end of line 2, which spans
        // y = 32–56 at the 16 px of the tests.
        cx.simulate_mouse_down(
            point(px(9.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        let end = point(px(400.), px(45.));
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        draw(cx);
        cx.simulate_keystrokes("ctrl-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("Building the bot\nReady as bot"));
    }

    /// New lines are followed at the end, but not while the user reads earlier ones.
    #[gpui_kit::test]
    fn reading_earlier_lines_is_left_alone(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut found = None;
        let (logs, cx) = cx.add_window_view(|_, cx| {
            let state = cx.new(|cx| AppState::new(project, cx));
            found = Some(state.clone());
            Logs::new(state, cx)
        });
        let state = found.unwrap();
        let add = |count: usize, cx: &mut gpui_kit::VisualTestContext| {
            state.update(cx, |state, cx| {
                for ix in 0..count {
                    state.log(format!("line {ix}"));
                }
                cx.notify();
            });
            cx.run_until_parked();
            draw(cx);
        };
        let left = |cx: &mut gpui_kit::VisualTestContext| {
            logs.read_with(cx, |logs, _| {
                logs.scroll.max_offset().y + logs.scroll.offset().y
            })
        };
        let wheel = |lines: f32, cx: &mut gpui_kit::VisualTestContext| {
            cx.simulate_event(gpui_kit::ScrollEvent {
                position: point(px(50.), px(50.)),
                delta: gpui_kit::ScrollDelta::Lines(point(0., lines)),
                ..Default::default()
            });
            draw(cx);
        };
        add(300, cx);
        assert!(left(cx) < px(1.));
        wheel(20., cx);
        let read = logs.read_with(cx, |logs, _| logs.scroll.offset());
        assert!(left(cx) > px(100.));
        add(50, cx);
        assert_eq!(logs.read_with(cx, |logs, _| logs.scroll.offset()), read);
        wheel(-900., cx);
        add(50, cx);
        assert!(left(cx) < px(1.));
        // Of a long log the end is drawn, and more of it on request, in the same place.
        add(1000, cx);
        assert_eq!(logs.read_with(cx, |logs, _| logs.first), 1400 - PAGE);
        wheel(9000., cx);
        logs.update(cx, Logs::show_earlier);
        draw(cx);
        assert_eq!(logs.read_with(cx, |logs, _| logs.first), 1400 - 2 * PAGE);
        assert!(logs.read_with(cx, |logs, _| logs.scroll.offset().y) < px(-1000.));
        add(50, cx);
        assert_eq!(logs.read_with(cx, |logs, _| logs.first), 1400 - 2 * PAGE);
        logs.update(cx, Logs::show_earlier);
        draw(cx);
        assert_eq!(logs.read_with(cx, |logs, _| logs.first), 0);
        // Lines that are dropped are not those that are read.
        logs.update(cx, |logs, _| logs.first = 1200);
        draw(cx);
        let read = logs.read_with(cx, |logs, _| logs.scroll.offset());
        add(4000, cx);
        assert_eq!(state.read_with(cx, |state, _| state.logs_dropped), 500);
        assert_eq!(logs.read_with(cx, |logs, _| logs.scroll.offset()), read);
        assert_eq!(logs.read_with(cx, |logs, _| logs.first), 1200);
        // Back at the end, only the end is drawn again.
        wheel(-90000., cx);
        add(1, cx);
        assert_eq!(logs.read_with(cx, |logs, _| logs.first), 5451 - PAGE);
        assert!(left(cx) < px(1.));
    }

    fn draw(cx: &mut gpui_kit::VisualTestContext) {
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
    }

    #[test]
    fn only_a_line_that_is_a_web_address_is_a_link() {
        let url = "https://discord.com/oauth2/authorize?client_id=1&scope=bot";
        assert_eq!(super::link(&format!("  {url} ")), Some(url));
        assert_eq!(super::link(&format!("invite: {url}")), None);
        assert_eq!(super::link("http://example.com"), None);
        assert_eq!(super::link("Ready as bot#0001"), None);
    }
}
