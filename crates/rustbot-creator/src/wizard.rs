//! The first-run wizard (D-128): the language and look, then gcc and the private Rust with
//! consent, then a first project from a template. Every step can be skipped, and Settings
//! open it again.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, AsyncWindowContext, Context, Entity, EventEmitter, FontWeight, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div, px, rems,
};

use crate::i18n::{t, t_with};
use crate::install::{self, Progress};
use crate::panels::SettingsPanel;
use crate::ui::{SMALL, heading, hint, list, row, state_mark, step_mark};

/// The wizard is over.
pub(crate) struct Done {
    /// The user wants to make a project from a template now.
    pub(crate) choose_template: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Appearance,
    Toolchain,
    Project,
}

impl Step {
    fn name(self) -> String {
        match self {
            Self::Appearance => t("wizard-appearance"),
            Self::Toolchain => t("wizard-toolchain"),
            Self::Project => t("wizard-project"),
        }
    }
}

const STEPS: [Step; 3] = [Step::Appearance, Step::Toolchain, Step::Project];

/// What the toolchain step knows.
enum Setup {
    Checking,
    Found {
        gcc: bool,
        rust: bool,
    },
    Installing {
        step: String,
        lines: Vec<String>,
    },
    /// What went wrong, and the last lines of the installer's output, which say why.
    Failed {
        error: String,
        lines: Vec<String>,
    },
}

/// How many lines of the installer's output the step shows.
const SHOWN_LINES: usize = 8;

pub(crate) struct Wizard {
    step: Step,
    appearance: Entity<SettingsPanel>,
    setup: Setup,
    /// A project is open, so the last step does not offer a new one.
    has_project: bool,
}

impl EventEmitter<Done> for Wizard {}

impl Wizard {
    pub(crate) fn new(has_project: bool, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let appearance = cx.new(|cx| SettingsPanel::appearance(window, cx));
        let mut wizard = Self {
            step: Step::Appearance,
            appearance,
            setup: Setup::Checking,
            has_project,
        };
        wizard.check(cx);
        wizard
    }

    /// Starts at the step that installs gcc and Rust.
    pub(crate) fn show_toolchain(&mut self) {
        self.step = Step::Toolchain;
    }

    /// Looks for gcc and the private Rust in the background.
    fn check(&mut self, cx: &mut Context<'_, Self>) {
        self.setup = Setup::Checking;
        cx.spawn(async move |this, cx| {
            let (gcc, rust) = cx
                .background_spawn(async {
                    let rust = rustbot_toolchain::Toolchain::locate()
                        .is_ok_and(|toolchain| toolchain.is_installed());
                    (rustbot_toolchain::c_compiler().is_some(), rust)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.setup = Setup::Found { gcc, rust };
                cx.notify();
            });
        })
        .detach();
    }

    /// Installs what is missing, asking first, and shows the progress in the step.
    fn install(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Ok(toolchain) = rustbot_toolchain::Toolchain::locate() else {
            self.setup = Setup::Failed {
                error: t("error-no-home"),
                lines: Vec::new(),
            };
            return;
        };
        self.setup = Setup::Installing {
            step: String::new(),
            lines: Vec::new(),
        };
        let this = cx.entity().downgrade();
        window
            .spawn(cx, async move |cx| {
                let report = |cx: &mut AsyncWindowContext, progress: Progress| {
                    let _ = this.update(cx, |this, cx| {
                        if let Setup::Installing { step, lines } = &mut this.setup {
                            match progress {
                                Progress::Step(text) => *step = text,
                                Progress::Lines(new) => {
                                    lines.extend(new);
                                    let old = lines.len().saturating_sub(SHOWN_LINES);
                                    lines.drain(..old);
                                }
                            }
                        }
                        cx.notify();
                    });
                };
                let result = install::install(cx, &toolchain, &report).await;
                let _ = this.update(cx, |this, cx| match result {
                    Ok(()) => this.check(cx),
                    Err(error) => this.failed(error, cx),
                });
            })
            .detach();
        cx.notify();
    }

    /// The installation failed: the output shown so far stays above `error`.
    fn failed(&mut self, error: String, cx: &mut Context<'_, Self>) {
        let lines = match &mut self.setup {
            Setup::Installing { lines, .. } => std::mem::take(lines),
            _ => Vec::new(),
        };
        self.setup = Setup::Failed { error, lines };
        cx.notify();
    }

    fn go(&mut self, by: isize, cx: &mut Context<'_, Self>) {
        let at = STEPS.iter().position(|&s| s == self.step).unwrap_or(0);
        if let Some(&step) = at.checked_add_signed(by).and_then(|ix| STEPS.get(ix)) {
            self.step = step;
            cx.notify();
        }
    }

    fn toolchain_step(&self, cx: &mut Context<'_, Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let version = [("version", rustbot_core::RUST_VERSION)];
        let install = Button::new("wizard-install")
            .label(t("wizard-install"))
            .on_click(cx.listener(|this, _, window, cx| this.install(window, cx)));
        let output = |lines: &[String]| {
            v_flex()
                .p(px(10.))
                .h(px(180.))
                .overflow_hidden()
                .justify_end()
                .rounded(px(6.))
                .bg(crate::panels::canvas_color(theme))
                .font_family(theme.mono_font_family.clone())
                .text_size(SMALL)
                .text_color(theme.muted_foreground)
                .children(lines.iter().cloned())
        };
        match &self.setup {
            Setup::Checking => v_flex().child(hint(t("wizard-checking"), cx)),
            Setup::Found { gcc, rust } => {
                let compiler = crate::install::compiler_text(if *gcc {
                    "wizard-gcc-found"
                } else {
                    "wizard-gcc-missing"
                });
                let rust_text = if *rust {
                    "wizard-rust-found"
                } else {
                    "wizard-rust-missing"
                };
                let line = |found: bool, text: String| {
                    let name = h_flex()
                        .gap(px(10.))
                        .child(state_mark(found, cx))
                        .child(text);
                    row(name, None)
                };
                let rows = [
                    line(*gcc, compiler),
                    line(*rust, t_with(rust_text, &version)),
                ];
                let missing = !(*gcc && *rust);
                v_flex()
                    .gap(px(12.))
                    .child(list(rows, cx))
                    .children(missing.then(|| h_flex().child(install.primary())))
            }
            Setup::Installing { step, lines } => v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(Spinner::new().small())
                        .child(step.clone()),
                )
                .child(output(lines)),
            Setup::Failed { error, lines } => v_flex()
                .gap(px(12.))
                .children((!lines.is_empty()).then(|| output(lines)))
                .child(div().text_color(theme.danger).child(error.clone()))
                .child(h_flex().child(install)),
        }
    }

    /// The left side: the app and the steps, so that one sees how much is left.
    fn rail(&self, number: usize, cx: &Context<'_, Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let steps = STEPS.iter().enumerate().map(|(ix, &step)| {
            let current = step == self.step;
            // A step skipped with something left to install is not done.
            let skipped = step == Step::Toolchain && !self.ready();
            let done = ix + 1 < number && !skipped;
            h_flex()
                .min_h(px(32.))
                .gap(px(10.))
                .child(step_mark(ix + 1, done, current, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(if current {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(step.name()),
                )
        });
        v_flex()
            .w(px(260.))
            .flex_shrink_0()
            .p(px(20.))
            .gap(px(20.))
            .border_r_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap(px(10.))
                    .child(
                        Icon::new(IconName::Bot)
                            .size(px(22.))
                            .text_color(theme.primary),
                    )
                    .child(
                        div()
                            .text_size(rems(15. / 13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("RustBot Creator"),
                    ),
            )
            .child(v_flex().children(steps))
    }

    /// Back, and Next, Skip or the last step's choices.
    fn buttons(&self, number: usize, cx: &mut Context<'_, Self>) -> gpui_kit::Div {
        let busy = matches!(self.setup, Setup::Installing { .. });
        let mut buttons = h_flex().gap(px(8.));
        if number > 1 && !busy {
            buttons = buttons.child(
                Button::new("wizard-back")
                    .label(t("back"))
                    .on_click(cx.listener(|this, _, _, cx| this.go(-1, cx))),
            );
        }
        buttons = match self.step {
            Step::Project if !self.has_project => buttons
                .child(
                    Button::new("wizard-later")
                        .label(t("wizard-later"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(Done {
                                choose_template: false,
                            });
                        })),
                )
                .child(
                    Button::new("wizard-template")
                        .primary()
                        .label(t("wizard-template"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(Done {
                                choose_template: true,
                            });
                        })),
                ),
            Step::Project => buttons.child(
                Button::new("wizard-finish")
                    .primary()
                    .label(t("wizard-finish"))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(Done {
                            choose_template: false,
                        });
                    })),
            ),
            Step::Toolchain if busy => buttons,
            Step::Toolchain if !self.ready() => buttons.child(
                Button::new("wizard-next")
                    .label(t("wizard-skip-step"))
                    .on_click(cx.listener(|this, _, _, cx| this.go(1, cx))),
            ),
            Step::Appearance | Step::Toolchain => buttons.child(
                Button::new("wizard-next")
                    .primary()
                    .label(t("wizard-next"))
                    .on_click(cx.listener(|this, _, _, cx| this.go(1, cx))),
            ),
        };
        buttons
    }

    /// What the last step says of the tools, once they were looked for: the step that
    /// installs them can be skipped.
    fn outcome(&self) -> Option<&'static str> {
        match self.setup {
            Setup::Checking => None,
            _ if self.ready() => Some("wizard-ready"),
            _ => Some("wizard-not-ready"),
        }
    }

    /// Whether the toolchain step has nothing left to install.
    fn ready(&self) -> bool {
        matches!(
            self.setup,
            Setup::Found {
                gcc: true,
                rust: true
            }
        )
    }
}

impl Render for Wizard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let number = STEPS.iter().position(|&s| s == self.step).unwrap_or(0) + 1;
        let (about, body) = match self.step {
            Step::Appearance => (
                t("wizard-appearance-about"),
                v_flex().child(self.appearance.clone()),
            ),
            Step::Toolchain => (
                crate::install::compiler_text("wizard-toolchain-about-gcc"),
                self.toolchain_step(cx),
            ),
            Step::Project => {
                let about = t(if self.has_project {
                    "wizard-project-open"
                } else {
                    "wizard-project-about"
                });
                let about = match self.outcome() {
                    Some(outcome) => format!("{} {about}", t(outcome)),
                    None => about,
                };
                (about, v_flex())
            }
        };
        let rail = self.rail(number, cx);
        let buttons = self.buttons(number, cx);
        let theme = cx.theme();
        let content = v_flex()
            .flex_1()
            .min_w_0()
            .child(
                v_flex()
                    .flex_1()
                    .p(px(24.))
                    .gap(px(16.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .child(heading(self.step.name()))
                            .child(div().text_color(theme.muted_foreground).child(about)),
                    )
                    .child(body),
            )
            .child(
                h_flex()
                    .justify_between()
                    .px(px(16.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        Button::new("wizard-skip")
                            .ghost()
                            .label(t("wizard-skip"))
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(Done {
                                    choose_template: false,
                                });
                            })),
                    )
                    .child(buttons),
            );
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(crate::panels::canvas_color(theme))
            .text_color(theme.foreground)
            .child(
                h_flex()
                    .items_stretch()
                    .w(px(880.))
                    .max_w_full()
                    .min_h(px(400.))
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(px(10.))
                    .child(rail)
                    .child(content),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Setup, Wizard};

    /// The last step says that everything is ready only when it is, and a failed
    /// installation keeps the output that says why.
    #[gpui_kit::test]
    fn the_wizard_says_what_became_of_the_tools(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let (wizard, cx) = cx.add_window_view(|window, cx| Wizard::new(false, window, cx));
        cx.run_until_parked();
        wizard.update(cx, |wizard, cx| {
            wizard.setup = Setup::Checking;
            assert_eq!(wizard.outcome(), None);
            wizard.setup = Setup::Found {
                gcc: true,
                rust: false,
            };
            assert_eq!(wizard.outcome(), Some("wizard-not-ready"));
            wizard.setup = Setup::Found {
                gcc: true,
                rust: true,
            };
            assert_eq!(wizard.outcome(), Some("wizard-ready"));
            wizard.setup = Setup::Installing {
                step: String::new(),
                lines: vec!["access denied".to_owned()],
            };
            wizard.failed("The lines above say why.".to_owned(), cx);
            assert!(
                matches!(&wizard.setup, Setup::Failed { lines, .. } if lines == &["access denied"])
            );
            assert_eq!(wizard.outcome(), Some("wizard-not-ready"));
        });
    }
}
