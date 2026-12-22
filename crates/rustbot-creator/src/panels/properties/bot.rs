//! The bot's settings: its token, test server and license, hosting, the Cloud and GitHub.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div, px,
};

use crate::i18n::{t, t_with};
use crate::ui::SMALL;

use super::Properties;
use super::look::label;

pub(super) struct BotForm {
    token: Entity<InputState>,
    pub(super) server: Entity<InputState>,
    /// The test server's ID as it is kept, so that only a change is saved.
    server_kept: String,
    /// What the form last found or did, e.g. "a token is saved"; `true` for an error.
    token_status: (String, bool),
    server_status: Option<(String, bool)>,
    license: Entity<SelectState<Vec<SharedString>>>,
    /// "GitHub" (D-179–D-182).
    github: Entity<crate::panels::GitHubSection>,
    _changes: [Subscription; 3],
}

impl Properties {
    pub(super) fn build_bot_form(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> BotForm {
        let token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t("bot-token-placeholder"))
        });
        let state = self.state.read(cx);
        let server_kept = self.server_kept(cx);
        // A license typed into project.toml by hand stays on offer (D-136).
        let current = state.project.manifest.bot.license.clone();
        let mut licenses: Vec<&str> = crate::export::LICENSES.to_vec();
        if !licenses.contains(&current.as_str()) {
            licenses.push(&current);
        }
        let license_at = licenses
            .iter()
            .position(|l| *l == current)
            .map(IndexPath::new);
        // Each label with its value: "None" is translated in the language of the moment,
        // which may change before one is picked.
        let choices: Vec<(SharedString, String)> = licenses
            .into_iter()
            .map(|license| (license_name(license), license.to_owned()))
            .collect();
        let labels: Vec<SharedString> = choices.iter().map(|(label, _)| label.clone()).collect();
        let license = cx.new(|cx| SelectState::new(labels, license_at, window, cx));
        let license_changes = cx.subscribe(&license, move |this, _, event, cx| {
            let SelectEvent::Confirm(Some(label)) = event else {
                return;
            };
            let Some((_, license)) = choices.iter().find(|(shown, _)| shown == label) else {
                return;
            };
            this.state
                .update(cx, |state, cx| state.set_license(license, cx));
        });
        let server = cx.new(|cx| InputState::new(window, cx).default_value(server_kept.clone()));
        let token_changes = cx.subscribe_in(&token, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.save_token(window, cx);
            }
        });
        let server_changes = cx.subscribe_in(&server, window, |this, _, event, _, cx| {
            if let InputEvent::PressEnter { .. } | InputEvent::Blur = event {
                this.save_server(cx);
            }
        });
        self.look_for_token(cx);
        BotForm {
            token,
            server,
            server_kept,
            token_status: (t("bot-token-checking"), false),
            server_status: None,
            license,
            github: cx.new(|cx| crate::panels::GitHubSection::new(self.state.clone(), window, cx)),
            _changes: [token_changes, server_changes, license_changes],
        }
    }

    /// Whether a token is stored; the keyring may be slow or ask to be unlocked.
    fn look_for_token(&self, cx: &mut Context<'_, Self>) {
        let project = self.state.read(cx).project.manifest.id;
        let check = cx.background_spawn(async move { rustbot_secrets::bot_token(project) });
        cx.spawn(async move |this, cx| {
            let found = check.await.map(|token| token.is_some());
            let _ = this.update(cx, |this, cx| {
                this.token_found(found, cx);
            });
        })
        .detach();
    }

    /// The guide kept a token or a test server: shows what is kept now.
    pub(super) fn refresh_bot(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let server_kept = self.server_kept(cx);
        let Some(bot) = &mut self.bot else { return };
        bot.server.update(cx, |input, cx| {
            input.set_value(server_kept.clone(), window, cx);
        });
        bot.server_kept = server_kept;
        bot.server_status = None;
        self.look_for_token(cx);
        cx.notify();
    }

    /// The test server's ID, or nothing.
    fn server_kept(&self, cx: &gpui_kit::App) -> String {
        self.bot_dir(cx)
            .and_then(|dir| rustbot_runner::test_server(&dir).ok().flatten())
            .unwrap_or_default()
    }

    fn bot_dir(&self, cx: &gpui_kit::App) -> Option<std::path::PathBuf> {
        let state = self.state.read(cx);
        Some(state.toolchain.as_ref()?.bot_dir(&state.project))
    }

    /// Stores the typed token in the keyring, then clears the field, so it is not kept in
    /// the window. Discord shows a token only once, so one the keyring refused stays.
    fn save_token(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(bot) = &self.bot else { return };
        let token = bot.token.read(cx).value().trim().to_owned();
        if token.is_empty() {
            return;
        }
        let project = self.state.read(cx).project.manifest.id;
        let typed = token.clone();
        let save =
            cx.background_spawn(async move { rustbot_secrets::set_bot_token(project, &token) });
        cx.spawn_in(window, async move |this, cx| {
            let saved = save.await.map(|()| true);
            let _ = this.update_in(cx, |this, window, cx| {
                if saved.is_ok()
                    && let Some(bot) = &this.bot
                {
                    crate::ui::clear_kept(&bot.token, &typed, window, cx);
                }
                this.token_found(saved, cx);
            });
        })
        .detach();
    }

    /// Shows whether a token is stored, and tells the project tree (D-222).
    fn token_found(
        &mut self,
        found: Result<bool, rustbot_secrets::Error>,
        cx: &mut Context<'_, Self>,
    ) {
        let saved = found.as_ref().ok().copied();
        self.state.update(cx, |state, cx| {
            state.token_saved = saved;
            cx.notify();
        });
        if let Some(bot) = &mut self.bot {
            bot.token_status = token_status(found);
            cx.notify();
        }
    }

    fn save_server(&mut self, cx: &mut Context<'_, Self>) {
        let Some(dir) = self.bot_dir(cx) else { return };
        let Some(bot) = &mut self.bot else { return };
        let id = bot.server.read(cx).value().trim().to_owned();
        // Leaving the field, or Enter, without a change writes nothing.
        if id == bot.server_kept {
            if bot.server_status.as_ref().is_some_and(|(_, error)| *error) {
                bot.server_status = None;
                cx.notify();
            }
            return;
        }
        let result =
            rustbot_runner::set_test_server(&dir, Some(id.as_str()).filter(|id| !id.is_empty()));
        bot.server_status = Some(match result {
            Ok(()) => {
                bot.server_kept = id;
                (t("bot-test-server-saved"), false)
            }
            Err(rustbot_runner::Error::InvalidServerId(id)) => {
                (t_with("error-server-id", &[("id", &id)]), true)
            }
            Err(e) => (e.to_string(), true),
        });
        cx.notify();
    }

    pub(super) fn render_bot_form(
        bot: &BotForm,
        hosted: &crate::host::Hosted,
        published: &crate::publish::Published,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let status = |(text, error): (String, bool)| {
            div()
                .text_size(SMALL)
                .text_color(if error {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(text)
        };
        v_flex()
            .gap(px(6.))
            .child(
                h_flex().child(
                    Button::new("connect-discord")
                        .outline()
                        .label(t("guide-open"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state
                                .update(cx, |_, cx| cx.emit(crate::state::OpenGuide));
                        })),
                ),
            )
            .child(label(t("bot-token"), cx))
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(div().flex_1().child(Input::new(&bot.token)))
                    .child(
                        Button::new("save-token")
                            .primary()
                            .label(t("save"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_token(window, cx)),
                            ),
                    ),
            )
            .child(status(bot.token_status.clone()))
            .child(label(t("bot-test-server"), cx))
            .child(Input::new(&bot.server))
            .child(status((t("bot-test-server-hint"), false)))
            .children(bot.server_status.clone().map(status))
            .child(label(t("bot-license"), cx))
            .child(
                Select::new(&bot.license)
                    .small()
                    .placeholder(t("select-placeholder")),
            )
            .children(crate::host::AVAILABLE.then(|| hosting_section(hosted, cx)))
            .children(
                published
                    .address
                    .is_some()
                    .then(|| cloud_section(published, cx)),
            )
            .child(bot.github.clone())
    }
}

/// "Hosting on this PC" in the bot settings (D-142).
fn hosting_section(hosted: &crate::host::Hosted, cx: &Context<'_, Properties>) -> gpui_kit::Div {
    use rustbot_runner::service::State;
    let theme = cx.theme();
    let section = crate::ui::group(t("host-section"), cx);
    let Some(text) = hosted.label() else {
        return section
            .child(
                div()
                    .text_size(SMALL)
                    .text_color(theme.muted_foreground)
                    .child(t("host-none")),
            )
            .child(
                h_flex().child(
                    Button::new("host-here")
                        .label(t("host"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::host::host(this.state.clone(), window, cx);
                        })),
                ),
            );
    };
    // While Run tests the bot, its hosted copy must stay stopped (D-141).
    let switch = match hosted.state {
        _ if hosted.paused => None,
        Some(State::Running | State::Starting) => Some((t("stop"), false)),
        _ => Some((t("host-start"), true)),
    };
    section.child(text).child(
        h_flex()
            .gap(px(8.))
            .child(
                Button::new("host-update")
                    .primary()
                    .label(t("host-update"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        crate::host::host(this.state.clone(), window, cx);
                    })),
            )
            .children(switch.map(|(label, on)| {
                Button::new("host-switch")
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::host::switch(&this.state, on, cx);
                    }))
            }))
            .child(
                Button::new("host-remove")
                    .label(t("host-remove-button"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        crate::host::remove(this.state.clone(), window, cx);
                    })),
            ),
    )
}

/// "RustBot Cloud" in the bot settings (D-171, D-174): signing in, publishing, the
/// published bot's state and its memory backups.
fn cloud_section(
    published: &crate::publish::Published,
    cx: &Context<'_, Properties>,
) -> gpui_kit::Div {
    let theme = cx.theme();
    let hint = |text: String| {
        div()
            .text_size(SMALL)
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let section = crate::ui::group(t("cloud-section"), cx);
    if !published.signed_in() {
        return cloud_sign_in(section, published, cx);
    }
    let who = published.user.as_ref().map_or_else(
        || t("cloud-signed-in-unknown"),
        |name| t_with("cloud-signed-in-as", &[("name", name)]),
    );
    let section = section.child(
        h_flex().gap(px(8.)).child(hint(who)).child(
            Button::new("cloud-sign-out")
                .ghost()
                .xsmall()
                .label(t("cloud-sign-out"))
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::publish::sign_out(&this.state, cx);
                })),
        ),
    );
    let Some(label) = published.label() else {
        return section.child(hint(t("cloud-none"))).child(
            Button::new("cloud-publish")
                .primary()
                .label(t("cloud-publish"))
                .on_click(cx.listener(|this, _, window, cx| {
                    crate::publish::publish(this.state.clone(), window, cx);
                })),
        );
    };
    let memory = published
        .bot
        .as_ref()
        .and_then(|bot| bot.memory_kb)
        .map(|kb| {
            t_with(
                "cloud-memory",
                &[("mb", &format!("{}.{}", kb / 1024, kb % 1024 * 10 / 1024))],
            )
        });
    // While Run tests the bot, its Cloud copy must stay stopped (D-173).
    let switch = if published.paused {
        None
    } else if published.running() {
        Some((t("stop"), false))
    } else {
        Some((t("host-start"), true))
    };
    let backups = cloud_backups(published, cx);
    let no_backups = backups.is_empty().then(|| hint(t("cloud-no-backups")));
    section
        .child(label)
        .children(memory.map(hint))
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("cloud-update")
                        .primary()
                        .label(t("host-update"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::publish::publish(this.state.clone(), window, cx);
                        })),
                )
                .children(switch.map(|(label, on)| {
                    Button::new("cloud-switch")
                        .label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::publish::switch(this.state.clone(), on, window, cx);
                        }))
                }))
                .child(
                    Button::new("cloud-delete")
                        .label(t("cloud-delete-button"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            crate::publish::delete(this.state.clone(), window, cx);
                        })),
                ),
        )
        .child(div().text_size(SMALL).pt(px(4.)).child(t("cloud-backups")))
        .children(no_backups)
        .children(backups)
}

/// Signed out: what Cloud is, and "Sign in with Discord" (D-160).
fn cloud_sign_in(
    section: gpui_kit::Div,
    published: &crate::publish::Published,
    cx: &Context<'_, Properties>,
) -> gpui_kit::Div {
    let label = if published.signing_in {
        t("cloud-signing-in")
    } else {
        t("cloud-sign-in")
    };
    section
        .child(
            div()
                .text_size(SMALL)
                .text_color(cx.theme().muted_foreground)
                .child(t("cloud-about")),
        )
        .child(
            Button::new("cloud-sign-in")
                .label(label)
                .disabled(published.signing_in)
                .on_click(cx.listener(|this, _, window, cx| {
                    crate::publish::sign_in(this.state.clone(), window, cx);
                })),
        )
}

/// The Cloud bot's memory backups, each with Restore and Download (D-174).
fn cloud_backups(
    published: &crate::publish::Published,
    cx: &Context<'_, Properties>,
) -> Vec<gpui_kit::Div> {
    published
        .backups
        .iter()
        .enumerate()
        .map(|(ix, backup)| {
            let (restore, download) = (backup.id.clone(), backup.id.clone());
            h_flex()
                .gap(px(8.))
                .child(div().text_size(SMALL).flex_1().child(format!(
                    "{} · {} KB",
                    backup_time(&backup.time),
                    backup.size.div_ceil(1024)
                )))
                .child(
                    Button::new(("cloud-restore", ix))
                        .ghost()
                        .xsmall()
                        .label(t("cloud-restore-button"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::publish::restore(
                                this.state.clone(),
                                restore.clone(),
                                window,
                                cx,
                            );
                        })),
                )
                .child(
                    Button::new(("cloud-download", ix))
                        .ghost()
                        .xsmall()
                        .label(t("cloud-download"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::publish::download(
                                this.state.clone(),
                                download.clone(),
                                window,
                                cx,
                            );
                        })),
                )
        })
        .collect()
}

/// `2026-11-24T15:19:49Z` as `2026-11-24 15:19 UTC`.
fn backup_time(time: &str) -> String {
    match (time.get(..10), time.get(11..16)) {
        (Some(day), Some(clock)) => format!("{day} {clock} UTC"),
        _ => time.to_owned(),
    }
}

/// A license as the bot settings show it: its SPDX expression, or "None".
fn license_name(license: &str) -> SharedString {
    if license.is_empty() {
        t("license-none").into()
    } else {
        SharedString::from(license.to_owned())
    }
}

fn token_status(found: Result<bool, rustbot_secrets::Error>) -> (String, bool) {
    match found {
        Ok(true) => (t("bot-token-saved"), false),
        Ok(false) => (t("bot-token-missing"), false),
        Err(e) => (t_with("error-keyring", &[("error", &e.to_string())]), true),
    }
}
