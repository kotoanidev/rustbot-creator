//! The main window: the welcome screen, or the open project's dock (D-044) over a status
//! bar.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dock::{
    DockArea, DockLayout, DockPlacement, DockSkin, PaneRef, panel_handle,
};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    Anchor, App, AppContext as _, Context, Entity, FontWeight, Hsla, IntoElement, Keystroke,
    Modifiers, ParentElement as _, PathPromptOptions, Render, Styled as _, Subscription,
    WeakEntity, Window, div, px,
};
use rustbot_core::Project;

use crate::guide::{Close, Guide};
use crate::i18n::{t, t_with};
use crate::panels::{
    CodePanel, Editor, Logs, MarketPanel, OpenWizard, Problems, ProjectTree, Properties,
    SettingsPanel,
};
use crate::run::Run;
use crate::state::{AppState, Save};
use crate::ui::SMALL;
use crate::wizard::{Done, Wizard};

mod search;
mod start;

pub(crate) struct Workspace {
    pub(crate) open: Option<(Entity<AppState>, Entity<DockArea>)>,
    /// The language the panels were last told of.
    language: &'static str,
    error: Option<String>,
    /// "New project" shows the templates (D-115).
    choosing: bool,
    /// What the start page shows, once it is read.
    start: Option<start::Start>,
    /// The search of Ctrl+K, while it is open (D-224).
    search: Option<search::Search>,
    _keys: Subscription,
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
    /// How many problems and warnings the graphs have, for the status bar.
    count: (usize, usize),
    /// The private Rust was there when last looked at; looked for until it is.
    rust: std::cell::Cell<bool>,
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
        // Heard before anything focused, so that the shortcuts work everywhere.
        let (this, handle) = (cx.entity().downgrade(), window.window_handle());
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == handle {
                let _ = this.update(cx, |this, cx| this.key(&event.keystroke, window, cx));
            }
        });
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
        // The open project's panels say their words again in a new language.
        crate::settings::observe(cx, |this, cx| {
            let language = crate::i18n::language();
            if std::mem::replace(&mut this.language, language) != language
                && let Some((state, _)) = &this.open
            {
                state.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
        // Closing the window asks first when something could not be saved.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| {
                let saved = this.save_all(cx);
                if !saved {
                    this.leave(window, cx, |_, window, _| window.remove_window());
                }
                saved
            })
            .unwrap_or(true)
        });
        let mut this = Self {
            open: None,
            language: crate::i18n::language(),
            error: None,
            choosing: false,
            start: None,
            search: None,
            _keys: keys,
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
        if this.open.is_none() {
            Self::refresh_start(cx);
        }
        this
    }

    /// Opens the project in `root` in place of the open one, which is saved first: it may
    /// be the same one.
    fn open_project(&mut self, root: &Path, window: &mut Window, cx: &mut Context<'_, Self>) {
        let root = root.to_owned();
        self.leave(window, cx, move |this, window, cx| {
            match Project::open(&root) {
                Ok(project) => this.show(project, window, cx),
                Err(e) => {
                    let error = t_with("error-open", &[("error", &e.to_string())]);
                    if let Some((state, _)) = &this.open {
                        state.update(cx, |state, cx| {
                            state.log_error(error);
                            cx.notify();
                        });
                    } else {
                        // The start page shows it.
                        this.over_welcome = None;
                        this.error = Some(error);
                    }
                }
            }
            cx.notify();
        });
    }

    /// Saves the open project's graphs and code tabs. `false` when some of it could not be.
    fn save_all(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let Some((state, _)) = &self.open else {
            return true;
        };
        let mut saved = state.update(cx, |state, cx| {
            state.save_now();
            cx.notify();
            state.save_state() == Save::Saved
        });
        for panel in self.code.values() {
            saved &= panel.update(cx, |panel, cx| {
                panel.save_now(cx);
                panel.is_saved()
            });
        }
        saved
    }

    /// Does `then`, which leaves the open project, once everything is saved, or the user
    /// agrees to lose what could not be.
    fn leave(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
    ) {
        if self.save_all(cx) {
            then(self, window, cx);
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let (title, detail, yes) = (t("leave-title"), t("leave-detail"), t("leave-yes"));
            if crate::install::ask(cx, &title, &detail, &yes).await {
                let _ = this.update_in(cx, then);
            }
        })
        .detach();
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
            let downloaded = self.start.as_ref().map(|start| &start.downloaded);
            let Some(file) = downloaded.and_then(|files| files.get(ix)) else {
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
        let (dock, skin) = DockSkin::dock_area("main", Some(1), window, cx);
        // The status bar opens and closes the bottom panel, so a closed one takes no
        // space (D-224); tabs that close show their ×.
        skin.set_collapsed_tab_bar_visible(false, cx);
        skin.set_close_button_visible(true, cx);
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
            count: problem_count(state.read(cx)),
            rust: std::cell::Cell::default(),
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
        self.over_welcome = None;
        self.error = None;
        self.choosing = false;
    }

    fn open_wizard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let has_project = self.open.is_some();
        let wizard = cx.new(|cx| Wizard::new(has_project, window, cx));
        cx.subscribe(&wizard, |this, _, done: &Done, cx| {
            crate::settings::change(cx, |settings| settings.first_run_done = true);
            this.wizard = None;
            this.over_welcome = None;
            // It may have installed Rust.
            if let Some(settings) = &this.settings {
                settings.update(cx, SettingsPanel::measure);
            }
            this.choosing = done.choose_template && this.open.is_none();
            Self::refresh_start(cx);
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
        let Some((_, dock)) = &self.open else {
            return;
        };
        let open = dock.read(cx).is_dock_open(DockPlacement::Bottom);
        let close = toggle && open && shows(dock.read(cx), panel);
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
            // A run may have installed Rust since.
            panel.update(cx, SettingsPanel::measure);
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
            self.choosing = false;
            self.over_welcome = Some(over);
        }
        cx.notify();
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
                this.leave(window, cx, move |this, window, cx| {
                    this.create_project(&path, template, window, cx);
                });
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

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        crate::measure::frame_start();
        if let Some(wizard) = &self.wizard {
            return div().size_full().child(wizard.clone()).into_any_element();
        }
        if let Some(guide) = &self.guide {
            return div().size_full().child(guide.clone()).into_any_element();
        }
        let search = self.search_overlay(cx);
        let Some((state, dock)) = &self.open else {
            return div()
                .relative()
                .size_full()
                .child(self.start_page(window, cx))
                .children(search)
                .into_any_element();
        };
        let toolbar = toolbar(state, cx);
        let status_bar = self.status_bar(cx);
        let theme = cx.theme();
        v_flex()
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(toolbar)
            .child(div().flex_1().min_h_0().child(dock.clone()))
            .children(status_bar)
            .children(search)
            .child(crate::measure::frame_end())
            .into_any_element()
    }
}

/// Whether `panel` is the tab in front in the bottom dock.
fn shows(dock: &DockArea, panel: gpui_kit::component::dock::PanelId) -> bool {
    let mut shown = false;
    if let Some(tree) = dock.layout(DockPlacement::Bottom) {
        tree.root().walk(&mut |node| {
            if let PaneRef::Tabs { panels, active_ix } = node.kind() {
                shown |= panels.get(active_ix) == Some(&panel);
            }
        });
    }
    shown
}

/// How many problems and warnings the project's graphs have, as the Problems panel lists
/// them.
fn problem_count(state: &AppState) -> (usize, usize) {
    let graphs = state.project.graphs.iter().map(|file| &file.graph);
    graphs.fold((0, 0), |(problems, warnings), graph| {
        (
            problems + state.registry.validate(graph).len(),
            warnings + state.registry.warnings(graph).len(),
        )
    })
}

impl Workspace {
    /// The shortcuts of the whole window (D-224).
    fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<'_, Self>) {
        let modifiers = key.modifiers;
        // At once, also with something typed, which the list would clear first.
        if key.key == "escape" && !modifiers.modified() && self.search.is_some() {
            self.close_search(window, cx);
            cx.stop_propagation();
            return;
        }
        if !modifiers.secondary(cx) || modifiers.shift || modifiers.alt {
            return;
        }
        let busy = self.wizard.is_some() || self.guide.is_some();
        let stopped = self
            .open
            .as_ref()
            .is_none_or(|(state, _)| matches!(state.read(cx).run, Run::Stopped));
        match key.key.as_str() {
            "k" => self.toggle_search(window, cx),
            "," if !busy => {
                self.close_search(window, cx);
                self.open_settings(window, cx);
            }
            // Another project waits while the bot runs or builds, as in the menu.
            "o" if !busy && stopped => {
                self.close_search(window, cx);
                Self::pick_folder(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Saves the open project and closes it, back to the start page (D-224).
    fn close_project(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.leave(window, cx, |this, _, cx| {
            this.open = None;
            this.bottom = None;
            this.guide = None;
            this.code.clear();
            Self::refresh_start(cx);
            cx.notify();
        });
    }

    /// The status bar (D-217, D-224): the problems and the logs, each opening and closing
    /// the bottom panel on its tab, and the Rust that builds the bot.
    fn status_bar(&self, cx: &mut Context<'_, Self>) -> Option<impl IntoElement + use<>> {
        let bottom = self.bottom.as_ref()?;
        let (logs, problems, count) = (bottom.logs, bottom.problems, bottom.count);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (icon, color) = match count {
            (0, 0) => (IconName::CircleCheck, theme.success),
            (0, _) => (IconName::TriangleAlert, theme.warning),
            _ => (IconName::CircleX, theme.danger),
        };
        let counted = |id: &str, count: usize| {
            (count > 0).then(|| t_with(id, &[("count", &count.to_string())]))
        };
        let counts = [
            counted("status-problems", count.0),
            counted("status-warnings", count.1),
        ];
        if !bottom.rust.get()
            && let Some((state, _)) = &self.open
            && let Some(toolchain) = &state.read(cx).toolchain
        {
            bottom.rust.set(toolchain.is_installed());
        }
        let rust = if bottom.rust.get() {
            div()
                .px(px(8.))
                .child(format!("Rust {}", rustbot_core::RUST_VERSION))
                .into_any_element()
        } else {
            let icon = Icon::new(IconName::TriangleAlert).text_color(theme.warning);
            status_item("status-rust", icon, t("start-tools-missing"), muted)
                .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)))
                .into_any_element()
        };
        let counts: Vec<String> = counts.into_iter().flatten().collect();
        let text = if counts.is_empty() {
            t("status-no-problems")
        } else {
            counts.join(" · ")
        };
        Some(
            h_flex()
                .h(px(24.))
                .flex_shrink_0()
                .px(px(4.))
                .bg(theme.status_bar)
                .border_t_1()
                .border_color(theme.status_bar_border)
                .text_size(SMALL)
                .text_color(muted)
                .child(
                    status_item(
                        "status-problems",
                        Icon::new(icon).text_color(color),
                        text,
                        muted,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_bottom(problems, true, window, cx);
                    })),
                )
                .child(div().flex_1())
                .child(
                    status_item(
                        "status-logs",
                        Icon::new(IconName::Terminal),
                        t("panel-logs"),
                        muted,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_bottom(logs, true, window, cx);
                    })),
                )
                .child(rust),
        )
    }
}

/// The toolbar above the dock (D-224): the project and its menu, undo and redo, and
/// whether the changes are saved; then the bot's state, Run or Stop, and the Hosting
/// menu; then the marketplace and Settings.
fn toolbar(state: &Entity<AppState>, cx: &mut Context<'_, Workspace>) -> impl IntoElement + use<> {
    let search = search_field(cx);
    let app = state.read(cx);
    let theme = cx.theme();
    let (save, save_color) = match app.save_state() {
        Save::Saved => (t("save-saved"), theme.muted_foreground),
        Save::Pending => (t("save-pending"), theme.muted_foreground),
        Save::Failed => (t("save-failed"), theme.danger),
    };
    let undo = |redo: bool, id: &'static str, icon: IconName, tip: &str| {
        let state = state.clone();
        Button::new(id)
            .ghost()
            .icon(Icon::new(icon))
            .tooltip(t(tip))
            .disabled(!app.can_undo(redo))
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.undo(redo, cx)))
    };
    h_flex()
        .h(px(40.))
        .flex_shrink_0()
        .px(px(8.))
        .gap(px(4.))
        .bg(theme.background)
        .border_b_1()
        .border_color(theme.border)
        .child(project_button(state, cx))
        .child(separator(cx))
        .child(undo(false, "undo", IconName::Undo2, "toolbar-undo"))
        .child(undo(true, "redo", IconName::Redo2, "toolbar-redo"))
        .child(
            div()
                .ml(px(4.))
                .text_size(SMALL)
                .text_color(save_color)
                .child(save),
        )
        .child(search)
        .child(bot_state(app, cx))
        .child(run_button(state, &app.run))
        .child(hosting_button(state))
        .child(separator(cx))
        .child(
            Button::new("toolbar-market")
                .ghost()
                .icon(Icon::new(IconName::Store))
                .tooltip(t("market"))
                .on_click(cx.listener(|this, _, window, cx| this.open_market(window, cx))),
        )
        .child(
            Button::new("toolbar-settings")
                .ghost()
                .icon(Icon::new(IconName::Settings))
                .tooltip(t("settings"))
                .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
        )
}

/// What looks like a field in the middle of the toolbar and opens the search (D-224).
fn search_field(cx: &mut Context<'_, Workspace>) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let text = t("search-placeholder");
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .justify_center()
        .px(px(12.))
        .child(
            Button::new("search")
                .w_full()
                .max_w(px(320.))
                .h(px(26.))
                .px(px(8.))
                .accessibility_label(text.clone())
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(8.))
                        .text_size(SMALL)
                        .text_color(muted)
                        .child(Icon::new(IconName::Search).size(px(14.)))
                        .child(div().flex_1().min_w_0().truncate().child(text))
                        .child(shortcut("k", cx)),
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_search(window, cx))),
        )
}

/// A shortcut of the whole window, as its keys are named on this system.
fn shortcut(key: &str, cx: &App) -> Kbd {
    Kbd::new(Keystroke {
        modifiers: Modifiers::secondary_key(cx),
        key: key.to_owned(),
        key_char: None,
    })
}

/// A toolbar button's icon and name: the large button's own icon is bigger than its text.
fn named(icon: IconName, name: String) -> impl IntoElement {
    h_flex()
        .gap(px(6.))
        .child(Icon::new(icon).size(px(14.)))
        .child(name)
}

/// Shows the bot's settings in Properties (D-217).
fn show_bot(state: &Entity<AppState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.selected_node = None;
        state.bot_selected = true;
        cx.notify();
    });
}

/// The project's name, which opens its menu.
fn project_button(
    state: &Entity<AppState>,
    cx: &Context<'_, Workspace>,
) -> impl IntoElement + use<> {
    let app = state.read(cx);
    let (this, root) = (cx.entity().downgrade(), app.project.root.clone());
    let stopped = matches!(app.run, Run::Stopped);
    Button::new("project")
        .ghost()
        .large()
        .icon(Icon::new(IconName::Bot))
        .label(app.project.manifest.bot.name.clone())
        .font_weight(FontWeight::SEMIBOLD)
        .max_w(px(260.))
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, cx| project_menu(&this, &root, stopped, menu, cx))
}

/// The bot's state as a dot and a word, and whether it is hosted or published. In a
/// narrow window these are cut short before the buttons are.
fn bot_state(app: &AppState, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (dot, text) = match &app.run {
        Run::Stopped => (theme.muted_foreground, t("status-stopped")),
        Run::Busy(text) => (theme.primary, text.clone()),
        Run::Running(_) => (theme.success, t("status-running")),
    };
    h_flex()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .mr(px(8.))
        .gap(px(12.))
        .text_size(SMALL)
        .text_color(theme.muted_foreground)
        .child(
            h_flex()
                .gap(px(6.))
                .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(dot))
                .child(text),
        )
        .children(app.hosted.label())
        .children(app.published.label())
}

/// Run, or Stop while the bot runs (D-071).
fn run_button(state: &Entity<AppState>, run: &Run) -> Button {
    let state = state.clone();
    match run {
        Run::Stopped => Button::new("run")
            .primary()
            .large()
            .accessibility_label(t("run"))
            .child(named(IconName::Play, t("run")))
            .on_click(move |_, window, cx| crate::run::start(state.clone(), window, cx)),
        // Checking, building, starting or stopping: nothing to press until it ends.
        Run::Busy(_) => Button::new("run")
            .primary()
            .large()
            .loading(true)
            .disabled(true)
            .label(t("run")),
        Run::Running(_) => Button::new("stop")
            .danger()
            .large()
            .accessibility_label(t("stop"))
            .child(named(IconName::Square, t("stop")))
            .on_click(move |_, _, cx| crate::run::stop(&state, cx)),
    }
}

/// The button of the Hosting menu (D-224).
fn hosting_button(state: &Entity<AppState>) -> impl IntoElement + use<> {
    let state = state.clone();
    Button::new("hosting")
        .outline()
        .large()
        .accessibility_label(t("hosting"))
        .child(named(IconName::Server, t("hosting")))
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, cx| hosting_menu(&state, menu, cx))
        .anchor(Anchor::TopRight)
}

/// A button of the status bar, nearly as tall as the bar.
fn status_item(id: &'static str, icon: Icon, text: String, color: Hsla) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .h(px(22.))
        .px(px(6.))
        .child(
            h_flex()
                .gap(px(5.))
                .text_size(SMALL)
                .text_color(color)
                .child(icon)
                .child(text),
        )
}

/// A thin line between groups of the toolbar.
fn separator(cx: &App) -> impl IntoElement + use<> {
    div().w(px(1.)).h(px(20.)).mx(px(4.)).bg(cx.theme().border)
}

/// The project's menu (D-224): open another project, or close this one. Each waits while
/// the bot runs or builds, since that belongs to this project.
fn project_menu(
    this: &WeakEntity<Workspace>,
    root: &Path,
    stopped: bool,
    menu: PopupMenu,
    cx: &App,
) -> PopupMenu {
    let open = this.clone();
    let root = crate::settings::folder_name(root);
    let mut menu = menu.item(
        PopupMenuItem::new(t("open-project"))
            .disabled(!stopped)
            .on_click(move |_, window, cx| {
                let _ = open.update(cx, |_, cx| Workspace::pick_folder(window, cx));
            }),
    );
    let recent: Vec<PathBuf> = crate::settings::get(cx)
        .recent
        .iter()
        .map(PathBuf::from)
        .filter(|folder| *folder != root && folder.is_dir())
        .collect();
    if !recent.is_empty() {
        menu = menu.separator().label(t("welcome-recent"));
    }
    let muted = cx.theme().muted_foreground;
    for folder in recent {
        let (name, path) = start::folder_label(&folder);
        let this = this.clone();
        let item = PopupMenuItem::element(move |_, _| {
            h_flex()
                .gap(px(12.))
                .child(name.clone())
                .child(div().text_size(SMALL).text_color(muted).child(path.clone()))
        })
        .disabled(!stopped)
        .on_click(move |_, window, cx| {
            let _ = this.update(cx, |this, cx| this.open_project(&folder, window, cx));
        });
        menu = menu.item(item);
    }
    let close = this.clone();
    menu.separator().item(
        PopupMenuItem::new(t("close-project"))
            .disabled(!stopped)
            .on_click(move |_, window, cx| {
                let _ = close.update(cx, |this, cx| this.close_project(window, cx));
            }),
    )
}

/// What the Hosting menu offers (D-224).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hosting {
    Export,
    Host,
    Publish,
}

impl Hosting {
    fn start(self, state: Entity<AppState>, window: &mut Window, cx: &mut App) {
        match self {
            Self::Export => crate::export::start(state, window, cx),
            Self::Host => crate::host::host(state, window, cx),
            Self::Publish => crate::publish::publish(state, window, cx),
        }
    }
}

/// Export always, hosting on this PC while the bot is not hosted, and Cloud while signed
/// in and not published, as the toolbar offered them before (D-217).
fn hosting_actions(app: &AppState) -> Vec<Hosting> {
    let mut actions = vec![Hosting::Export];
    if crate::host::AVAILABLE && app.hosted.state == Some(rustbot_runner::service::State::Missing) {
        actions.push(Hosting::Host);
    }
    if app.published.signed_in() && app.published.bot.is_none() {
        actions.push(Hosting::Publish);
    }
    actions
}

/// The Hosting menu, and the bot settings that hold the rest. Each action builds the bot,
/// so it waits while the bot runs or builds (D-137).
fn hosting_menu(state: &Entity<AppState>, mut menu: PopupMenu, cx: &App) -> PopupMenu {
    let app = state.read(cx);
    let stopped = matches!(app.run, Run::Stopped);
    for action in hosting_actions(app) {
        let key = match action {
            Hosting::Export => "hosting-export",
            Hosting::Host => "hosting-host",
            Hosting::Publish => "hosting-publish",
        };
        let state = state.clone();
        let item = PopupMenuItem::new(t(key))
            .disabled(!stopped)
            .on_click(move |_, window, cx| action.start(state.clone(), window, cx));
        menu = menu.item(item);
    }
    let state = state.clone();
    menu.separator()
        .item(PopupMenuItem::new(t("bot-settings")).on_click(move |_, _, cx| show_bot(&state, cx)))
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

    /// The status bar's button closes the bottom panel only when its tab is in front: a
    /// tab behind another is brought forward.
    #[gpui_kit::test]
    fn the_status_bar_brings_its_tab_forward(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::component::dock::DockPlacement;
        use gpui_kit::test::TestWindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        let click = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click("status-logs", cx);
            });
            cx.run_until_parked();
        };
        click(cx);
        // The user picks the other tab in the panel itself.
        workspace.update_in(cx, |workspace, window, cx| {
            let problems = workspace.bottom.as_ref().unwrap().problems;
            let (_, dock) = workspace.open.as_ref().unwrap();
            dock.update(cx, |dock, cx| dock.select_panel(problems, window, cx));
        });
        click(cx);
        let shows_logs = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let workspace = workspace.read(cx);
                let (_, dock) = workspace.open.as_ref().unwrap();
                let dock = dock.read(cx);
                dock.is_dock_open(DockPlacement::Bottom)
                    && super::shows(dock, workspace.bottom.as_ref().unwrap().logs)
            })
        };
        assert!(shows_logs(cx));
        click(cx);
        assert!(!shows_logs(cx));
    }

    /// A project whose changes cannot be saved is left only when the user agrees to lose
    /// them, and a folder that is not a project leaves the open one with an error in Logs.
    #[gpui_kit::test]
    fn unsaved_changes_are_not_lost_when_leaving(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (root, other) = (dir.path().join("bot"), dir.path().join("other"));
        super::new_project(&root).unwrap();
        super::new_project(&other).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        let open = |cx: &mut gpui_kit::VisualTestContext, folder: &std::path::Path| {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.open_project(folder, window, cx);
            });
            cx.run_until_parked();
        };
        let state = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| workspace.read(cx).open.as_ref().unwrap().0.clone())
        };
        let opened = |cx: &mut gpui_kit::VisualTestContext| {
            let state = state(cx);
            cx.read(|cx| state.read(cx).project.root.clone())
        };

        open(cx, dir.path());
        assert_eq!(opened(cx), root);
        let first = state(cx);
        cx.read(|cx| {
            let logs = &first.read(cx).logs;
            assert_eq!(logs.last().unwrap().level, crate::state::Level::Error);
        });

        // An edit the disk refuses: the folder of the commands is a file now.
        let commands = root.join("graphs").join("commands");
        std::fs::remove_dir_all(&commands).unwrap();
        std::fs::write(&commands, "").unwrap();
        first.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| {
                file.layout.nodes.clear();
            });
        });
        open(cx, &other);
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer(&crate::i18n::t("cancel"));
        cx.run_until_parked();
        assert_eq!(opened(cx), root);
        open(cx, &other);
        cx.simulate_prompt_answer(&crate::i18n::t("leave-yes"));
        cx.run_until_parked();
        assert_eq!(opened(cx), other);
    }

    /// Opening the project that is open keeps what was just changed in it.
    #[gpui_kit::test]
    fn a_change_is_saved_before_the_project_opens_again(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        super::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(Some(root.clone()), window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.choosing = true;
            let (state, _) = workspace.open.clone().unwrap();
            state.update(cx, |state, cx| {
                state.edit(true, cx, |file, _| {
                    for place in file.layout.nodes.values_mut() {
                        *place = [1234.0, 0.0];
                    }
                });
            });
            workspace.open_project(&root, window, cx);
            assert!(!workspace.choosing);
            let (state, _) = workspace.open.as_ref().unwrap();
            let places = &state.read(cx).project.graphs[0].layout.nodes;
            assert!(places.values().all(|place| place[0] > 1233.0));
        });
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
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("recent", 0usize), cx);
        });
        cx.read(|cx| assert!(workspace.read(cx).open.is_some()));
    }

    /// Settings open over the welcome screen, and as a tab once a project is open (D-130).
    #[gpui_kit::test]
    fn settings_open_from_the_welcome_screen_and_the_toolbar(cx: &mut gpui_kit::TestAppContext) {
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
            window.click("toolbar-settings", cx);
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
        // The Hosting menu offers publishing (D-224).
        let offers_publishing = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let (state, _) = workspace.read(cx).open.as_ref().unwrap();
                super::hosting_actions(state.read(cx)).contains(&super::Hosting::Publish)
            })
        };
        assert!(!offers_publishing(cx));

        let mut signed_out = Published::default();
        signed_out.address = Some("https://cloud.example.com".to_owned());
        set(signed_out, cx);
        assert!(shown("cloud-sign-in", cx));

        set(
            Published::signed_in_for_test("https://cloud.example.com", "Alice"),
            cx,
        );
        assert!(shown("cloud-publish", cx));
        assert!(offers_publishing(cx));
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
        assert!(!offers_publishing(cx));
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
