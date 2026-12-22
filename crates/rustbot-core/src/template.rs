//! Text templates: `Pong, {user.name}!`, with `{{` and `}}` for literal braces (D-047,
//! D-051).

/// A piece of a parsed template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Text copied as is.
    Text(String),
    /// A variable path, e.g. `["user", "name"]` for `{user.name}`.
    Var(Vec<String>),
}

/// A template that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    /// A `{` without its `}`.
    #[error("`{{` at byte {0} is never closed")]
    Unclosed(usize),
    /// A `}` without a `{`. Write `}}` for a literal brace.
    #[error("`}}` at byte {0} has no opening `{{` (write `}}}}` for a literal brace)")]
    Stray(usize),
    /// `{}` or a path with an empty part, like `{user.}`.
    #[error("empty variable at byte {0}")]
    Empty(usize),
}

/// Splits a template into text and variables.
///
/// # Errors
/// A brace that is not closed, a stray `}`, or an empty variable.
pub fn parse(template: &str) -> Result<Vec<Segment>, TemplateError> {
    let mut segments = Vec::new();
    let mut text = String::new();
    let mut chars = template.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '{' if chars.peek().is_some_and(|&(_, next)| next == '{') => {
                chars.next();
                text.push('{');
            }
            '}' if chars.peek().is_some_and(|&(_, next)| next == '}') => {
                chars.next();
                text.push('}');
            }
            '}' => return Err(TemplateError::Stray(at)),
            '{' => {
                let mut path = String::new();
                loop {
                    match chars.next() {
                        Some((_, '}')) => break,
                        Some((_, c)) => path.push(c),
                        None => return Err(TemplateError::Unclosed(at)),
                    }
                }
                let parts: Vec<String> = path.split('.').map(|p| p.trim().to_owned()).collect();
                if parts.iter().any(String::is_empty) {
                    return Err(TemplateError::Empty(at));
                }
                if !text.is_empty() {
                    segments.push(Segment::Text(std::mem::take(&mut text)));
                }
                segments.push(Segment::Var(parts));
            }
            c => text.push(c),
        }
    }
    if !text.is_empty() {
        segments.push(Segment::Text(text));
    }
    Ok(segments)
}

/// Whether `template` has no variables, so it is only its text. One that does not parse is
/// not literal.
#[must_use]
pub fn is_literal(template: &str) -> bool {
    parse(template).is_ok_and(|segments| segments.iter().all(|s| matches!(s, Segment::Text(_))))
}

/// The number typed into a field, if it is one. It must be finite: `inf`, `nan` and
/// `1e999` parse too, but nothing can count with them.
#[must_use]
pub fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

/// Whether the template reads memory variable `name`, as `{memory.<name>…}` (D-108).
#[must_use]
pub fn uses_memory(template: &str, name: &str) -> bool {
    parse(template).is_ok_and(|segments| {
        segments.iter().any(|segment| {
            matches!(segment, Segment::Var(path)
                if path.len() >= 2 && path[0] == "memory" && path[1] == name)
        })
    })
}

/// The template with memory variable `old` renamed to `new` (D-109), or `None` when it
/// does not read `old` or does not parse. The rest of the text stays as it was.
#[must_use]
pub fn rename_memory(template: &str, old: &str, new: &str) -> Option<String> {
    rename(template, new, |path| {
        (path.len() >= 2 && path[0] == "memory" && path[1] == old).then_some(1)
    })
}

/// The template with `{<group>.<old>…}`, e.g. `{option.target.mention}`, reading
/// `{<group>.<new>…}`, also where it says whose memory is read:
/// `{memory.warnings.option.target}`. `None` when it does not read it or does not parse.
#[must_use]
pub fn rename_variable(template: &str, group: &str, old: &str, new: &str) -> Option<String> {
    rename(template, new, |path| {
        let start = if path[0] == "memory" { 2 } else { 0 };
        (path.len() >= start + 2 && path[start] == group && path[start + 1] == old)
            .then_some(start + 1)
    })
}

/// The template with a part of some of its variables replaced by `new`: the one whose
/// index `find` gives for a variable's path. `None` when there is none, or when the
/// template does not parse.
fn rename(template: &str, new: &str, find: impl Fn(&[&str]) -> Option<usize>) -> Option<String> {
    parse(template).ok()?;
    let mut found = false;
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let at = &rest[start..];
        if let Some(after) = at.strip_prefix("{{") {
            out.push_str("{{");
            rest = after;
            continue;
        }
        // It parsed, so the placeholder is closed.
        let end = at.find('}')?;
        let mut parts: Vec<&str> = at[1..end].split('.').map(str::trim).collect();
        if let Some(ix) = find(&parts) {
            found = true;
            parts[ix] = new;
            out.push('{');
            out.push_str(&parts.join("."));
            out.push('}');
        } else {
            out.push_str(&at[..=end]);
        }
        rest = &at[end + 1..];
    }
    out.push_str(rest);
    found.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::{Segment, TemplateError, parse, rename_memory, rename_variable, uses_memory};

    /// An option is renamed where it is read, and where it says whose memory is read, but
    /// not where a memory variable or another group has its name.
    #[test]
    fn options_are_renamed() {
        let text = "{option.who} { option . who . mention } {memory.xp.option.who} \
                    {memory.option.who} {field.who} {{option.who}} {option.whom}";
        assert_eq!(
            rename_variable(text, "option", "who", "target").as_deref(),
            Some(
                "{option.target} {option.target.mention} {memory.xp.option.target} \
                 {memory.option.who} {field.who} {{option.who}} {option.whom}"
            )
        );
        assert_eq!(rename_variable(text, "option", "target", "who"), None);
        assert_eq!(rename_variable("{option.who", "option", "who", "x"), None);
    }

    #[test]
    fn memory_variables_are_found_and_renamed() {
        let text =
            "{{memory.xp}} {memory.xp} { memory . xp . option.target }}} {memory.xpp} {user.name}";
        assert!(uses_memory(text, "xp"));
        assert!(!uses_memory(text, "x"));
        assert_eq!(
            rename_memory(text, "xp", "level").as_deref(),
            Some(
                "{{memory.xp}} {memory.level} {memory.level.option.target}}} {memory.xpp} {user.name}"
            )
        );
        assert_eq!(rename_memory("{memory.xpp}", "xp", "level"), None);
        assert_eq!(rename_memory("{memory.xp", "xp", "level"), None);
    }

    fn var(path: &str) -> Segment {
        Segment::Var(path.split('.').map(str::to_owned).collect())
    }

    fn text(s: &str) -> Segment {
        Segment::Text(s.to_owned())
    }

    #[test]
    fn parses_text_and_variables() {
        assert_eq!(
            parse("Pong, {user.name}!").unwrap(),
            vec![text("Pong, "), var("user.name"), text("!")]
        );
        assert_eq!(parse("{ server.name }").unwrap(), vec![var("server.name")]);
        assert_eq!(parse("").unwrap(), vec![]);
    }

    #[test]
    fn doubled_braces_are_literal() {
        assert_eq!(
            parse("{{not a var}} {user.id}").unwrap(),
            vec![text("{not a var} "), var("user.id")]
        );
    }

    #[test]
    fn errors() {
        assert_eq!(parse("Hi {user.name"), Err(TemplateError::Unclosed(3)));
        assert_eq!(parse("Hi }"), Err(TemplateError::Stray(3)));
        assert_eq!(parse("{}"), Err(TemplateError::Empty(0)));
        assert_eq!(parse("{user.}"), Err(TemplateError::Empty(0)));
    }
}
