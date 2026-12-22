//! "GitHub" in the bot settings (D-179–D-182): connecting, linking the project to a new or
//! picked repository, and "Send".

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div, px,
};

use crate::i18n::{t, t_with};
use crate::state::AppState;
use crate::ui::SMALL;

pub(crate) struct GitHubSection {
    state: Entity<AppState>,
    /// The name of a new repository.
    name: Entity<InputState>,
    /// The message of the next commit.
    message: Entity<InputState>,
    /// A Cloudflare API token, for setting up deploys (D-183).
    cloudflare: Entity<InputState>,
    private: bool,
}

impl GitHubSection {
    pub(crate) fn new(
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        crate::github::load(&state, cx);
        cx.observe_in(&state, window, |this, state, window, cx| {
            // The Cloudflare token stays typed until GitHub has it.
            let set_up = |link: &crate::github::Link| link.cloudflare;
            if state.read(cx).github.link.as_ref().is_some_and(set_up)
                && !this.cloudflare.read(cx).value().is_empty()
            {
                this.cloudflare
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            cx.notify();
        })
        .detach();
        let package = state.read(cx).project.manifest.bot.package.clone();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(package));
        let message =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("github-message-default")));
        let cloudflare = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t("cloudflare-token-placeholder"))
        });
        Self {
            state,
            name,
            message,
            cloudflare,
            private: true,
        }
    }
}

/// A muted line of text.
fn hint(text: String, cx: &Context<'_, GitHubSection>) -> gpui_kit::Div {
    div()
        .text_size(SMALL)
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl GitHubSection {
    /// Not connected: what it is, "Connect GitHub", and the code to type while waiting.
    fn connecting(&self, section: gpui_kit::Div, cx: &Context<'_, Self>) -> gpui_kit::Div {
        let github = &self.state.read(cx).github;
        let code = github.code.as_ref().map(|code| {
            v_flex()
                .gap(px(2.))
                .child(hint(
                    t_with("github-type-code", &[("uri", &code.verification_uri)]),
                    cx,
                ))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .child(code.user_code.clone()),
                )
        });
        let label = if github.busy {
            t("github-connecting")
        } else {
            t("github-connect")
        };
        section
            .child(hint(t("github-about"), cx))
            .children(code)
            .child(
                h_flex().child(
                    Button::new("github-connect")
                        .label(label)
                        .disabled(github.busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            crate::github::connect(&this.state, cx);
                        })),
                ),
            )
    }

    /// Who is connected, with "Disconnect".
    fn account(&self, section: gpui_kit::Div, cx: &Context<'_, Self>) -> gpui_kit::Div {
        let who = self.state.read(cx).github.login.as_ref().map_or_else(
            || t("github-connected-unknown"),
            |name| t_with("github-connected-as", &[("name", name)]),
        );
        section.child(
            h_flex().gap(px(8.)).child(hint(who, cx)).child(
                Button::new("github-disconnect")
                    .ghost()
                    .xsmall()
                    .label(t("github-disconnect"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        crate::github::disconnect(&this.state, cx);
                    })),
            ),
        )
    }

    /// Linked: the repository, the commit message, "Send" and "Unlink".
    fn linked(
        &self,
        section: gpui_kit::Div,
        link: &crate::github::Link,
        cx: &Context<'_, Self>,
    ) -> gpui_kit::Div {
        let busy = self.state.read(cx).github.busy;
        let url = link.repository.html_url.clone();
        section
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(SMALL)
                            .child(link.repository.full_name.clone()),
                    )
                    .child(
                        Button::new("github-open")
                            .ghost()
                            .xsmall()
                            .label(t("github-open"))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    ),
            )
            .child(Input::new(&self.message).small())
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("github-send")
                            .primary()
                            .label(t("github-send"))
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let message = this.message.read(cx).value().to_string();
                                crate::github::send(&this.state, message, cx);
                                this.message
                                    .update(cx, |input, cx| input.set_value("", window, cx));
                            })),
                    )
                    .child(
                        Button::new("github-unlink")
                            .ghost()
                            .label(t("github-unlink"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                crate::github::unlink(&this.state, cx);
                            })),
                    ),
            )
            .child(self.cloudflare_part(link, busy, cx))
    }

    /// "Cloudflare": deploys from GitHub Actions to the user's own account (D-183).
    fn cloudflare_part(
        &self,
        link: &crate::github::Link,
        busy: bool,
        cx: &Context<'_, Self>,
    ) -> gpui_kit::Div {
        let part = v_flex()
            .gap(px(6.))
            .pt(px(4.))
            .child(div().text_size(SMALL).child(t("cloudflare-section")));
        if !link.cloudflare {
            return part
                .child(hint(t("cloudflare-about"), cx))
                .child(Input::new(&self.cloudflare).small())
                .child(
                    Button::new("cloudflare-set-up")
                        .label(t("cloudflare-set-up"))
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let token = this.cloudflare.read(cx).value().to_string();
                            crate::github::set_up_cloudflare(&this.state, token, window, cx);
                        })),
                );
        }
        let runs = format!("{}/actions", link.repository.html_url);
        part.child(hint(t("cloudflare-on"), cx)).child(
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("cloudflare-runs")
                        .ghost()
                        .xsmall()
                        .label(t("cloudflare-runs"))
                        .on_click(move |_, _, cx| cx.open_url(&runs)),
                )
                .child(
                    Button::new("cloudflare-stop")
                        .ghost()
                        .xsmall()
                        .label(t("cloudflare-stop"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            crate::github::stop_cloudflare(&this.state, cx);
                        })),
                ),
        )
    }

    /// Not linked: create a repository, or pick one of the user's.
    fn unlinked(&self, section: gpui_kit::Div, cx: &Context<'_, Self>) -> gpui_kit::Div {
        let github = &self.state.read(cx).github;
        let repositories: Vec<_> = github
            .repositories
            .iter()
            .enumerate()
            .map(|(ix, repository)| {
                let picked = repository.clone();
                let name = if repository.private {
                    t_with("github-private-name", &[("name", &repository.full_name)])
                } else {
                    repository.full_name.clone()
                };
                Button::new(("github-repository", ix))
                    .ghost()
                    .xsmall()
                    .label(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        crate::github::pick(&this.state, picked.clone(), window, cx);
                    }))
            })
            .collect();
        section
            .child(hint(t("github-new-name"), cx))
            .child(Input::new(&self.name).small())
            .child(
                Checkbox::new("github-private")
                    .label(t("github-private"))
                    .checked(self.private)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.private = *checked;
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("github-create")
                            .primary()
                            .label(t("github-create"))
                            .disabled(github.busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let name = this.name.read(cx).value().trim().to_owned();
                                crate::github::create(&this.state, name, this.private, cx);
                            })),
                    )
                    .child(
                        Button::new("github-pick")
                            .label(t("github-pick"))
                            .disabled(github.busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                crate::github::list(&this.state, cx);
                            })),
                    ),
            )
            .children(repositories)
    }
}

impl Render for GitHubSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let section = crate::ui::group(t("github-section"), cx);
        let github = &self.state.read(cx).github;
        if !github.connected() {
            return self.connecting(section, cx);
        }
        let link = github.link.clone();
        let section = self.account(section, cx);
        match link {
            Some(link) => self.linked(section, &link, cx),
            None => self.unlinked(section, cx),
        }
    }
}
