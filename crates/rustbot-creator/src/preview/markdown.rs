//! The markdown Discord draws in a message: `**bold**`, `*italic*`, `__underline__`,
//! `~~strike~~`, `||spoiler||`, code, headings, lists, quotes and links.
// shortcut: a heading is bold at the text's own size.

/// How a piece of a message is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // each is a mark of its own, and they add up
pub(super) struct Look {
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) underline: bool,
    pub(super) strike: bool,
    pub(super) code: bool,
    pub(super) spoiler: bool,
    pub(super) muted: bool,
    pub(super) link: bool,
}

impl Look {
    fn and(self, other: Self) -> Self {
        Self {
            bold: self.bold || other.bold,
            italic: self.italic || other.italic,
            underline: self.underline || other.underline,
            strike: self.strike || other.strike,
            code: self.code || other.code,
            spoiler: self.spoiler || other.spoiler,
            muted: self.muted || other.muted,
            link: self.link || other.link,
        }
    }
}

/// How much markdown Discord draws in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rules {
    /// None, as in an embed's footer.
    Plain,
    /// Only within a line, as in an embed's title.
    Inline,
    /// All of it, with headings, lists and quotes.
    Full,
}

const PLAIN: Look = Look {
    bold: false,
    italic: false,
    underline: false,
    strike: false,
    code: false,
    spoiler: false,
    muted: false,
    link: false,
};
const LINK: Look = Look {
    link: true,
    ..PLAIN
};
const BOLD: Look = Look {
    bold: true,
    ..PLAIN
};
const MUTED: Look = Look {
    muted: true,
    ..PLAIN
};
const CODE: Look = Look {
    code: true,
    ..PLAIN
};

/// The marks around a text, longer ones first.
const MARKS: [(&str, Look); 6] = [
    ("**", BOLD),
    (
        "__",
        Look {
            underline: true,
            ..PLAIN
        },
    ),
    (
        "~~",
        Look {
            strike: true,
            ..PLAIN
        },
    ),
    (
        "||",
        Look {
            spoiler: true,
            ..PLAIN
        },
    ),
    ("*", ITALIC),
    ("_", ITALIC),
];
const ITALIC: Look = Look {
    italic: true,
    ..PLAIN
};

type Char = (char, Look);

/// `text` without its marks, in pieces that are each drawn one way.
pub(super) fn pieces(text: &str, rules: Rules) -> Vec<(String, Look)> {
    let mut out: Vec<Char> = Vec::new();
    if rules == Rules::Plain {
        out.extend(text.chars().map(|c| (c, PLAIN)));
    } else {
        let mut rest = text;
        while let Some((before, code, after)) = code_block(rest).filter(|_| rules == Rules::Full) {
            inline(&lines(before), PLAIN, true, &mut out);
            out.extend(code.chars().map(|c| (c, CODE)));
            rest = after;
        }
        let rest = if rules == Rules::Full {
            lines(rest)
        } else {
            rest.chars().map(|c| (c, PLAIN)).collect()
        };
        // An embed's title is no place for a link.
        inline(&rest, PLAIN, rules == Rules::Full, &mut out);
    }
    let mut pieces: Vec<(String, Look)> = Vec::new();
    for (c, look) in out {
        match pieces.last_mut() {
            Some((piece, last)) if *last == look => piece.push(c),
            _ => pieces.push((c.to_string(), look)),
        }
    }
    pieces
}

/// The first code block, between marks of three backticks, without the language named
/// after them, and what is around it.
fn code_block(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once("```")?;
    let (code, after) = rest.split_once("```")?;
    let code = match code.split_once('\n') {
        Some((language, code)) if language.chars().all(|c| c.is_ascii_alphanumeric()) => code,
        _ => code,
    };
    let code = code.trim_end_matches('\n');
    (!code.is_empty()).then_some((before, code, after))
}

/// The lines' own marks: a heading is bold, a small line and a quote's mark are muted, and
/// a list's dash is a dot.
fn lines(text: &str) -> Vec<Char> {
    let mut out = Vec::new();
    for line in text.split_inclusive('\n') {
        let start = line.len() - line.trim_start_matches(' ').len();
        let (space, body) = line.split_at(start);
        let heading = ["# ", "## ", "### "]
            .iter()
            .find_map(|mark| line.strip_prefix(mark));
        let (first, rest, look) = if let Some(rest) = heading {
            (String::new(), rest, BOLD)
        } else if let Some(rest) = line.strip_prefix("-# ") {
            (String::new(), rest, MUTED)
        } else if let Some(rest) = line.strip_prefix("> ") {
            ("> ".to_owned(), rest, PLAIN)
        } else if let Some(rest) = body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) {
            (format!("{space}• "), rest, PLAIN)
        } else {
            (String::new(), line, PLAIN)
        };
        out.extend(first.chars().map(|c| (c, MUTED)));
        out.extend(rest.chars().map(|c| (c, look)));
    }
    out
}

fn at(text: &[Char], ix: usize) -> Option<char> {
    text.get(ix).map(|(c, _)| *c)
}

fn starts(text: &[Char], ix: usize, mark: &str) -> bool {
    mark.chars()
        .enumerate()
        .all(|(n, c)| at(text, ix + n) == Some(c))
}

/// Draws the marks within lines, links if `links`, and a `\` that makes the next sign plain
/// text.
fn inline(text: &[Char], look: Look, links: bool, out: &mut Vec<Char>) {
    let mut ix = 0;
    'text: while let Some(&(c, own)) = text.get(ix) {
        if c == '\\'
            && let Some(&(next, own)) = text.get(ix + 1)
            && next.is_ascii_punctuation()
        {
            out.push((next, own.and(look)));
            ix += 2;
            continue;
        }
        if c == '`'
            && let Some(end) = code_end(text, ix)
        {
            let code = &text[ix + 1..end];
            out.extend(code.iter().map(|&(c, own)| (c, own.and(look).and(CODE))));
            ix = end + 1;
            continue;
        }
        if links && let Some((shown, end)) = link(text, ix) {
            // A text for the link may have marks; an address is drawn as it is.
            if c == '[' {
                inline(&text[shown], look.and(LINK), false, out);
            } else {
                let address = text[shown].iter();
                out.extend(address.map(|&(c, own)| (c, own.and(look).and(LINK))));
            }
            ix = end;
            continue;
        }
        for (mark, adds) in MARKS {
            if let Some(end) = closed(text, ix, mark) {
                inline(&text[ix + mark.len()..end], look.and(adds), links, out);
                ix = end + mark.len();
                continue 'text;
            }
        }
        out.push((c, own.and(look)));
        ix += 1;
    }
}

/// The link at `ix`: what of it is shown, and where it ends. It is `[text](address)`, an
/// address, or one in `<>`, which has no preview.
fn link(text: &[Char], ix: usize) -> Option<(std::ops::Range<usize>, usize)> {
    let address = |ix: usize| {
        let mark = ["https://", "http://"]
            .into_iter()
            .find(|mark| starts(text, ix, mark))?;
        let start = ix + mark.len();
        let end = (start..text.len())
            .find(|&end| at(text, end).is_none_or(|c| c.is_whitespace() || "<>)|".contains(c)))
            .unwrap_or(text.len());
        (end > start).then_some(end)
    };
    match at(text, ix)? {
        '[' => {
            let close = (ix + 1..text.len()).find(|&end| starts(text, end, "]("))?;
            let end = address(close + 2)?;
            let named = close > ix + 1 && at(text, end) == Some(')');
            named.then_some((ix + 1..close, end + 1))
        }
        '<' => {
            let end = address(ix + 1)?;
            (at(text, end) == Some('>')).then_some((ix + 1..end, end + 1))
        }
        'h' if ix == 0 || at(text, ix - 1).is_some_and(|c| !c.is_alphanumeric()) => {
            let mut end = address(ix)?;
            // The dot that ends the sentence is not the address's.
            while at(text, end - 1).is_some_and(|c| ".,:;!?'\"*_~".contains(c)) {
                end -= 1;
            }
            Some((ix..end, end))
        }
        _ => None,
    }
}

/// Where the code that starts with the backtick at `ix` ends.
fn code_end(text: &[Char], ix: usize) -> Option<usize> {
    let end = (ix + 1..text.len()).find(|&end| at(text, end) == Some('`'))?;
    (end > ix + 1).then_some(end)
}

/// Where the `mark` that closes the one at `ix` is, if both are marks and not text: not
/// around spaces for `*`, and not within a word for `_`, as in `a_name_like_this`.
fn closed(text: &[Char], ix: usize, mark: &str) -> Option<usize> {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let from = ix + mark.len();
    if !starts(text, ix, mark)
        || (mark == "_" && ix > 0 && word(at(text, ix - 1)))
        || (mark == "*" && space(at(text, from)))
    {
        return None;
    }
    let sign = mark.chars().next();
    let mut end = from;
    while end < text.len() {
        match at(text, end) {
            Some('\\') => {
                end += 2;
                continue;
            }
            Some('`') => {
                if let Some(code) = code_end(text, end) {
                    end = code + 1;
                    continue;
                }
            }
            _ => {}
        }
        if !starts(text, end, mark) {
            end += 1;
            continue;
        }
        let after = at(text, end + mark.len());
        if mark.len() == 1 && after == sign {
            // A longer mark, inside this one.
            end += 2;
            continue;
        }
        if end == from {
            // Nothing is between the marks.
            return None;
        }
        // The last of three signs belongs to this mark, the first to one inside it.
        let whole = after != sign;
        let fits = match mark {
            "*" => !space(at(text, end - 1)),
            "_" => !word(after),
            _ => true,
        };
        if whole && fits {
            return Some(end);
        }
        end += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Look, Rules, pieces};

    /// The pieces of `text`, each as `letters:text`, letters naming how it is drawn.
    fn drawn(text: &str, rules: Rules) -> Vec<String> {
        let letters = |look: Look| {
            [
                (look.bold, 'b'),
                (look.italic, 'i'),
                (look.underline, 'u'),
                (look.strike, 's'),
                (look.code, 'c'),
                (look.spoiler, 'h'),
                (look.muted, 'm'),
                (look.link, 'l'),
            ]
            .into_iter()
            .filter_map(|(on, letter)| on.then_some(letter))
            .collect::<String>()
        };
        pieces(text, rules)
            .into_iter()
            .map(|(piece, look)| format!("{}:{piece}", letters(look)))
            .collect()
    }

    #[test]
    fn marks_are_drawn_as_discord_does() {
        for (text, expected) in [
            ("Hi", vec![":Hi"]),
            (
                "**Hi** *you* __and__ ~~me~~",
                vec!["b:Hi", ": ", "i:you", ": ", "u:and", ": ", "s:me"],
            ),
            ("***both*** _this_", vec!["bi:both", ": ", "i:this"]),
            ("**a *b* c**", vec!["b:a ", "bi:b", "b: c"]),
            ("*a **b** c*", vec!["i:a ", "bi:b", "i: c"]),
            ("||boo|| `x **y**`", vec!["h:boo", ": ", "c:x **y**"]),
            // Text that only looks like marks.
            ("2 * 3 * 4", vec![":2 * 3 * 4"]),
            ("a_name_here", vec![":a_name_here"]),
            ("**open", vec![":**open"]),
            (r"\*not\* it", vec![":*not* it"]),
            ("", vec![]),
            ("`", vec![":`"]),
        ] {
            assert_eq!(drawn(text, Rules::Full), expected, "{text}");
        }
    }

    #[test]
    fn links_are_drawn_where_discord_takes_them() {
        for (text, expected) in [
            (
                "See [the **rules**](https://a.b/c_d_e) now",
                vec![":See ", "l:the ", "bl:rules", ": now"],
            ),
            ("https://a.b/_c_. Go", vec!["l:https://a.b/_c", ":_. Go"]),
            ("**https://a.b**", vec!["bl:https://a.b"]),
            ("<https://a.b> x", vec!["l:https://a.b", ": x"]),
            // Text that only looks like a link.
            ("[a](b)", vec![":[a](b)"]),
            ("[](https://a.b)", vec![":[](", "l:https://a.b", ":)"]),
            ("https:// x", vec![":https:// x"]),
        ] {
            assert_eq!(drawn(text, Rules::Full), expected, "{text}");
        }
        assert_eq!(drawn("[a](https://a.b)", Rules::Inline).len(), 1);
    }

    #[test]
    fn lines_and_code_blocks_have_marks_of_their_own() {
        assert_eq!(
            drawn("# Rules\n- one\n  - **two**\n> said\n-# small", Rules::Full),
            [
                "b:Rules\n",
                "m:• ",
                ":one\n",
                "m:  • ",
                "b:two",
                ":\n",
                "m:> ",
                ":said\n",
                "m:small"
            ]
        );
        assert_eq!(
            drawn("a ```rust\nlet x = \"**\";\n``` **b**", Rules::Full),
            [":a ", "c:let x = \"**\";", ": ", "b:b"]
        );
        // An embed's title has no headings, and its footer no marks at all.
        assert_eq!(drawn("# **a**", Rules::Inline), [":# ", "b:a"]);
        assert_eq!(drawn("# **a**", Rules::Plain), [":# **a**"]);
    }

    /// Whatever is typed, only marks are left out, and nothing hangs or panics.
    #[test]
    fn odd_texts_are_kept() {
        let signs = ["*", "_", "`", "~", "|", "\\", " ", "a", "\n", "#", "ż"];
        let mut seed = 7_usize;
        for _ in 0..3000 {
            let mut text = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 2_147_483_648;
                text.push_str(signs[(seed >> 8) % signs.len()]);
            }
            let letters = |text: &str| text.matches(['a', 'ż']).count();
            let shown: String = pieces(&text, Rules::Full)
                .into_iter()
                .map(|p| p.0)
                .collect();
            assert_eq!(letters(&shown), letters(&text), "{text:?} as {shown:?}");
        }
        let long = "*_".repeat(2000);
        assert_ne!(pieces(&long, Rules::Full), Vec::new());
    }
}
