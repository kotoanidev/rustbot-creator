//! The main window: the welcome screen, or the open project's dock (D-044) over a status
//! bar.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement, DockSkin, panel_handle};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use rustbot_core::Project;

use crate::guide::{Close, Guide};
use crate::i18n::{t, t_with};
use crate::panels::{
    CodePanel, Editor, Logs, MarketPanel, OpenWizard, Problems, ProjectTree, Properties,
    SettingsPanel,
};
use crate::run::Run;
use crate::state::AppState;
use crate::wizard::{Done, Wizard};

pub(crate) struct Workspace {
    pub(crate) open: Option<(Entity<AppState>, Entity<DockArea>)>,
    error: Option<String>,
    /// "New project" shows the templates (D-115).
    choosing: bool,
    /// The downloaded templates "New project" shows after the built-in ones (D-201),
    /// read when it opens.
    downloaded: Vec<crate::templates::TemplateFile>,
    /// Settings (D-130), made when first opened: a tab of the dock, or the whole window
    /// before a project is open (`over_welcome`).
    settings: Option<Entity<SettingsPanel>>,
    /// The marketplace (D-202), made when first opened, shown as Settings is.
    market: Option<Entity<MarketPanel>>,
    /// What covers the welcome screen before a project is open.
    over_welcome: Option<Over>,
    /// The first-run wizard (D-128), over everything while it is open.
    wizard: Option<Entity<Wizard>>,
    /// The Developer Portal guide (D-129), over the project while it is open.
    guide: Option<Entity<Guide>>,
    /// The wizard ended at the templates, so the guide follows the new project (D-131).
    guide_next: bool,
    /// The code tabs made so far, by file (D-177); a closed one opens again as it was.
    code: std::collections::BTreeMap<PathBuf, Entity<CodePanel>>,
    /// The bottom panel's tabs, which open when the state asks (D-217).
    bottom: Option<Bottom>,
}

/// Logs and Problems in the bottom dock, which starts closed and opens when the state's
/// counters go up, or from the status bar (D-217).
struct Bottom {
    logs: gpui_kit::component::dock::PanelId,
    problems: gpui_kit::component::dock::PanelId,
    /// The counters last acted on.
    seen: (u64, u64),
    /// The tab the status bar last opened, so its button closes it again.
    showing: Option<gpui_kit::component::dock::PanelId>,
    /// How many problems the graphs have, for the status bar.
    count: usize,
}

/// A panel shown over the welcome screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Over {
    Settings,
    Market,
}

impl Workspace {
    pub(crate) fn new(
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        crate::measure::first_frame(window);
        // A theme that follows the system follows it while the app runs (D-127).
        crate::settings::apply(Some(window), cx);
        cx.observe_window_appearance(window, |_, window, cx| {
            if crate::settings::get(cx).theme.is_empty() {
                gpui_kit::component::Theme::sync_system_appearance(Some(window), cx);
            }
        })
        .detach();
        // Plugins load after the window opens, and change in Settings.
        crate::plugins::observe(cx, |this, cx| {
            if let Some((state, _)) = &this.open {
                let plugins = crate::plugins::current(cx);
                state.update(cx, |state, cx| {
                    state.set_plugins(plugins);
                    cx.notify();
                });
            }
        })
        .detach();
        let mut this = Self {
            open: None,
            error: None,
            choosing: false,
            downloaded: Vec::new(),
            settings: None,
            market: None,
            over_welcome: None,
            wizard: None,
            guide: None,
            guide_next: false,
            code: std::collections::BTreeMap::new(),
            bottom: None,
        };
        // A project named on the command line is opened at once; otherwise the wizard
        // comes first until it was finished or skipped.
        if let Some(path) = path {
            this.open_project(&path, window, cx);
        } else if !crate::settings::get(cx).first_run_done {
            this.open_wizard(window, cx);
        }
        this
    }

    fn open_project(&mut self, root: &Path, window: &mut Window, cx: &mut Context<'_, Self>) {
        match Project::open(root) {
            Ok(project) => self.show(project, window, cx),
            Err(e) => self.error = Some(t_with("error-open", &[("error", &e.to_string())])),
        }
        cx.notify();
    }

    fn create_project(
        &mut self,
        root: &Path,
        template: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.choosing = false;
        let built_in = crate::templates::TEMPLATES.get(template);
        let made = if let Some(template) = built_in {
            crate::templates::create(root, template)
        } else {
            let ix = template - crate::templates::TEMPLATES.len();
            let Some(file) = self.downloaded.get(ix) else {
                return;
            };
            crate::templates::create_from_file(root, file)
        };
        match made {
            Ok(project) => {
                // Made here, so trusted (D-064).
                if let Ok(toolchain) = rustbot_toolchain::Toolchain::locate() {
                    let _ = crate::trust::trust(toolchain.data_dir(), &project.root);
                }
                self.show(project, window, cx);
                if std::mem::take(&mut self.guide_next) {
                    self.open_guide(window, cx);
                }
            }
            Err(e) => self.error = Some(t_with("error-create", &[("error", &e.to_string())])),
        }
        cx.notify();
    }

    fn show(&mut self, project: Project, window: &mut Window, cx: &mut Context<'_, Self>) {
        crate::settings::remember(&project.root, cx);
        let state = cx.new(|cx| AppState::new(project, cx));
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &state,
            window,
            |this, _, _: &crate::state::OpenGuide, window, cx| {
                this.open_guide(window, cx);
            },
        )
        .detach();
        cx.subscribe_in(
            &state,
            window,
            |this, _, open: &crate::state::OpenCode, window, cx| {
                this.open_code(&open.path, open.line, window, cx);
            },
        )
        .detach();
        self.code.clear();
        let tree = cx.new(|cx| ProjectTree::new(state.clone(), cx));
        let properties = cx.new(|cx| Properties::new(state.clone(), window, cx));
        let editor = cx.new(|cx| Editor::new(state.clone(), cx));
        let logs = cx.new(|cx| Logs::new(state.clone(), cx));
        let problems = cx.new(|cx| Problems::new(state.clone(), cx));

        let ids = (
            gpui_kit::component::dock::PanelId::from(logs.entity_id()),
            gpui_kit::component::dock::PanelId::from(problems.entity_id()),
        );
        let (dock, _) = DockSkin::dock_area("main", Some(1), window, cx);
        dock.update(cx, |dock, cx| {
            // The tree on the left, the graph in the centre, and the properties on the
            // right at full height (D-216).
            let side = DockLayout::tabs().panel_view(panel_handle(tree), cx);
            dock.set_dock(DockPlacement::Left, side, window, cx);
            dock.set_dock_size(DockPlacement::Left, px(240.), window, cx);
            let right = DockLayout::tabs().panel_view(panel_handle(properties), cx);
            dock.set_dock(DockPlacement::Right, right, window, cx);
            dock.set_dock_size(DockPlacement::Right, px(340.), window, cx);
            let center = DockLayout::tabs().panel_view(panel_handle(editor), cx);
            dock.set_center(center, window, cx);
            let bottom = DockLayout::tabs()
                .panel_view(panel_handle(logs), cx)
                .panel_view(panel_handle(problems), cx);
            dock.set_dock(DockPlacement::Bottom, bottom, window, cx);
            dock.set_dock_size(DockPlacement::Bottom, px(180.), window, cx);
            dock.set_dock_collapsible(DockPlacement::Bottom, true, window, cx);
            // Closed until there is something to read (D-217).
            if dock.is_dock_open(DockPlacement::Bottom) {
                dock.toggle_dock(DockPlacement::Bottom, window, cx);
            }
        });
        let seen = (state.read(cx).show_logs, state.read(cx).show_problems);
        self.bottom = Some(Bottom {
            logs: ids.0,
            problems: ids.1,
            seen,
            showing: None,
            count: problem_count(state.read(cx)),
        });
        cx.observe_in(&state, window, |this, state, window, cx| {
            let wanted = (state.read(cx).show_logs, state.read(cx).show_problems);
            let count = problem_count(state.read(cx));
            let Some(bottom) = &mut this.bottom else {
                return;
            };
            bottom.count = count;
            let reveal = if wanted.1 > bottom.seen.1 {
                Some(bottom.problems)
            } else if wanted.0 > bottom.seen.0 {
                Some(bottom.logs)
            } else {
                None
            };
            bottom.seen = wanted;
            if let Some(panel) = reveal {
                this.show_bottom(panel, false, window, cx);
            }
        })
        .detach();
        self.open = Some((state, dock));
        self.error = None;
    }

    fn open_wizard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let has_project = self.open.is_some();
        let wizard = cx.new(|cx| Wizard::new(has_project, window, cx));
        cx.subscribe(&wizard, |this, _, done: &Done, cx| {
            crate::settings::change(cx, |settings| settings.first_run_done = true);
            this.wizard = None;
            this.over_welcome = None;
            this.choosing = done.choose_template && this.open.is_none();
            this.downloaded = crate::templates::downloaded();
            this.guide_next = this.choosing;
            cx.notify();
        })
        .detach();
        self.wizard = Some(wizard);
        cx.notify();
    }

    /// Opens the Developer Portal guide for the open project (D-129, D-133).
    fn open_guide(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((state, _)) = &self.open else { return };
        let state = state.clone();
        let guide = cx.new(|cx| Guide::new(state, window, cx));
        cx.subscribe(&guide, |this, _, _: &Close, cx| {
            this.guide = None;
            cx.notify();
        })
        .detach();
        self.guide = Some(guide);
        cx.notify();
    }

    /// Opens the code tab of `path`, or brings it forward, at 0-based `line` (D-177).
    fn open_code(
        &mut self,
        path: &Path,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((state, dock)) = self.open.clone() else {
            return;
        };
        let panel = if let Some(panel) = self.code.get(path) {
            panel.update(cx, |panel, cx| panel.reopened(window, cx));
            panel.clone()
        } else {
            let path = path.to_owned();
            let panel = cx.new(|cx| CodePanel::new(state, path.clone(), window, cx));
            self.code.insert(path, panel.clone());
            panel
        };
        dock.update(cx, |dock, cx| {
            let handle = panel_handle(panel.clone());
            dock.add_panel_view(handle, DockPlacement::Center, None, window, cx);
        });
        if let Some(line) = line {
            panel.update(cx, |panel, cx| panel.go_to(line, window, cx));
        }
        cx.notify();
    }

    /// Opens the bottom dock on `panel`. With `toggle`, from the status bar, a second
    /// click on the tab already shown closes it again.
    fn show_bottom(
        &mut self,
        panel: gpui_kit::component::dock::PanelId,
        toggle: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (Some((_, dock)), Some(bottom)) = (&self.open, &mut self.bottom) else {
            return;
        };
        let open = dock.read(cx).is_dock_open(DockPlacement::Bottom);
        let close = toggle && open && bottom.showing == Some(panel);
        bottom.showing = (!close).then_some(panel);
        dock.update(cx, |dock, cx| {
            if close || !open {
                dock.toggle_dock(DockPlacement::Bottom, window, cx);
            }
            if !close {
                dock.select_panel(panel, window, cx);
            }
        });
        cx.notify();
    }

    /// Opens Settings: as a tab in the dock's centre, or over the welcome screen.
    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let panel = if let Some(panel) = &self.settings {
            panel.clone()
        } else {
            let panel = cx.new(|cx| SettingsPanel::new(window, cx));
            cx.subscribe_in(&panel, window, |this, _, _: &OpenWizard, window, cx| {
                this.open_wizard(window, cx);
            })
            .detach();
            self.settings = Some(panel.clone());
            panel
        };
        self.show_panel(panel_handle(panel), Over::Settings, window, cx);
    }

    /// Opens the marketplace: as a tab in the dock's centre, or over the welcome screen.
    /// It fetches the index when it is made (D-200).
    fn open_market(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let panel = if let Some(panel) = &self.market {
            panel.clone()
        } else {
            let panel = cx.new(|cx| MarketPanel::new(window, cx));
            self.market = Some(panel.clone());
            panel
        };
        self.show_panel(panel_handle(panel), Over::Market, window, cx);
    }

    /// A tab in the dock's centre, or with no project open, `over` the welcome screen.
    fn show_panel(
        &mut self,
        panel: std::sync::Arc<dyn gpui_kit::component::dock::BasePanelView>,
        over: Over,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some((_, dock)) = &self.open {
            dock.update(cx, |dock, cx| {
                dock.add_panel_view(panel, DockPlacement::Center, None, window, cx);
            });
        } else {
            self.over_welcome = Some(over);
        }
        cx.notify();
    }

    /// The welcome screen, before a project is open.
    fn welcome(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(div().text_2xl().child("RustBot Creator"))
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(t("welcome-tagline")),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("new-project")
                            .primary()
                            .label(t("new-project"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choosing = true;
                                this.downloaded = crate::templates::downloaded();
                                this.error = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("open-project")
                            .label(t("open-project"))
                            .on_click(
                                cx.listener(|_, _, window, cx| Self::pick_folder(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("open-market")
                            .label(t("market"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_market(window, cx);
                            })),
                    )
                    .child(Button::new("open-settings").label(t("settings")).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_settings(window, cx);
                        }),
                    )),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(theme.danger).child(error)),
            )
            .children(Self::recent(cx))
    }

    /// The projects opened last, each opened with a click (D-217). A folder that is gone
    /// is left out, though kept in the settings: it may be on a disk not plugged in.
    fn recent(cx: &mut Context<'_, Self>) -> Option<impl IntoElement + use<>> {
        let folders: Vec<PathBuf> = crate::settings::get(cx)
            .recent
            .iter()
            .map(PathBuf::from)
            .filter(|folder| folder.is_dir())
            .collect();
        if folders.is_empty() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let rows = folders.into_iter().enumerate().map(|(ix, folder)| {
            let name = folder.file_name().map_or_else(
                || folder.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let path = folder.display().to_string();
            gpui_kit::component::list::ListItem::new(("recent", ix))
                .child(
                    h_flex()
                        .gap(px(12.))
                        .child(name)
                        .child(div().text_xs().text_color(muted).truncate().child(path)),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_project(&folder, window, cx);
                }))
        });
        Some(
            v_flex()
                .w(px(520.))
                .mt(px(16.))
                .gap(px(2.))
                .child(
                    div()
                        .px(px(12.))
                        .text_sm()
                        .text_color(muted)
                        .child(t("welcome-recent")),
                )
                .children(rows),
        )
    }

    fn pick_folder(window: &mut Window, cx: &mut Context<'_, Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("pick-project-folder").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.pop() else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.open_project(&path, window, cx);
            });
        })
        .detach();
    }

    fn pick_new_folder(template: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let path = cx.prompt_for_new_path(&crate::settings::home(), Some("my-bot"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.create_project(&path, template, window, cx);
            });
        })
        .detach();
    }
}

/// A project named after its folder, from the "Empty" template: a `/ping` command to start
/// from.
#[cfg(test)]
pub(crate) fn new_project(root: &Path) -> Result<Project, rustbot_core::Error> {
    crate::templates::create(root, &crate::templates::TEMPLATES[0])
}

/// The template cards "New project" shows (D-115), then the folder dialog.
fn template_cards(
    downloaded: &[crate::templates::TemplateFile],
    cx: &mut Context<'_, Workspace>,
) -> impl IntoElement {
    let theme = cx.theme();
    let built_in = crate::templates::TEMPLATES.iter().map(|template| {
        (
            t(&format!("template-{}", template.id)),
            t(&format!("template-{}-about", template.id)),
        )
    });
    let files = downloaded.iter().map(|file| (file.title(), file.about()));
    let cards = built_in
        .chain(files)
        .enumerate()
        .map(|(ix, (title, about))| {
            v_flex()
                .id(("template", ix))
                .w(px(260.))
                .gap(px(6.))
                .p(px(12.))
                .border_1()
                .border_color(theme.border)
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(theme.secondary_hover))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(about),
                )
                .on_click(cx.listener(move |_, _, window, cx| {
                    Workspace::pick_new_folder(ix, window, cx);
                }))
        })
        .collect::<Vec<_>>();
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(16.))
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(div().text_xl().child(t("choose-template")))
        .child(
            h_flex()
                .flex_wrap()
                .justify_center()
                .max_w(px(840.))
                .gap(px(12.))
                .children(cards),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(t("template-fill-hint")),
        )
        .child(
            Button::new("templates-back")
                .label(t("back"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.choosing = false;
                    cx.notify();
                })),
        )
}

/// Settings over the welcome screen, before a project is open (D-130).
fn settings_screen(panel: gpui_kit::AnyView, cx: &mut Context<'_, Workspace>) -> impl IntoElement {
    v_flex()
        .size_full()
        .bg(cx.theme().background)
        .child(div().flex_1().min_h_0().child(panel))
        .child(
            h_flex()
                .p(px(16.))
                .child(
                    Button::new("settings-back")
                        .label(t("back"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.over_welcome = None;
                            cx.notify();
                        })),
                ),
        )
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        crate::measure::frame_start();
        if let Some(wizard) = &self.wizard {
            return div().size_full().child(wizard.clone()).into_any_element();
        }
        if let Some(guide) = &self.guide {
            return div().size_full().child(guide.clone()).into_any_element();
        }
        if self.open.is_none() && self.choosing {
            return template_cards(&self.downloaded, cx).into_any_element();
        }
        if self.open.is_none() {
            let over: Option<gpui_kit::AnyView> = match self.over_welcome {
                Some(Over::Settings) => self.settings.clone().map(Into::into),
                Some(Over::Market) => self.market.clone().map(Into::into),
                None => None,
            };
            if let Some(panel) = over {
                return settings_screen(panel, cx).into_any_element();
            }
        }
        let Some((state, dock)) = &self.open else {
            return self.welcome(cx).into_any_element();
        };
        let toolbar = toolbar(state, cx);
        let bottom_buttons = self.bottom_buttons(cx);
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(toolbar)
            .child(div().flex_1().min_h_0().child(dock.clone()))
            .child(
                h_flex()
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(16.))
                    .justify_between()
                    .bg(theme.status_bar)
                    .border_t_1()
                    .border_color(theme.status_bar_border)
                    .text_xs()
                    .child(h_flex().children(bottom_buttons))
                    .child(
                        h_flex()
                            .gap(px(16.))
                            .child(format!("Rust {}", rustbot_core::RUST_VERSION))
                            .child(t("status-language"))
                            .child(
                                Button::new("status-market")
                                    .ghost()
                                    .xsmall()
                                    .label(t("market"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_market(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("status-settings")
                                    .ghost()
                                    .xsmall()
                                    .label(format!("⚙ {}", t("settings")))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_settings(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(crate::measure::frame_end())
            .into_any_element()
    }
}

/// How many problems the project's graphs have, as the Problems panel lists them.
fn problem_count(state: &AppState) -> usize {
    state
        .project
        .graphs
        .iter()
        .map(|file| state.registry.validate(&file.graph).len())
        .sum()
}

impl Workspace {
    /// "Logs" and "Problems: N" in the status bar, which open and close the bottom dock
    /// on their tab (D-217).
    fn bottom_buttons(&self, cx: &mut Context<'_, Self>) -> Option<impl IntoElement + use<>> {
        let bottom = self.bottom.as_ref()?;
        let (logs, problems) = (bottom.logs, bottom.problems);
        Some(
            h_flex()
                .gap(px(4.))
                .child(
                    Button::new("status-logs")
                        .ghost()
                        .xsmall()
                        .label(t("panel-logs"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.show_bottom(logs, true, window, cx);
                        })),
                )
                .child(
                    Button::new("status-problems")
                        .ghost()
                        .xsmall()
                        .label(t_with(
                            "status-problems",
                            &[("count", &bottom.count.to_string())],
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.show_bottom(problems, true, window, cx);
                        })),
                ),
        )
    }
}

/// The toolbar above the dock: Run/Stop, Export, Host and Publish, then the bot's state
/// (D-071, D-217).
fn toolbar(state: &Entity<AppState>, cx: &mut Context<'_, Workspace>) -> impl IntoElement + use<> {
    let (button, label) = match &state.read(cx).run {
        Run::Stopped => {
            let state = state.clone();
            let button = Button::new("run")
                .primary()
                .small()
                .label(format!("▶ {}", t("run")))
                .on_click(move |_, window, cx| crate::run::start(state.clone(), window, cx));
            (Some(button), t("status-stopped"))
        }
        Run::Busy(text) => (None, text.clone()),
        Run::Running(_) => {
            let state = state.clone();
            let button = Button::new("stop")
                .danger()
                .small()
                .label(format!("■ {}", t("stop")))
                .on_click(move |_, _, cx| crate::run::stop(&state, cx));
            (Some(button), t("status-running"))
        }
    };
    // Export and hosting build too, so they wait while the bot runs or builds (D-137).
    let stopped = matches!(state.read(cx).run, Run::Stopped);
    let export = stopped.then(|| {
        let state = state.clone();
        Button::new("export")
            .outline()
            .small()
            .label(t("export"))
            .on_click(move |_, window, cx| crate::export::start(state.clone(), window, cx))
    });
    let hosted = &state.read(cx).hosted;
    let not_hosted = hosted.state == Some(rustbot_runner::service::State::Missing);
    let host = (crate::host::AVAILABLE && stopped && not_hosted).then(|| {
        let state = state.clone();
        Button::new("host")
            .outline()
            .small()
            .label(t("host"))
            .on_click(move |_, window, cx| crate::host::host(state.clone(), window, cx))
    });
    // Publishing to Cloud, when signed in and not yet published (D-171).
    let published = &state.read(cx).published;
    let publish = (stopped && published.signed_in() && published.bot.is_none()).then(|| {
        let state = state.clone();
        Button::new("publish")
            .outline()
            .small()
            .label(t("cloud-publish"))
            .on_click(move |_, window, cx| crate::publish::publish(state.clone(), window, cx))
    });
    let theme = cx.theme();
    h_flex()
        .h(px(40.))
        .px(px(8.))
        .gap(px(8.))
        .flex_shrink_0()
        .bg(theme.tab_bar)
        .border_b_1()
        .border_color(theme.border)
        .children(button)
        .children(export)
        .children(host)
        .children(publish)
        .child(
            h_flex()
                .ml(px(8.))
                .gap(px(16.))
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(label)
                .children(hosted.label())
                .children(published.label()),
        )
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_new_project_starts_with_a_valid_ping() {
        let dir = std::env::temp_dir().join(format!("rustbot-new-{}", std::process::id()));
        let project = super::new_project(&dir.join("my-bot")).unwrap();
        assert_eq!(project.manifest.bot.name, "my-bot");
        let registry = rustbot_core::Registry::with_core();
        assert_eq!(registry.validate(&project.graphs[0].graph), Vec::new());
        assert_eq!(rustbot_core::Project::open(&project.root).unwrap(), project);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Run first asks to trust a project the app did not make (D-064); Cancel builds
    /// nothing.
    #[gpui_kit::test]
    fn run_asks_before_building_a_project_from_elsewhere(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("run", cx);
        });
        cx.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer(&crate::i18n::t("cancel"));
        cx.run_until_parked();
        cx.read(|cx| {
            let (state, _) = workspace.read(cx).open.as_ref().unwrap();
            let state = state.read(cx);
            assert!(matches!(state.run, crate::run::Run::Stopped));
            assert_eq!(
                state.logs.last().unwrap().text,
                crate::i18n::t("run-cancelled")
            );
        });
        assert!(!root.join("generated").exists());
    }

    /// The bottom panel starts closed, opens on an error, and its status bar button closes
    /// it again (D-217).
    #[gpui_kit::test]
    fn the_bottom_panel_opens_when_there_is_something_to_read(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::dock::DockPlacement;
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        let open = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let (_, dock) = workspace.read(cx).open.as_ref().unwrap();
                dock.read(cx).is_dock_open(DockPlacement::Bottom)
            })
        };
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        assert!(!open(cx));
        let state = cx.read(|cx| workspace.read(cx).open.as_ref().unwrap().0.clone());
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.log_error("broken".to_owned());
                cx.notify();
            });
        });
        cx.run_until_parked();
        assert!(open(cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("status-logs", cx);
        });
        assert!(!open(cx));
    }

    /// A project opened once is listed on the welcome screen and opens with a click
    /// (D-217).
    #[gpui_kit::test]
    fn a_recent_project_opens_from_the_welcome_screen(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::settings::init(Some(dir.path().join("settings.toml")), cx);
            crate::settings::change(cx, |settings| settings.first_run_done = true);
            crate::settings::remember(&root, cx);
        });
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(None, window, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("recent", 0usize), cx);
        });
        cx.read(|cx| assert!(workspace.read(cx).open.is_some()));
    }

    /// Settings open over the welcome screen, and as a tab once a project is open (D-130).
    #[gpui_kit::test]
    fn settings_open_from_the_welcome_screen_and_the_status_bar(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::settings::init(Some(dir.path().join("settings.toml")), cx);
        });
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(None, window, cx));
        // The wizard's "done" is handled after the update that clicked it.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("wizard-skip", cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("open-settings", cx);
            window.render_frame(cx);
        });
        cx.read(|cx| {
            let workspace = workspace.read(cx);
            assert_eq!(workspace.over_welcome, Some(super::Over::Settings));
            assert!(workspace.settings.is_some());
        });
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_project(&root, window, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("status-settings", cx);
            window.render_frame(cx);
        });
        cx.read(|cx| assert!(workspace.read(cx).open.is_some()));
    }

    /// The first start shows the wizard (D-128). Going through it to "Choose a template"
    /// shows the templates and remembers that it is done, so it does not come again.
    #[gpui_kit::test]
    fn the_wizard_comes_first_and_ends_at_the_templates(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.toml");
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::settings::init(Some(settings.clone()), cx);
        });
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(None, window, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            for button in ["wizard-next", "wizard-next", "wizard-template"] {
                window.click(button, cx);
                window.render_frame(cx);
            }
        });
        cx.read(|cx| {
            let workspace = workspace.read(cx);
            assert!(workspace.wizard.is_none() && workspace.choosing);
        });
        assert!(
            std::fs::read_to_string(&settings)
                .unwrap()
                .contains("first-run-done = true")
        );
        let (again, cx) = cx.add_window_view(|window, cx| super::Workspace::new(None, window, cx));
        cx.read(|cx| assert!(again.read(cx).wizard.is_none()));
    }

    /// "Connect to Discord…" in the bot settings opens the guide over the project, and
    /// "Finish" closes it (D-133).
    #[gpui_kit::test]
    fn the_bot_settings_open_the_discord_guide(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        workspace.update(cx, |workspace, cx| {
            let (state, _) = workspace.open.as_ref().unwrap();
            state.update(cx, |state, cx| {
                state.bot_selected = true;
                cx.notify();
            });
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("connect-discord", cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(workspace.read(cx).guide.is_some());
            window.click("guide-done", cx);
        });
        cx.read(|cx| assert!(workspace.read(cx).guide.is_none()));
    }

    /// The license picked in the bot settings is written to `project.toml` (D-136).
    #[gpui_kit::test]
    fn the_license_is_saved(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        workspace.update(cx, |workspace, cx| {
            let (state, _) = workspace.open.as_ref().unwrap();
            state.update(cx, |state, cx| state.set_license("MIT-0", cx));
        });
        let manifest = std::fs::read_to_string(root.join("project.toml")).unwrap();
        assert!(manifest.contains("license = \"MIT-0\""), "{manifest}");
    }

    /// The Cloud section is hidden without Cloud's address, offers signing in when signed
    /// out, and shows the published bot with its backups (D-171, D-174).
    #[gpui_kit::test]
    fn the_cloud_section_follows_the_sign_in_and_the_bot(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;

        use crate::publish::Published;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        let set = |published: Published, cx: &mut gpui_kit::VisualTestContext| {
            workspace.update(cx, |workspace, cx| {
                let (state, _) = workspace.open.as_ref().unwrap();
                state.update(cx, |state, cx| {
                    state.published = published;
                    state.bot_selected = true;
                    cx.notify();
                });
            });
        };
        let shown = |id: &'static str, cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find(id).is_some()
            })
        };
        assert!(!shown("cloud-sign-in", cx));

        let mut signed_out = Published::default();
        signed_out.address = Some("https://cloud.example.com".to_owned());
        set(signed_out, cx);
        assert!(shown("cloud-sign-in", cx));

        set(
            Published::signed_in_for_test("https://cloud.example.com", "Alice"),
            cx,
        );
        assert!(shown("cloud-publish", cx));
        assert!(shown("publish", cx));
        assert!(!shown("cloud-sign-in", cx));

        let mut published = Published::signed_in_for_test("https://cloud.example.com", "Alice");
        published.bot = Some(crate::cloud::Bot {
            state: "running".to_owned(),
            deployed_at: Some("2026-11-24T15:19:49Z".to_owned()),
            codegen: String::new(),
            memory_kb: Some(7168),
            has_token: true,
        });
        let backup = |id: &str| crate::cloud::Backup {
            id: id.to_owned(),
            time: "2026-11-24T15:19:49Z".to_owned(),
            size: 2048,
        };
        published.backups = vec![backup("2"), backup("1")];
        set(published, cx);
        for id in ["cloud-update", "cloud-switch", "cloud-delete"] {
            assert!(shown(id, cx), "{id}");
        }
        assert!(!shown("publish", cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("cloud-restore", 1usize)).is_some());
            assert!(window.try_find(("cloud-download", 0usize)).is_some());
        });
    }

    /// A code file opens in one tab, which comes forward when asked for again (D-177).
    #[gpui_kit::test]
    fn a_code_file_opens_once(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        for _ in 0..2 {
            workspace.update(cx, |workspace, cx| {
                let (state, _) = workspace.open.as_ref().unwrap();
                state.update(cx, |_, cx| {
                    cx.emit(crate::state::OpenCode {
                        path: "generated/src/main.rs".into(),
                        line: Some(3),
                    });
                });
            });
            cx.run_until_parked();
        }
        cx.read(|cx| assert_eq!(workspace.read(cx).code.len(), 1));
    }

    #[test]
    fn the_language_is_known() {
        assert!(["en", "pl"].contains(&crate::i18n::language()));
    }
}
