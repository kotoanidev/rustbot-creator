//! Emoji in the app's own texts (D-229). gpui's text renderer leaves `COLRv1` emoji blank,
//! which is the only kind Fedora has (gpui-kit#4267), but it still makes room for them.
//! Its SVG renderer draws them in colour, so each emoji is painted into its room as a
//! small SVG image of that emoji, in the system emoji font. Text inputs belong to
//! gpui-kit, and their emoji stay blank until the fix is released.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui_kit::{
    App, Bounds, Corners, Div, ParentElement as _, Pixels, RenderImage, SharedString, Styled as _,
    StyledText, TextLayout, Window, canvas, div, point, px, size,
};

/// The emoji fonts tried in order, as gpui's own SVG renderer does on Linux.
const FONTS: &str = "Noto Color Emoji, Twitter Color Emoji, JoyPixels, Emoji One";

/// `text` as a text element with its emoji drawn.
pub(crate) fn text(text: impl Into<SharedString>) -> Div {
    let text = text.into();
    styled(StyledText::new(text.clone()), &text)
}

/// `styled`, whose text is `text`, with its emoji drawn over the room it leaves.
pub(crate) fn styled(styled: StyledText, text: &str) -> Div {
    let found: Vec<(Range<usize>, SharedString)> = spans(text)
        .into_iter()
        .map(|span| (span.clone(), SharedString::from(text[span].to_owned())))
        .collect();
    // Other systems draw emoji in text themselves.
    if found.is_empty() || !cfg!(target_os = "linux") {
        return div().child(styled);
    }
    let layout = styled.layout().clone();
    div().relative().child(styled).child(
        canvas(
            |_, _, _| {},
            move |_, (), window, cx| paint(&layout, &found, window, cx),
        )
        .absolute()
        .size_full(),
    )
}

fn paint(
    layout: &TextLayout,
    found: &[(Range<usize>, SharedString)],
    window: &mut Window,
    cx: &mut App,
) {
    let line = layout.line_height();
    for (span, emoji) in found {
        let (Some(mut start), Some(end)) = (
            layout.position_for_index(span.start),
            layout.position_for_index(span.end),
        ) else {
            continue;
        };
        // gpui puts the point where a line wraps at the end of the upper line, but an
        // emoji there starts the lower one.
        if end.y > start.y {
            start = point(layout.bounds().origin.x, end.y);
        }
        // An emoji cut off by "…" has no room.
        let room = end.x - start.x;
        if room <= px(1.) {
            continue;
        }
        let side = room.min(line);
        let origin = point(start.x + (room - side) / 2., start.y + (line - side) / 2.);
        let Some(image) = image(emoji, side, window.scale_factor(), cx) else {
            continue;
        };
        let bounds = Bounds::new(origin, size(side, side));
        // shortcut: a failed paint leaves the room blank, as before D-229.
        let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
    }
}

/// An emoji, its side and the window's scale, the last two in quarter pixels.
type Key = (SharedString, u32, u32);

thread_local! {
    /// Each emoji at each size, drawn once: painting a new image every frame would fill
    /// the sprite atlas.
    // shortcut: never emptied; a project shows few distinct emoji at a few sizes.
    static IMAGES: RefCell<HashMap<Key, Option<Arc<RenderImage>>>> =
        RefCell::new(HashMap::new());
}

fn image(emoji: &SharedString, side: Pixels, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let side = f32::from(side);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "sizes in quarter pixels, small and positive"
    )]
    let key = (
        emoji.clone(),
        (side * 4.).round() as u32,
        (scale * 4.).round() as u32,
    );
    IMAGES.with_borrow_mut(|images| {
        images
            .entry(key)
            .or_insert_with(|| {
                cx.svg_renderer()
                    .render_single_frame(svg(emoji, side).as_bytes(), scale)
                    .ok()
            })
            .clone()
    })
}

/// An SVG of `emoji`, `side` pixels square. An emoji font's glyph is about 1.25 em wide,
/// and its middle about 0.38 em above the baseline.
fn svg(emoji: &str, side: f32) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="0 0 100 100"><text x="50" y="80" font-size="80" text-anchor="middle" font-family="{FONTS}">{emoji}</text></svg>"#
    )
}

/// The byte ranges of the emoji in `text`, each with its modifiers and joined parts.
pub(crate) fn spans(text: &str) -> Vec<Range<usize>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let end_of = |ix: usize| chars.get(ix).map_or(text.len(), |&(at, _)| at);
    let mut spans = Vec::new();
    let mut ix = 0;
    while ix < chars.len() {
        let (start, c) = chars[ix];
        let next = chars.get(ix + 1).map(|&(_, c)| c);
        let keycap = matches!(c, '0'..='9' | '#' | '*')
            && (next == Some('\u{20e3}')
                || (next == Some('\u{fe0f}')
                    && chars.get(ix + 2).map(|&(_, c)| c) == Some('\u{20e3}')));
        if !(pictographic(c) || (next == Some('\u{fe0f}') && !c.is_ascii()) || keycap) {
            ix += 1;
            continue;
        }
        let flag = is_regional(c) && next.is_some_and(is_regional);
        ix += if flag { 2 } else { 1 };
        while let Some(&(_, c)) = chars.get(ix) {
            // A joined part may be a symbol shown as text alone, such as ♀ in 🏃‍♀️.
            if c == '\u{200d}' && chars.get(ix + 1).is_some_and(|&(_, c)| !c.is_ascii()) {
                ix += 2;
            } else if is_modifier(c) {
                ix += 1;
            } else {
                break;
            }
        }
        spans.push(start..end_of(ix));
    }
    spans
}

/// Characters shown as emoji by default (Unicode's `Emoji_Presentation`, and the
/// pictographs above the Basic Multilingual Plane).
fn pictographic(c: char) -> bool {
    matches!(u32::from(c),
        0x1F000..=0x1FAFF
        | 0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE
        | 0x2614..=0x2615 | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB
        | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2..=0x26F3
        | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E
        | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C
        | 0x2B50 | 0x2B55)
}

fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// A variation selector, skin tone, keycap or tag that belongs to the emoji before it.
fn is_modifier(c: char) -> bool {
    matches!(c, '\u{fe0f}' | '\u{20e3}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}')
}

#[cfg(test)]
mod tests {
    use super::spans;

    fn found(text: &str) -> Vec<&str> {
        spans(text).into_iter().map(|span| &text[span]).collect()
    }

    #[test]
    fn finds_emoji_with_their_parts() {
        assert_eq!(found("with 👍 and 👎 to vote"), ["👍", "👎"]);
        assert_eq!(found("✅ done ❌"), ["✅", "❌"]);
        assert_eq!(found("❤️ ⚠️"), ["❤️", "⚠️"]);
        assert_eq!(found("👋🏽 hi"), ["👋🏽"]);
        assert_eq!(found("👩‍💻 codes"), ["👩‍💻"]);
        assert_eq!(found("🏃‍♀️ runs"), ["🏃‍♀️"]);
        assert_eq!(found("🇵🇱🇬🇧"), ["🇵🇱", "🇬🇧"]);
        assert_eq!(found("press 1️⃣ or #️⃣"), ["1️⃣", "#️⃣"]);
    }

    #[test]
    fn leaves_text_alone() {
        let none: [&str; 0] = [];
        assert_eq!(
            found("Banned {option.target.mention}. 100% / #general * 2"),
            none
        );
        // Shown as text by default, so the text renderer draws it.
        assert_eq!(found("⚠ a warning"), none);
    }
}
