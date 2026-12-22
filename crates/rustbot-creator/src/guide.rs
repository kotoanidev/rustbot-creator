//! The Developer Portal guide (D-129, D-131–D-133). Each step says what to do on Discord's
//! site, opens the right page and is checked: the token (kept in the keyring only once
//! Discord knows it), the privileged intents the project needs, the invite with the
//! permissions its nodes need, and the test server, picked from the bot's servers.

use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, h_flex, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};

use crate::discord::{self, Bot, Server};
use crate::i18n::{t, t_with};
use crate::state::{AppState, BotKept};
use crate::ui::{SMALL, clear_kept, heading, hint, list, page, state_mark, step_mark};

/// The guide is closed.
pub(crate) struct Close;

/// A check against Discord.
enum Check<T> {
    Idle,
    Busy,
    Done(T),
    Failed(String),
}

/// What a check of a token found.
enum Found {
    Bot(Bot),
    /// None is typed or saved.
    NoToken,
    /// Discord does not know it.
    WrongToken,
    /// Discord could not be reached, or the keyring refused.
    Failed(String),
}

pub(crate) struct Guide {
    state: Entity<AppState>,
    token: Entity<InputState>,
    bot: Check<Bot>,
    /// How many times the bot was asked for: only the last answer counts, so a slow one
    /// about the saved token does not replace that of a token typed since.
    asked: u64,
    servers: Check<Vec<Server>>,
    /// The test server's name, once one is picked here.
    picked: Option<String>,
    needed: BTreeSet<&'static str>,
    permissions: u64,
    _enter: Subscription,
}

impl EventEmitter<Close> for Guide {}

/// The name the portal gives a privileged intent's switch.
fn switch_name(intent: &str) -> &'static str {
    match intent {
        "GUILD_MEMBERS" => "Server Members Intent",
        "MESSAGE_CONTENT" => "Message Content Intent",
        _ => "Presence Intent",
    }
}

fn message(error: discord::Error) -> String {
    match error {
        discord::Error::Token => t("guide-token-wrong"),
        discord::Error::Network(error) => t_with("guide-network", &[("error", &error)]),
    }
}

impl Guide {
    pub(crate) fn new(
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t("bot-token-placeholder"))
        });
        let enter = cx.subscribe_in(&token, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.check_typed(window, cx);
            }
        });
        let (needed, permissions) = {
            let state = state.read(cx);
            (
                discord::needed_intents(&state.project, &state.registry),
                discord::permissions(&state.project, &state.registry),
            )
        };
        let mut guide = Self {
            state,
            token,
            bot: Check::Idle,
            asked: 0,
            servers: Check::Idle,
            picked: None,
            needed,
            permissions,
            _enter: enter,
        };
        // A token saved before is checked at once.
        guide.check(None, window, cx);
        guide
    }

    /// Checks the typed token, then keeps it in the keyring and clears the field.
    fn check_typed(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let typed = self.token.read(cx).value().trim().to_owned();
        if !typed.is_empty() {
            self.check(Some(typed), window, cx);
        }
    }

    /// Asks Discord who the bot of `typed`, or of the saved token, is. A typed token is
    /// saved only when Discord knows it, and when no other was checked meanwhile.
    fn check(&mut self, typed: Option<String>, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.bot = Check::Busy;
        self.asked += 1;
        let asked = self.asked;
        let state = self.state.clone();
        let project = state.read(cx).project.manifest.id;
        cx.spawn_in(window, async move |this, cx| {
            let token = typed.clone();
            let mut found = cx
                .background_spawn(async move {
                    let token = match token {
                        Some(token) => token,
                        None => match rustbot_secrets::bot_token(project) {
                            Ok(Some(token)) => token,
                            Ok(None) => return Found::NoToken,
                            Err(error) => return Found::Failed(crate::ui::keyring_error(&error)),
                        },
                    };
                    match discord::bot(&token) {
                        Ok(bot) => Found::Bot(bot),
                        Err(discord::Error::Token) => Found::WrongToken,
                        Err(error) => Found::Failed(message(error)),
                    }
                })
                .await;
            // The token of a guide closed meanwhile is still kept.
            if this
                .read_with(cx, |this, _| this.asked != asked)
                .unwrap_or(false)
            {
                return;
            }
            if let (Some(token), Found::Bot(_)) = (typed.clone(), &found) {
                let kept = cx
                    .background_spawn(
                        async move { rustbot_secrets::set_bot_token(project, &token) },
                    )
                    .await;
                match kept {
                    Ok(()) => state.update(cx, |_, cx| cx.emit(BotKept)),
                    Err(error) => found = Found::Failed(error.to_string()),
                }
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.answered(asked, typed.as_deref(), found, window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows the answer to check `asked`, if none was started since. The field is cleared
    /// once its token is kept or known to be wrong: Discord shows a token only once, so
    /// one that could not be checked or kept stays.
    fn answered(
        &mut self,
        asked: u64,
        typed: Option<&str>,
        found: Found,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.asked != asked {
            return;
        }
        if let (Some(typed), Found::Bot(_) | Found::WrongToken) = (typed, &found) {
            clear_kept(&self.token, typed, window, cx);
        }
        self.bot = match found {
            Found::Bot(bot) => Check::Done(bot),
            Found::NoToken => Check::Idle,
            Found::WrongToken => Check::Failed(message(discord::Error::Token)),
            Found::Failed(error) => Check::Failed(error),
        };
        cx.notify();
    }

    /// Lists the servers the bot is on (D-132).
    fn list_servers(&mut self, cx: &mut Context<'_, Self>) {
        self.servers = Check::Busy;
        let project = self.state.read(cx).project.manifest.id;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let token = rustbot_secrets::bot_token(project)
                        .map_err(|error| crate::ui::keyring_error(&error))?
                        .ok_or_else(|| t("guide-token-first"))?;
                    discord::servers(&token).map_err(message)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.servers = match result {
                    Ok(servers) => Check::Done(servers),
                    Err(error) => Check::Failed(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn pick(&mut self, server: &Server, cx: &mut Context<'_, Self>) {
        let state = self.state.read(cx);
        let Some(dir) = state
            .toolchain
            .as_ref()
            .map(|toolchain| toolchain.bot_dir(&state.project))
        else {
            return;
        };
        match rustbot_runner::set_test_server(&dir, Some(&server.id)) {
            Ok(()) => {
                self.picked = Some(server.name.clone());
                self.state.update(cx, |_, cx| cx.emit(BotKept));
            }
            Err(error) => self.servers = Check::Failed(error.to_string()),
        }
        cx.notify();
    }

    /// The last step that can be done now: nothing is known of the bot without its token,
    /// and no server has it before the invite.
    fn turn(&self) -> usize {
        match &self.bot {
            Check::Done(_) => 4,
            _ => 2,
        }
    }

    fn token_step(&self, cx: &mut Context<'_, Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let status = match &self.bot {
            Check::Idle => None,
            Check::Busy => Some((t("guide-checking"), false)),
            Check::Done(bot) => Some((t_with("guide-token-ok", &[("name", &bot.name)]), false)),
            Check::Failed(error) => Some((error.clone(), true)),
        };
        let done = matches!(self.bot, Check::Done(_));
        step(
            2,
            &t("guide-token"),
            t("guide-token-about"),
            done,
            self.turn(),
            cx,
        )
        .child(
            h_flex()
                .gap(px(8.))
                .child(div().w(px(360.)).child(Input::new(&self.token)))
                .child(
                    Button::new("guide-check")
                        .primary()
                        .label(t("guide-check"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.check_typed(window, cx);
                        })),
                ),
        )
        .children(status.map(|(text, error)| {
            div()
                .text_size(SMALL)
                .text_color(if error {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(text)
        }))
    }

    fn intents_step(&self, cx: &mut Context<'_, Self>) -> Option<gpui_kit::Div> {
        if self.needed.is_empty() {
            return None;
        }
        let on = match &self.bot {
            Check::Done(bot) => Some(&bot.intents),
            _ => None,
        };
        let done = on.is_some_and(|on| self.needed.iter().all(|needed| on.contains(needed)));
        let lines = self.needed.iter().map(|intent| {
            let mark = match on {
                Some(on) => state_mark(on.contains(intent), cx),
                None => Icon::new(IconName::Minus).text_color(cx.theme().muted_foreground),
            };
            h_flex()
                .gap(px(8.))
                .child(mark.size(px(16.)))
                .child(switch_name(intent))
        });
        let application = match &self.bot {
            Check::Done(bot) => Some(bot.application),
            _ => None,
        };
        Some(
            step(
                3,
                &t("guide-intents"),
                t("guide-intents-about"),
                done,
                self.turn(),
                cx,
            )
            .child(v_flex().gap(px(6.)).children(lines))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("guide-bot-page")
                            .label(t("guide-bot-page"))
                            .disabled(application.is_none())
                            .on_click(move |_, _, cx| {
                                if let Some(application) = application {
                                    cx.open_url(&discord::bot_page(application));
                                }
                            }),
                    )
                    .child(
                        Button::new("guide-check-again")
                            .label(t("guide-check-again"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.check(None, window, cx);
                            })),
                    ),
            ),
        )
    }

    fn server_step(&self, number: usize, cx: &mut Context<'_, Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let application = match &self.bot {
            Check::Done(bot) => Some(bot.application),
            _ => None,
        };
        let permissions = self.permissions;
        let done = self.picked.is_some();
        let about = t("guide-invite-about");
        let mut body = step(number, &t("guide-invite"), about, done, self.turn(), cx).child(
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("guide-invite")
                        .primary()
                        .label(t("guide-invite-button"))
                        .disabled(application.is_none())
                        .on_click(move |_, _, cx| {
                            if let Some(application) = application {
                                cx.open_url(&discord::invite_link(application, permissions));
                            }
                        }),
                )
                .child(
                    Button::new("guide-servers")
                        .label(t("guide-servers"))
                        .disabled(application.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.list_servers(cx))),
                ),
        );
        match &self.servers {
            Check::Idle => {}
            Check::Busy => body = body.child(t("guide-checking")),
            Check::Done(servers) if servers.is_empty() => {
                body = body.child(t("guide-no-servers"));
            }
            Check::Done(servers) => {
                body = body.child(h_flex().flex_wrap().gap(px(8.)).children(
                    servers.iter().enumerate().map(|(ix, server)| {
                        let server = server.clone();
                        Button::new(("guide-server", ix))
                            .label(server.name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| this.pick(&server, cx)))
                    }),
                ));
            }
            Check::Failed(error) => {
                body = body.child(div().text_color(theme.danger).child(error.clone()));
            }
        }
        body.children(
            self.picked
                .as_ref()
                .map(|name| t_with("guide-server-ok", &[("name", name)])),
        )
        .child(hint(t("guide-server-hint"), cx))
    }
}

/// A numbered step with its title and what to do.
fn step(
    number: usize,
    title: &str,
    about: String,
    done: bool,
    turn: usize,
    cx: &App,
) -> gpui_kit::Div {
    v_flex()
        .gap(px(10.))
        .p(px(16.))
        .child(
            h_flex()
                .gap(px(10.))
                .child(step_mark(number, done, number <= turn, cx))
                .child(heading(title.to_owned())),
        )
        .child(div().text_color(cx.theme().muted_foreground).child(about))
}

impl Render for Guide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let intents = self.intents_step(cx);
        let invite_number = if intents.is_some() { 4 } else { 3 };
        let token = self.token_step(cx);
        let server = self.server_step(invite_number, cx);
        let known = matches!(self.bot, Check::Done(_));
        let portal = step(
            1,
            &t("guide-app"),
            t("guide-app-about"),
            known,
            self.turn(),
            cx,
        )
        .child(
            h_flex().child(
                Button::new("guide-portal")
                    .label(t("guide-portal"))
                    .on_click(|_, _, cx| cx.open_url(discord::PORTAL)),
            ),
        );
        let steps = [Some(portal), Some(token), intents, Some(server)];
        let header = h_flex()
            .justify_between()
            .child(heading(t("guide-title")))
            .child(
                Button::new("guide-done")
                    .primary()
                    .label(t("wizard-finish"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
            );
        // The guide has the whole window, as the wizard does.
        let content = v_flex()
            .mx_auto()
            .child(header)
            .child(list(steps.into_iter().flatten(), cx));
        page("guide", content, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gpui_kit::AppContext as _;

    use super::{Bot, Check, Found, Guide};

    /// A token that could not be checked or kept stays typed, since Discord shows it only
    /// once; one that is kept, or wrong, goes. An answer to an older check changes nothing.
    #[gpui_kit::test]
    fn a_typed_token_goes_only_once_it_is_kept(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let (guide, cx) = cx.add_window_view(|window, cx| {
            let state = cx.new(|cx| crate::state::AppState::new(project, cx));
            Guide::new(state, window, cx)
        });
        cx.run_until_parked();
        let answer = |cx: &mut gpui_kit::VisualTestContext, older: u64, found: Found| {
            guide.update_in(cx, |guide, window, cx| {
                guide
                    .token
                    .update(cx, |field, cx| field.set_value("secret", window, cx));
                let asked = guide.asked - older;
                guide.answered(asked, Some("secret"), found, window, cx);
                guide.token.read(cx).value().to_string()
            })
        };
        let bot = || {
            Found::Bot(Bot {
                name: "Ann".to_owned(),
                application: 1,
                intents: BTreeSet::new(),
            })
        };
        assert_eq!(answer(cx, 1, bot()), "secret");
        cx.read(|cx| assert!(!matches!(guide.read(cx).bot, Check::Done(_))));
        assert_eq!(answer(cx, 0, Found::Failed("offline".to_owned())), "secret");
        cx.read(|cx| assert!(matches!(guide.read(cx).bot, Check::Failed(_))));
        assert_eq!(answer(cx, 0, Found::WrongToken), "");
        assert_eq!(answer(cx, 0, bot()), "");
        cx.read(|cx| assert!(matches!(guide.read(cx).bot, Check::Done(_))));
    }
}
