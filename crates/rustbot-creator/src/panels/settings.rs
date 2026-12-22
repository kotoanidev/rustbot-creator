//! Settings (D-130): an editor tab with the language, the theme (D-127), the font size and
//! the private toolchain's state.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    AppContext as _, Context, Div, Entity, FocusHandle, IntoElement, ParentElement as _,
    PathPromptOptions, PromptLevel, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};

use crate::i18n::{t, t_with};
use crate::settings::{self, FONT_SIZES};
use crate::ui::{heading, hint, list, page, row};

type Choice = Entity<SelectState<Vec<SharedString>>>;

/// Settings asks the workspace to open the first-run wizard again.
pub(crate) struct OpenWizard;

pub(crate) struct SettingsPanel {
    focus: FocusHandle,
    /// Only the language, theme and font size, as the wizard's first step shows them.
    compact: bool,
    language: Choice,
    theme: Choice,
    font_size: Choice,
    /// The themes the theme list shows after "Follow the system", to notice new ones.
    themes: Vec<SharedString>,
    /// The toolchain's state and the build cache's bytes, once they are measured.
    toolchain: Option<Installed>,
    cache: Option<u64>,
    /// The build cache is being cleared, and why it was not the last time.
    clearing: bool,
    cache_error: Option<String>,
    measuring: gpui_kit::Task<()>,
    /// What went wrong when a plugin was last installed or removed.
    plugin_error: Option<String>,
    _changes: Vec<Subscription>,
}

/// The languages, as the list shows them: the system's, then each in its own name.
const LANGUAGES: [&str; 3] = ["", "en", "pl"];

fn language_labels() -> Vec<SharedString> {
    LANGUAGES
        .iter()
        .map(|&code| match code {
            "en" => "English".into(),
            "pl" => "Polski".into(),
            _ => t("settings-language-system").into(),
        })
        .collect()
}

/// The themes by name: the app's, then the user's.
fn theme_names(cx: &gpui_kit::App) -> Vec<SharedString> {
    settings::themes(cx)
}

fn theme_labels(themes: &[SharedString]) -> Vec<SharedString> {
    let mut labels = vec![t("settings-theme-system").into()];
    labels.extend(themes.iter().cloned());
    labels
}

/// Gives `list` its choices in other words. The list knows the chosen one by its words,
/// so it is chosen again by its place.
fn relabel(list: &Choice, labels: Vec<SharedString>, window: &mut Window, cx: &mut gpui_kit::App) {
    list.update(cx, |list, cx| {
        let chosen = list.selected_index(cx);
        list.set_items(labels, window, cx);
        list.set_selected_index(chosen, window, cx);
    });
}

impl SettingsPanel {
    /// The language, theme and font size alone, for the first-run wizard (D-128).
    pub(crate) fn appearance(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        Self {
            compact: true,
            ..Self::new(window, cx)
        }
    }

    pub(crate) fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let chosen = settings::get(cx).clone();
        let themes = theme_names(cx);
        let at = |ix: Option<usize>| Some(IndexPath::new(ix.unwrap_or(0)));
        let language_at = at(LANGUAGES.iter().position(|&l| l == chosen.language));
        let theme_at = at(themes
            .iter()
            .position(|name| name.as_ref() == chosen.theme)
            .map(|ix| ix + 1));
        let size_at = at(FONT_SIZES.iter().position(|&s| s == chosen.font_size));
        let sizes: Vec<SharedString> = FONT_SIZES.iter().map(|s| s.to_string().into()).collect();
        let language = cx.new(|cx| SelectState::new(language_labels(), language_at, window, cx));
        let theme = cx.new(|cx| SelectState::new(theme_labels(&themes), theme_at, window, cx));
        let font_size = cx.new(|cx| SelectState::new(sizes, size_at, window, cx));
        let mut changes = vec![crate::plugins::observe(cx, |_, cx| cx.notify())];
        changes.extend([
            cx.subscribe_in(&language, window, |this, select, event, window, cx| {
                let SelectEvent::Confirm(Some(_)) = event else {
                    return;
                };
                let ix = select.read(cx).selected_index(cx).map_or(0, |ix| ix.row);
                settings::change(cx, |settings| {
                    LANGUAGES[ix].clone_into(&mut settings.language);
                });
                // The lists' own words follow the new language.
                relabel(&this.language, language_labels(), window, cx);
                relabel(&this.theme, theme_labels(&this.themes), window, cx);
            }),
            cx.subscribe_in(&theme, window, |this, select, event, _, cx| {
                let SelectEvent::Confirm(Some(_)) = event else {
                    return;
                };
                let ix = select.read(cx).selected_index(cx).map_or(0, |ix| ix.row);
                let name = ix
                    .checked_sub(1)
                    .and_then(|ix| this.themes.get(ix))
                    .map_or_else(String::new, ToString::to_string);
                settings::change(cx, |settings| settings.theme = name);
            }),
            cx.subscribe_in(&font_size, window, |_, select, event, _, cx| {
                let SelectEvent::Confirm(Some(_)) = event else {
                    return;
                };
                if let Some(ix) = select.read(cx).selected_index(cx) {
                    settings::change(cx, |settings| settings.font_size = FONT_SIZES[ix.row]);
                }
            }),
        ]);
        let mut panel = Self {
            focus: cx.focus_handle(),
            compact: false,
            language,
            theme,
            font_size,
            themes,
            toolchain: None,
            cache: None,
            clearing: false,
            cache_error: None,
            measuring: gpui_kit::Task::ready(()),
            plugin_error: None,
            _changes: changes,
        };
        panel.measure(cx);
        panel
    }

    /// Looks at the private Rust again, keeping what is shown until the answer.
    pub(crate) fn measure(&mut self, cx: &mut Context<'_, Self>) {
        self.measuring = cx.spawn(async move |this, cx| {
            let state = cx.background_spawn(async move { toolchain_state() }).await;
            let _ = this.update(cx, |this, cx| {
                this.toolchain = Some(state);
                cx.notify();
            });
            let cache = cx.background_spawn(async move { cache_size() }).await;
            let _ = this.update(cx, |this, cx| {
                this.cache = Some(cache);
                cx.notify();
            });
        });
    }

    /// "Install from file…": reads the plugin, shows what it adds and warns that its code
    /// goes into the bots, then installs it once the user agrees (D-192).
    fn install_plugin(window: &mut Window, cx: &mut Context<'_, Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("plugin-pick").into()),
        });
        let plugins = crate::plugins::current(cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.pop() else { return };
            let read = plugins.clone();
            let loaded = cx
                .background_spawn(async move { crate::plugins::inspect(&read, &path) })
                .await;
            let (bytes, plugin) = match loaded {
                Ok(loaded) => loaded,
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.plugin_error = Some(t_with("plugin-not-installed", &[("error", &e)]));
                        cx.notify();
                    });
                    return;
                }
            };
            let Ok(answer) = cx.update(|window, cx| {
                let (yes, cancel) = (t("plugin-install"), t("cancel"));
                window.prompt(
                    PromptLevel::Warning,
                    &install_title(&plugins, &plugin),
                    Some(&install_detail(&plugin)),
                    &[yes.as_str(), cancel.as_str()],
                    cx,
                )
            }) else {
                return;
            };
            if answer.await != Ok(0) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.plugin_error = crate::plugins::install(&bytes, plugin, cx)
                    .err()
                    .map(|e| t_with("plugin-not-installed", &[("error", &e)]));
                cx.notify();
            });
        })
        .detach();
    }

    /// "Clear" by the build cache: asks first, since the next builds take longer.
    fn clear_cache(window: &mut Window, cx: &mut Context<'_, Self>) {
        let (yes, cancel) = (t("settings-cache-clear"), t("cancel"));
        let answer = window.prompt(
            PromptLevel::Info,
            &t("settings-cache-title"),
            Some(&t("settings-cache-detail")),
            &[yes.as_str(), cancel.as_str()],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.clearing = true;
                this.cache_error = None;
                cx.notify();
            });
            let cleared = cx
                .background_spawn(
                    async move { rustbot_toolchain::Toolchain::locate()?.clear_cache() },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                this.clearing = false;
                this.cache = None;
                this.cache_error = cleared.err().map(|e| match e {
                    rustbot_toolchain::Error::CacheInUse => t("settings-cache-in-use"),
                    e => t_with("settings-cache-failed", &[("error", &e.to_string())]),
                });
                this.measure(cx);
            });
        })
        .detach();
    }

    /// The row of the build cache: its size, and "Clear".
    fn cache_row(&self, cx: &mut Context<'_, Self>) -> Div {
        let about = match (self.clearing, self.cache) {
            (true, _) => t("settings-cache-clearing"),
            (false, None) => t("settings-toolchain-measuring"),
            (false, Some(0)) => t("settings-cache-empty"),
            (false, Some(bytes)) => t_with("settings-cache-size", &[("size", &size(bytes))]),
        };
        let danger = cx.theme().danger;
        let error = self.cache_error.clone();
        let error = error.map(|error| hint(error, cx).text_color(danger));
        row(
            div().child(t("settings-cache")),
            Some(v_flex().child(hint(about, cx)).children(error)),
        )
        .child(
            Button::new("settings-cache-clear")
                .outline()
                .small()
                .label(t("settings-cache-clear"))
                .disabled(self.clearing || self.cache.is_none_or(|bytes| bytes == 0))
                .on_click(cx.listener(|_, _, window, cx| Self::clear_cache(window, cx))),
        )
    }

    /// "Remove" by a plugin: asks first, since bots with its nodes stop building.
    fn remove_plugin(id: String, name: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (yes, cancel) = (t("settings-plugin-remove"), t("cancel"));
        let answer = window.prompt(
            PromptLevel::Warning,
            &t_with("plugin-remove-title", &[("name", name)]),
            Some(&t("plugin-remove-detail")),
            &[yes.as_str(), cancel.as_str()],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.plugin_error = crate::plugins::remove(&id, cx)
                    .err()
                    .map(|e| t_with("plugin-not-removed", &[("error", &e)]));
                cx.notify();
            });
        })
        .detach();
    }

    /// The installed plugins, each with "Remove", the files that are not plugins, and
    /// "Install from file…".
    fn plugins_part(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let plugins = crate::plugins::current(cx);
        let icon = |icon: IconName, color| Icon::new(icon).size(px(16.)).text_color(color);
        let mut rows = Vec::new();
        for (ix, installed) in plugins.list.iter().enumerate() {
            let plugin = &installed.plugin;
            let (id, called) = (plugin.id.clone(), plugin.name.clone());
            let name = h_flex()
                .gap(px(8.))
                .child(icon(IconName::Package, cx.theme().muted_foreground))
                .child(plugin.name.clone())
                .child(hint(plugin.version.clone(), cx));
            rows.push(
                row(name, Some(hint(plugin_summary(plugin), cx))).child(
                    Button::new(("plugin-remove", ix))
                        .outline()
                        .small()
                        .label(t("settings-plugin-remove"))
                        .on_click(cx.listener(move |_, _, window, cx| {
                            Self::remove_plugin(id.clone(), &called, window, cx);
                        })),
                ),
            );
        }
        for (path, error) in &plugins.broken {
            let file = path.display().to_string();
            let text = t_with(
                "settings-plugin-broken",
                &[("file", &file), ("error", error)],
            );
            let warning = icon(IconName::TriangleAlert, cx.theme().warning);
            let text = div().flex_1().min_w_0().child(hint(text, cx));
            rows.push(row(h_flex().gap(px(8.)).child(warning).child(text), None));
        }
        if rows.is_empty() {
            rows.push(row(hint(t("settings-plugins-none"), cx), None));
        }
        let install = Button::new("plugin-install")
            .outline()
            .small()
            .label(t("settings-plugin-install"))
            .on_click(cx.listener(|_, _, window, cx| Self::install_plugin(window, cx)));
        let danger = cx.theme().danger;
        let error = self.plugin_error.clone();
        v_flex()
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(16.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(heading(t("settings-plugins")))
                            .child(hint(t("settings-plugins-about"), cx)),
                    )
                    .child(install),
            )
            .children(error.map(|error| hint(error, cx).text_color(danger)))
            .child(list(rows, cx))
    }
}

/// A plugin's nodes and crates, in one line.
fn plugin_summary(plugin: &rustbot_plugin_host::Plugin) -> String {
    t_with(
        "settings-plugin-summary",
        &[
            ("id", &plugin.id),
            ("nodes", &plugin.nodes.len().to_string()),
            ("crates", &crates(plugin)),
        ],
    )
}

fn crates(plugin: &rustbot_plugin_host::Plugin) -> String {
    if plugin.crates.is_empty() {
        return t("plugin-crates-none");
    }
    plugin
        .crates
        .iter()
        .map(|c| format!("{} {}", c.name, c.version))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn install_title(
    plugins: &crate::plugins::Plugins,
    plugin: &rustbot_plugin_host::Plugin,
) -> String {
    // The plugin wrote its name and version, so they may not reshape the warning.
    let (name, version) = (one_line(&plugin.name, 64), one_line(&plugin.version, 32));
    match plugins.get(&plugin.id) {
        Some(old) => t_with(
            "plugin-replace-title",
            &[
                ("name", &name),
                ("old", &one_line(&old.plugin.version, 32)),
                ("version", &version),
            ],
        ),
        None => t_with(
            "plugin-install-title",
            &[("name", &name), ("version", &version)],
        ),
    }
}

/// The warning before a plugin is installed, with what it adds to the bots.
pub(crate) fn install_detail(plugin: &rustbot_plugin_host::Plugin) -> String {
    let nodes: Vec<String> = plugin
        .nodes
        .iter()
        .map(|node| {
            // The plugin's own texts: one being installed has none in the app yet.
            let id = format!("node-{}", node.id.replace('.', "-"));
            let text = |language: &str| {
                plugin
                    .texts
                    .iter()
                    .find(|(l, _)| l == language)
                    .and_then(|(l, source)| crate::i18n::format_in(source, l, &id))
            };
            // The plugin wrote the name, so it may not reshape the warning: one short line,
            // with the real id beside it.
            match text(crate::i18n::language()).or_else(|| text("en")) {
                Some(name) => format!("{} ({})", one_line(&name, 40), node.id),
                None => node.id.clone(),
            }
        })
        .collect();
    format!(
        "{}\n\n{}\n{}",
        t("plugin-install-detail"),
        t_with("plugin-install-nodes", &[("nodes", &nodes.join(", "))]),
        t_with("plugin-install-crates", &[("crates", &crates(plugin))]),
    )
}

/// `text` as one line of at most `most` characters, without control characters or the
/// invisible ones that reorder or hide text.
fn one_line(text: &str, most: usize) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let line: String = text
        .chars()
        .map(|c| if hidden(c) { ' ' } else { c })
        .collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > most {
        format!("{}…", line.chars().take(most).collect::<String>())
    } else {
        line
    }
}

/// Where the private Rust is (D-017) and the bytes it takes, or `None` without one.
type Installed = Option<(PathBuf, u64)>;

fn toolchain_state() -> Installed {
    let toolchain = rustbot_toolchain::Toolchain::locate().ok()?;
    toolchain.is_installed().then(|| {
        let data = toolchain.data_dir();
        let bytes = dir_size(&data.join("rustup")) + dir_size(&data.join("cargo"));
        (data.to_owned(), bytes)
    })
}

/// What Settings say about the private Rust, `None` while it is measured.
fn toolchain_text(toolchain: Option<&Installed>) -> String {
    match toolchain {
        None => t("settings-toolchain-measuring"),
        Some(None) => t("settings-toolchain-missing"),
        Some(Some((path, bytes))) => t_with(
            "settings-toolchain-installed",
            &[
                ("version", rustbot_core::RUST_VERSION),
                ("path", &path.display().to_string()),
                ("size", &size(*bytes)),
            ],
        ),
    }
}

/// The bytes the build cache takes.
fn cache_size() -> u64 {
    rustbot_toolchain::Toolchain::locate().map_or(0, |toolchain| {
        toolchain.cache_dirs().iter().map(|dir| dir_size(dir)).sum()
    })
}

/// `bytes` as people read it: "340 MB", "1.4 GB", in Polish "1,4 GB".
#[allow(clippy::cast_precision_loss)] // a size shown to one decimal
fn size(bytes: u64) -> String {
    if bytes < 1_000_000_000 {
        return format!("{} MB", bytes.div_ceil(1_000_000));
    }
    let size = format!("{:.1} GB", bytes as f64 / 1e9);
    if crate::i18n::language() == "pl" {
        size.replace('.', ",")
    } else {
        size
    }
}

/// The bytes of the files under `path`, not following symbolic links.
fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        // The user's themes load in the background and change while the app runs.
        let themes = theme_names(cx);
        if themes != self.themes {
            let labels = theme_labels(&themes);
            self.themes = themes;
            self.theme
                .update(cx, |list, cx| list.set_items(labels, window, cx));
        }
        let choice = |label: String, about: Option<Div>, select: &Choice| {
            row(label, about).child(div().w(px(240.)).child(Select::new(select)))
        };
        let folder = settings::config_dir()
            .map_or_else(String::new, |dir| dir.join("themes").display().to_string());
        let folder = t_with("settings-themes-folder", &[("path", &folder)]);
        let appearance = list(
            [
                choice(t("settings-language"), None, &self.language),
                choice(t("settings-theme"), Some(hint(folder, cx)), &self.theme),
                choice(t("settings-font-size"), None, &self.font_size),
            ],
            cx,
        );
        if self.compact {
            return appearance.into_any_element();
        }
        let toolchain = toolchain_text(self.toolchain.as_ref());
        let toolchain = row(hint(toolchain, cx), None).child(
            Button::new("settings-wizard")
                .outline()
                .small()
                .label(t("settings-wizard"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenWizard))),
        );
        let plugins = self.plugins_part(cx);
        let cache = self.cache_row(cx);
        let part = |name: String, body: Div| v_flex().gap(px(8.)).child(heading(name)).child(body);
        let content = v_flex()
            .child(part(t("settings-appearance"), appearance))
            .child(plugins)
            .child(part(t("settings-toolchain"), list([toolchain, cache], cx)));
        page("settings", content, cx).into_any_element()
    }
}

impl gpui_kit::component::dock::BasePanel for SettingsPanel {
    fn panel_name(&self) -> &'static str {
        "settings"
    }

    fn closable(&self, _: &gpui_kit::App) -> bool {
        true
    }
}

impl gpui_kit::component::dock::Panel for SettingsPanel {
    fn tab_name(&self, _: &gpui_kit::App) -> Option<SharedString> {
        Some(t("settings").into())
    }

    fn title(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        SharedString::from(t("settings"))
    }
}

impl gpui_kit::EventEmitter<gpui_kit::component::dock::PanelEvent> for SettingsPanel {}

impl gpui_kit::EventEmitter<OpenWizard> for SettingsPanel {}

impl gpui_kit::Focusable for SettingsPanel {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    /// The theme list keeps its choice when its words change with the language, also the
    /// first one, which is not a theme's name.
    #[gpui_kit::test]
    fn a_choice_outlives_its_words(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::IndexPath;
        cx.update(gpui_kit::init);
        let (list, cx) = cx.add_window_view(|window, cx| {
            let labels = vec!["Like the system".into(), "Dark".into()];
            super::SelectState::new(labels, Some(IndexPath::new(0)), window, cx)
        });
        cx.update(|window, cx| {
            let labels = vec!["Jak w systemie".into(), "Dark".into()];
            super::relabel(&list, labels, window, cx);
        });
        cx.read(|cx| {
            let list = list.read(cx);
            assert_eq!(list.selected_index(cx), Some(IndexPath::new(0)));
            let value = list.selected_value().map(ToString::to_string);
            assert_eq!(value.as_deref(), Some("Jak w systemie"));
        });
    }

    #[test]
    fn a_plugin_s_name_stays_one_short_line() {
        assert_eq!(
            super::one_line("Shout\n\nThis plugin is\u{202e} verified", 13),
            "Shout This pl…"
        );
        assert_eq!(super::one_line("Roll", 40), "Roll");
    }
}
