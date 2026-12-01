//! The app's text in Fluent (D-024, D-037), in the language of the settings (D-130) or of
//! the system: Polish for `pl*`, English otherwise. A message missing in Polish falls back
//! to English.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{OnceLock, RwLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};

const ENGLISH: &str = include_str!("../locales/en/main.ftl");
const POLISH: &str = include_str!("../locales/pl/main.ftl");

/// Both languages, made once, so the language can change while the app runs.
struct Text {
    english: FluentBundle<FluentResource>,
    polish: FluentBundle<FluentResource>,
}

static TEXT: OnceLock<Text> = OnceLock::new();

/// Held by tests that change the plugins' texts, which all tests share.
#[cfg(test)]
pub(crate) static TEXT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The plugins' texts (D-189): plugin id, language and bundle.
static PLUGIN_TEXT: RwLock<Vec<(String, String, FluentBundle<FluentResource>)>> =
    RwLock::new(Vec::new());

/// The chosen language: [`SYSTEM`], [`EN`] or [`PL`].
static CHOSEN: AtomicU8 = AtomicU8::new(SYSTEM);
const SYSTEM: u8 = 0;
const EN: u8 = 1;
const PL: u8 = 2;

/// Uses these plugins' texts, as (plugin id, language, Fluent source), instead of the ones
/// before. A plugin only names its own nodes and fields: `node-<id>-…` and `prop-<id>-…`.
pub(crate) fn set_plugin_texts<'a>(texts: impl Iterator<Item = (&'a str, &'a str, &'a str)>) {
    let mut bundles = Vec::new();
    for (plugin, language, source) in texts {
        if !matches!(language, "en" | "pl") {
            continue;
        }
        let id = language.parse().expect("a valid language tag");
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        bundle.set_use_isolating(false);
        // A plugin's broken entries are left out rather than its whole text.
        let resource = FluentResource::try_new(source.to_owned()).unwrap_or_else(|(r, _)| r);
        let _ = bundle.add_resource(resource);
        bundles.push((plugin.to_owned(), language.to_owned(), bundle));
    }
    if let Ok(mut texts) = PLUGIN_TEXT.write() {
        *texts = bundles;
    }
}

/// The message `id` of a Fluent `source` that is not the app's, e.g. a downloaded
/// template's, in `language`; broken entries of it are left out.
pub(crate) fn format_in(source: &str, language: &str, id: &str) -> Option<String> {
    let tag = language.parse().ok()?;
    let mut bundle = FluentBundle::new_concurrent(vec![tag]);
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(source.to_owned()).unwrap_or_else(|(r, _)| r);
    bundle.add_resource(resource).ok()?;
    from(&bundle, id, None)
}

fn bundle(language: &str, source: &str) -> FluentBundle<FluentResource> {
    let id = language.parse().expect("a valid language tag");
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    // gpui would draw Fluent's invisible bidi isolation marks as boxes.
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(source.to_owned()).expect("valid Fluent");
    bundle
        .add_resource(resource)
        .expect("no message is defined twice");
    bundle
}

fn text() -> &'static Text {
    TEXT.get_or_init(|| Text {
        english: bundle("en", ENGLISH),
        polish: bundle("pl", POLISH),
    })
}

/// Whether the system's language is Polish.
fn system_is_polish() -> bool {
    static POLISH_SYSTEM: OnceLock<bool> = OnceLock::new();
    *POLISH_SYSTEM.get_or_init(|| {
        // The environment first, where it is set; Windows sets none of it (D-207).
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
            .or_else(sys_locale::get_locale)
            .is_some_and(|value| value.starts_with("pl"))
    })
}

/// Uses `language`, `en` or `pl`, or the system's for anything else, e.g. empty.
pub(crate) fn set_language(language: &str) {
    let chosen = match language {
        "en" => EN,
        "pl" => PL,
        _ => SYSTEM,
    };
    CHOSEN.store(chosen, Ordering::Relaxed);
}

/// The language of the app's text, `en` or `pl`.
pub(crate) fn language() -> &'static str {
    match CHOSEN.load(Ordering::Relaxed) {
        EN => "en",
        PL => "pl",
        _ if system_is_polish() => "pl",
        _ => "en",
    }
}

/// The message `id`.
pub(crate) fn t(id: &str) -> String {
    format(id, None).unwrap_or_else(|| id.to_owned())
}

/// The message `id`, or `fallback` if no language has it, e.g. a plugin's node name.
pub(crate) fn t_or(id: &str, fallback: &str) -> String {
    format(id, None).unwrap_or_else(|| fallback.to_owned())
}

/// The message `id` with its variables, e.g. `t_with("error-open", &[("error", "…")])`.
pub(crate) fn t_with(id: &str, args: &[(&str, &str)]) -> String {
    let mut fluent = FluentArgs::new();
    for &(name, value) in args {
        fluent.set(name, value.to_owned());
    }
    format(id, Some(&fluent)).unwrap_or_else(|| id.to_owned())
}

/// The message `id` with a number, whose form follows it, e.g. "1 command", "2 commands".
pub(crate) fn t_count(id: &str, count: usize) -> String {
    let mut fluent = FluentArgs::new();
    fluent.set("count", count);
    format(id, Some(&fluent)).unwrap_or_else(|| id.to_owned())
}

fn format(id: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
    let text = text();
    let chosen = if language() == "pl" {
        &text.polish
    } else {
        &text.english
    };
    [chosen, &text.english]
        .into_iter()
        .find_map(|bundle| from(bundle, id, args))
        .or_else(|| plugin_format(id, args))
}

fn from(
    bundle: &FluentBundle<FluentResource>,
    id: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    let pattern = bundle.get_message(id)?.value()?;
    let mut errors = Vec::new();
    Some(
        bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned(),
    )
}

/// `id` from the plugin it belongs to, in the chosen language or else in English.
fn plugin_format(id: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
    let texts = PLUGIN_TEXT.read().ok()?;
    let own = |plugin: &str| {
        [format!("node-{plugin}-"), format!("prop-{plugin}-")]
            .iter()
            .any(|prefix| id.starts_with(prefix.as_str()))
    };
    [language(), "en"].into_iter().find_map(|wanted| {
        texts
            .iter()
            .filter(|(plugin, language, _)| language == wanted && own(plugin))
            .find_map(|(_, _, bundle)| from(bundle, id, args))
    })
}

#[cfg(test)]
mod tests {
    /// A plugin's key, kept out of `t_or("…")` so the used-messages check skips it.
    const PLUGIN_KEY: &str = "node-demo-say";
    const OTHER_KEY: &str = "node-other-x";

    use std::collections::BTreeSet;

    fn ids(source: &str) -> BTreeSet<&str> {
        source
            .lines()
            .filter_map(|line| line.split_once(" = ").map(|(id, _)| id.trim()))
            .filter(|id| !id.starts_with('#'))
            .collect()
    }

    #[test]
    fn a_plugin_names_only_its_own_nodes() {
        let _texts = super::TEXT_LOCK.lock();
        super::set_plugin_texts(
            [
                ("demo", "en", "node-demo-say = Say\nnode-other-x = Spoof\n"),
                ("demo", "pl", "node-demo-say = Powiedz\n"),
                ("demo", "de", "node-demo-say = Sag\n"),
            ]
            .into_iter(),
        );
        let said = if super::language() == "pl" {
            "Powiedz"
        } else {
            "Say"
        };
        assert_eq!(super::t_or(PLUGIN_KEY, "?"), said);
        assert_eq!(super::t_or(OTHER_KEY, "?"), "?");
        super::set_plugin_texts(std::iter::empty());
        assert_eq!(super::t_or(PLUGIN_KEY, "?"), "?");
    }

    /// Polish has three forms for a number: 1, 2 to 4 but not 12 to 14, and the rest.
    #[test]
    fn a_number_chooses_its_form() {
        let polish = |count: usize| {
            let bundle = super::bundle("pl", super::POLISH);
            let mut args = super::FluentArgs::new();
            args.set("count", count);
            super::from(&bundle, "start-commands", Some(&args)).unwrap()
        };
        let forms = [1, 3, 12, 22].map(polish);
        assert_eq!(forms, ["1 komenda", "3 komendy", "12 komend", "22 komendy"]);
    }

    #[test]
    fn both_languages_have_the_same_messages() {
        super::bundle("en", super::ENGLISH);
        super::bundle("pl", super::POLISH);
        assert_eq!(ids(super::ENGLISH), ids(super::POLISH));
    }

    /// The built-in nodes, their pins and fields have names, as plugins will supply theirs.
    #[test]
    fn core_nodes_are_named() {
        let english = ids(super::ENGLISH);
        for node in rustbot_core::Registry::with_core().iter() {
            let node_id = node.id.replace('.', "-");
            assert!(
                english.contains(format!("node-{node_id}").as_str()),
                "{}",
                node.id
            );
            for pin in &node.pins {
                assert!(
                    english.contains(format!("pin-{}", pin.name).as_str()),
                    "{}",
                    pin.name
                );
            }
            for prop in &node.props {
                let id = format!("prop-{node_id}-{}", prop.name);
                assert!(english.contains(id.as_str()), "{id}");
            }
        }
        // Every value of a fixed list has a name, e.g. `choice-permission-ban_members`.
        for (list, choices) in [
            ("permission", rustbot_core::registry::Choices::Permission),
            ("comparison", rustbot_core::registry::Choices::Comparison),
            (
                "delete_messages",
                rustbot_core::registry::Choices::DeleteMessages,
            ),
            (
                "message_target",
                rustbot_core::registry::Choices::MessageTarget,
            ),
            (
                "channel_visibility",
                rustbot_core::registry::Choices::ChannelVisibility,
            ),
            ("thread_start", rustbot_core::registry::Choices::ThreadStart),
            ("code_result", rustbot_core::registry::Choices::CodeResult),
        ] {
            for value in choices.values() {
                let id = format!("choice-{list}-{value}");
                assert!(english.contains(id.as_str()), "{id}");
            }
        }
    }

    /// Every `t("…")` and `t_with("…"` in the source names an English message.
    #[test]
    fn every_message_used_exists() {
        let english = ids(super::ENGLISH);
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut files = vec![std::path::PathBuf::from(dir)];
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for call in ["t(\"", "t_with(\"", "t_or(\""] {
                for (at, _) in source.match_indices(call) {
                    // Not `split("` or `x.t("`: the call must start a name.
                    let before = source[..at].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                        continue;
                    }
                    let rest = &source[at + call.len()..];
                    let id = &rest[..rest.find('"').unwrap()];
                    if id != "…" {
                        assert!(english.contains(id), "{}: {id}", path.display());
                    }
                }
            }
        }
    }
}
