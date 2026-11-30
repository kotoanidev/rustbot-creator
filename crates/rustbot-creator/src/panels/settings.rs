//! Settings (D-130): an editor tab with the language, the theme (D-127), the font size and
//! the private toolchain's state.

use std::path::Path;

use gpui_kit::component::button::Button;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath, ThemeRegistry};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, FontWeight, IntoElement, ParentElement as _,
    PathPromptOptions, PromptLevel, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};

use crate::i18n::{t, t_with};
use crate::settings::{self, FONT_SIZES};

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
    /// The toolchain's state, once it is measured.
    toolchain: Option<String>,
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

/// The themes the registry knows, by name, built-in and the user's.
fn theme_names(cx: &gpui_kit::App) -> Vec<SharedString> {
    ThemeRegistry::global(cx)
        .sorted_themes()
        .iter()
        .map(|theme| theme.name.clone())
        .collect()
}

fn theme_labels(themes: &[SharedString]) -> Vec<SharedString> {
    let mut labels = vec![t("settings-theme-system").into()];
    labels.extend(themes.iter().cloned());
    labels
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
                let themes = this.themes.clone();
                this.language
                    .update(cx, |list, cx| list.set_items(language_labels(), window, cx));
                this.theme.update(cx, |list, cx| {
                    list.set_items(theme_labels(&themes), window, cx);
                });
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
        cx.spawn(async move |this, cx| {
            let state = cx.background_spawn(async move { toolchain_state() }).await;
            let _ = this.update(cx, |this, cx| {
                this.toolchain = Some(state);
                cx.notify();
            });
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            compact: false,
            language,
            theme,
            font_size,
            themes,
            toolchain: None,
            plugin_error: None,
            _changes: changes,
        }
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

    /// The installed plugins, each with "Remove", the files that are not plugins, and
    /// "Install from file…".
    fn plugins_part(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let hint = |text: String| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let plugins = crate::plugins::current(cx);
        let mut part = v_flex()
            .gap(px(8.))
            .child(hint(t("settings-plugins-about")));
        if plugins.list.is_empty() {
            part = part.child(hint(t("settings-plugins-none")));
        }
        for (ix, installed) in plugins.list.iter().enumerate() {
            let plugin = &installed.plugin;
            let id = plugin.id.clone();
            part = part.child(
                h_flex()
                    .gap(px(12.))
                    .child(
                        v_flex()
                            .child(format!("{} {}", plugin.name, plugin.version))
                            .child(hint(plugin_summary(plugin))),
                    )
                    .child(
                        Button::new(("plugin-remove", ix))
                            .label(t("settings-plugin-remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.plugin_error = crate::plugins::remove(&id, cx)
                                    .err()
                                    .map(|e| t_with("plugin-not-removed", &[("error", &e)]));
                                cx.notify();
                            })),
                    ),
            );
        }
        for (path, error) in &plugins.broken {
            let file = path.display().to_string();
            part = part.child(hint(t_with(
                "settings-plugin-broken",
                &[("file", &file), ("error", error)],
            )));
        }
        if let Some(error) = &self.plugin_error {
            part = part.child(hint(error.clone()));
        }
        part.child(
            h_flex().child(
                Button::new("plugin-install")
                    .label(t("settings-plugin-install"))
                    .on_click(cx.listener(|_, _, window, cx| Self::install_plugin(window, cx))),
            ),
        )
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

/// Whether the private Rust is installed (D-017), where, and the room it takes.
fn toolchain_state() -> String {
    let Ok(toolchain) = rustbot_toolchain::Toolchain::locate() else {
        return t("settings-toolchain-missing");
    };
    if !toolchain.is_installed() {
        return t("settings-toolchain-missing");
    }
    let data = toolchain.data_dir();
    let bytes = dir_size(&data.join("rustup")) + dir_size(&data.join("cargo"));
    #[allow(clippy::cast_precision_loss)] // a size shown to one decimal
    let size = format!("{:.1} GB", bytes as f64 / 1e9);
    t_with(
        "settings-toolchain-installed",
        &[
            ("version", rustbot_core::RUST_VERSION),
            ("path", &data.display().to_string()),
            ("size", &size),
        ],
    )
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
        let plugins = self.plugins_part(cx);
        let theme = cx.theme();
        let row = |label: String, select: &Choice| {
            h_flex()
                .gap(px(12.))
                .child(div().w(px(160.)).child(label))
                .child(div().w(px(260.)).child(Select::new(select)))
        };
        let hint = |text: String| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let heading = |text: String| div().font_weight(FontWeight::SEMIBOLD).child(text);
        let folder = settings::config_dir()
            .map_or_else(String::new, |dir| dir.join("themes").display().to_string());
        let appearance = v_flex()
            .gap(px(12.))
            .child(row(t("settings-language"), &self.language))
            .child(row(t("settings-theme"), &self.theme))
            .child(hint(t_with("settings-themes-folder", &[("path", &folder)])))
            .child(row(t("settings-font-size"), &self.font_size));
        if self.compact {
            return appearance;
        }
        v_flex()
            .size_full()
            .p(px(16.))
            .gap(px(12.))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(heading(t("settings-appearance")))
            .child(appearance)
            .child(heading(t("settings-plugins")))
            .child(plugins)
            .child(heading(t("settings-toolchain")))
            .child(hint(
                self.toolchain
                    .clone()
                    .unwrap_or_else(|| t("settings-toolchain-measuring")),
            ))
            .child(
                h_flex().child(
                    Button::new("settings-wizard")
                        .label(t("settings-wizard"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenWizard))),
                ),
            )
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
    #[test]
    fn a_plugin_s_name_stays_one_short_line() {
        assert_eq!(
            super::one_line("Shout\n\nThis plugin is\u{202e} verified", 13),
            "Shout This pl…"
        );
        assert_eq!(super::one_line("Roll", 40), "Roll");
    }
}
