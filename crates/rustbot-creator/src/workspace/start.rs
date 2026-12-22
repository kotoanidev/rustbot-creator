//! The start page, before a project is open (D-222): what can be done on the left, and on
//! the right the recent projects and the templates, or Settings or the marketplace.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, px, relative, rems,
};
use rustbot_core::GraphKind;

use super::{Over, Workspace, shortcut};
use crate::i18n::{t, t_count, t_with};
use crate::templates::TemplateFile;
use crate::ui::{SMALL, heading, list, page};

const RAIL: f32 = 240.;
const CARD: f32 = 200.;

/// What the start page shows, read in the background: a folder may be on a slow disk.
pub(super) struct Start {
    recent: Vec<Recent>,
    /// The downloaded templates, shown after the built-in ones (D-201).
    pub(super) downloaded: Vec<TemplateFile>,
    /// Whether gcc and the private Rust are there.
    tools: bool,
}

/// A project opened before (D-217).
#[derive(Debug)]
struct Recent {
    root: PathBuf,
    commands: usize,
    events: usize,
    changed: Option<SystemTime>,
}

impl Start {
    /// The folders of the recent projects.
    pub(super) fn roots(&self) -> impl Iterator<Item = &Path> {
        self.recent.iter().map(|project| project.root.as_path())
    }

    /// A folder that is gone is left out, though kept in the settings: it may be on a
    /// disk not plugged in.
    fn read(roots: Vec<PathBuf>) -> Self {
        Self {
            recent: roots
                .into_iter()
                .filter(|root| root.is_dir())
                .map(Recent::read)
                .collect(),
            downloaded: crate::templates::downloaded(),
            tools: rustbot_toolchain::c_compiler().is_some()
                && rustbot_toolchain::Toolchain::locate().is_ok_and(|rust| rust.is_installed()),
        }
    }
}

impl Recent {
    fn read(root: PathBuf) -> Self {
        let changed = |path: &Path| {
            std::fs::metadata(path)
                .and_then(|file| file.modified())
                .ok()
        };
        let mut newest = changed(&root.join("project.toml"));
        let mut count = |kind: GraphKind| {
            let entries = std::fs::read_dir(root.join("graphs").join(kind.dir()));
            let graphs = entries
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    name.ends_with(".json") && !name.ends_with(".layout.json")
                });
            graphs
                .inspect(|path| newest = newest.max(changed(path)))
                .count()
        };
        let (commands, events) = (count(GraphKind::Command), count(GraphKind::Event));
        Self {
            root,
            commands,
            events,
            changed: newest,
        }
    }

    /// "4 commands, 1 event".
    fn counts(&self) -> String {
        [
            ("start-commands", self.commands),
            ("start-events", self.events),
        ]
        .into_iter()
        .filter(|&(_, count)| count > 0)
        .map(|(id, count)| t_count(id, count))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

/// How long ago, roughly: the app has no calendar, only the time passed.
fn ago(passed: Duration) -> String {
    const DAY: u64 = 24 * 60 * 60;
    let seconds = passed.as_secs();
    let (id, count) = match seconds {
        0..60 => return t("ago-now"),
        60..3600 => ("ago-minutes", seconds / 60),
        3600..DAY => ("ago-hours", seconds / 3600),
        DAY..2_592_000 => ("ago-days", seconds / DAY),
        2_592_000..31_536_000 => ("ago-months", seconds / 2_592_000),
        _ => return t("ago-years"),
    };
    t_count(id, usize::try_from(count).unwrap_or(0))
}

/// A folder's name and its path, with the home folder as `~`.
pub(super) fn folder_label(folder: &Path) -> (String, String) {
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let path = folder.strip_prefix(crate::settings::home()).map_or_else(
        |_| folder.display().to_string(),
        |inside| Path::new("~").join(inside).display().to_string(),
    );
    (name, path)
}

impl Workspace {
    /// Reads what the start page shows.
    pub(super) fn refresh_start(cx: &mut Context<'_, Self>) {
        let recent = &crate::settings::get(cx).recent;
        let roots = recent.iter().map(PathBuf::from).collect();
        cx.spawn(async move |this, cx| {
            let start = cx.background_spawn(async move { Start::read(roots) }).await;
            let _ = this.update(cx, |this, cx| {
                this.start = Some(start);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn start_page(
        &self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let rail = self.rail(cx);
        let over: Option<gpui_kit::AnyView> = match self.over_welcome {
            Some(Over::Settings) => self.settings.clone().map(Into::into),
            Some(Over::Market) => self.market.clone().map(Into::into),
            None => None,
        };
        let page = match over {
            Some(panel) => div().size_full().child(panel).into_any_element(),
            None => self.projects(window, cx),
        };
        let theme = cx.theme();
        h_flex()
            .size_full()
            .items_start()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(rail)
            .child(div().flex_1().min_w_0().h_full().child(page))
    }

    /// The left side: the app, its actions and pages, and whether bots can be built.
    fn rail(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let version = [("version", env!("CARGO_PKG_VERSION"))];
        let brand = h_flex()
            .gap(px(10.))
            .px(px(8.))
            .child(
                Icon::new(IconName::Bot)
                    .size(px(22.))
                    .text_color(theme.primary),
            )
            .child(
                v_flex()
                    .child(
                        div()
                            .text_size(rems(15. / 13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("RustBot Creator"),
                    )
                    .child(
                        div()
                            .text_size(SMALL)
                            .text_color(muted)
                            .child(t_with("start-version", &version)),
                    ),
            );
        let home = self.over_welcome.is_none() && !self.choosing;
        let actions = v_flex()
            .mt(px(24.))
            .gap(px(2.))
            .child(
                rail_button("new-project", IconName::Plus, t("new-project"))
                    .primary()
                    .mb(px(8.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.choose_template(cx);
                    })),
            )
            .child(
                rail_button("open-project", IconName::FolderOpen, t("open-project"))
                    .child(shortcut("o", cx))
                    .ghost()
                    .on_click(cx.listener(|_, _, window, cx| Self::pick_folder(window, cx))),
            )
            .child(
                rail_button("search", IconName::Search, t("search"))
                    .child(shortcut("k", cx))
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_search(window, cx))),
            )
            .child(
                rail_button("open-start", IconName::Bot, t("start-projects"))
                    .ghost()
                    .mt(px(12.))
                    .selected(home)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.choosing = false;
                        this.over_welcome = None;
                        Self::refresh_start(cx);
                        cx.notify();
                    })),
            )
            .child(
                rail_button("open-market", IconName::Store, t("market"))
                    .ghost()
                    .selected(self.over_welcome == Some(Over::Market))
                    .on_click(cx.listener(|this, _, window, cx| this.open_market(window, cx))),
            )
            .child(
                rail_button("open-settings", IconName::Settings, t("settings"))
                    .child(shortcut(",", cx))
                    .ghost()
                    .selected(self.over_welcome == Some(Over::Settings))
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
            );
        let tools = self.tools(cx);
        let theme = cx.theme();
        v_flex()
            .w(px(RAIL))
            .h_full()
            .flex_shrink_0()
            .px(px(12.))
            .pt(px(20.))
            .pb(px(12.))
            .border_r_1()
            .border_color(theme.border)
            .child(brand)
            .child(actions)
            .child(div().flex_1())
            .children(tools)
    }

    /// Whether bots can be built. When not, a click leads to installing what is missing.
    fn tools(&self, cx: &mut Context<'_, Self>) -> Option<impl IntoElement + use<>> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        self.start.as_ref().map(|start| {
            let ready = start.tools;
            let (icon, color, text) = if ready {
                let version = [("version", rustbot_core::RUST_VERSION)];
                let text = t_with("start-tools-ready", &version);
                (IconName::CircleCheck, theme.success, text)
            } else {
                let text = t("start-tools-missing");
                (IconName::TriangleAlert, theme.warning, text)
            };
            let icon = Icon::new(icon).text_color(color);
            h_flex().child(
                super::status_item("start-tools", icon, text, muted).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if ready {
                            this.open_settings(window, cx);
                        } else {
                            this.open_wizard(window, cx);
                            if let Some(wizard) = &this.wizard {
                                wizard.update(cx, |wizard, _| wizard.show_toolchain());
                            }
                        }
                    },
                )),
            )
        })
    }

    /// The recent projects and the templates, or after "New project" only the templates.
    fn projects(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let recent = self
            .start
            .as_ref()
            .filter(|start| !self.choosing && !start.recent.is_empty())
            .map(|start| Self::recent(&start.recent, cx));
        let width = window.viewport_size().width - px(RAIL + 80.);
        // How many cards fit in a row.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 4
        let columns = (width / px(CARD + 10.)).floor().clamp(1., 4.) as u16;
        let templates = self.templates(columns, cx);
        let theme = cx.theme();
        let content = v_flex()
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(theme.danger).child(error)),
            )
            .children(recent)
            .child(templates);
        page("start-scroll", content, cx).into_any_element()
    }

    /// The projects opened last, each opened with a click (D-217).
    fn recent(recent: &[Recent], cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let rows: Vec<_> = recent
            .iter()
            .enumerate()
            .map(|(ix, project)| recent_row(ix, project, cx))
            .collect();
        v_flex()
            .gap(px(10.))
            .child(heading(t("welcome-recent")))
            .child(list(rows, cx))
    }

    /// "New project": the templates alone (D-115).
    pub(super) fn choose_template(&mut self, cx: &mut Context<'_, Self>) {
        self.choosing = true;
        self.over_welcome = None;
        self.error = None;
        Self::refresh_start(cx);
        cx.notify();
    }

    /// Each template's icon, name and description: the built-in ones, then the downloaded.
    pub(super) fn template_cards(&self) -> Vec<(IconName, String, String)> {
        let built_in = crate::templates::TEMPLATES.iter().map(|template| {
            (
                template_icon(template.id),
                t(&format!("template-{}", template.id)),
                t(&format!("template-{}-about", template.id)),
            )
        });
        let downloaded = self.start.iter().flat_map(|start| &start.downloaded);
        let downloaded = downloaded.map(|file| (IconName::Package, file.title(), file.about()));
        built_in.chain(downloaded).collect()
    }

    /// The templates as cards (D-115), each opening the folder dialog.
    fn templates(&self, columns: u16, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let cards: Vec<_> = self
            .template_cards()
            .into_iter()
            .enumerate()
            .map(|(ix, (icon, name, about))| {
                card(ix, icon, name, about, cx).on_click(cx.listener(move |_, _, window, cx| {
                    Workspace::pick_new_folder(ix, window, cx);
                }))
            })
            .collect();
        let header = h_flex()
            .h(px(28.))
            .gap(px(8.))
            .children(self.choosing.then(|| {
                Button::new("templates-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .tooltip(t("back"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.choosing = false;
                        cx.notify();
                    }))
            }))
            .child(heading(t(if self.choosing {
                "choose-template"
            } else {
                "start-templates"
            })))
            .child(div().flex_1())
            .child(
                Button::new("start-market")
                    .ghost()
                    .xsmall()
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .text_size(SMALL)
                            .text_color(muted)
                            .child(t("start-more-templates"))
                            .child(Icon::new(IconName::ArrowRight).xsmall()),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_market(window, cx))),
            );
        v_flex()
            .gap(px(10.))
            .child(header)
            .child(div().grid().grid_cols(columns).gap(px(10.)).children(cards))
            .child(
                div()
                    .text_size(SMALL)
                    .text_color(muted)
                    .child(t("template-fill-hint")),
            )
    }
}

/// A row of the left side: an icon and a name, from the left edge.
fn rail_button(id: &'static str, icon: IconName, text: String) -> Button {
    Button::new(id)
        .w_full()
        .h(px(32.))
        .px(px(10.))
        .accessibility_label(text.clone())
        .child(
            h_flex()
                .flex_1()
                .gap(px(10.))
                .text_size(rems(1.))
                .child(Icon::new(icon).size(px(16.)))
                .child(text),
        )
}

/// A recent project: its name and folder, what it has, and when it was last changed. The
/// × that takes it off the list shows under the pointer.
fn recent_row(ix: usize, project: &Recent, cx: &mut Context<'_, Workspace>) -> gpui_kit::Div {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let (name, path) = folder_label(&project.root);
    let passed = project
        .changed
        .and_then(|time| SystemTime::now().duration_since(time).ok());
    let group = SharedString::from(format!("recent-{ix}"));
    let text = |text: String| div().text_size(SMALL).text_color(muted).child(text);
    let (open, forget) = (project.root.clone(), project.root.clone());
    let row = Button::new(("recent", ix))
        .ghost()
        .rounded(ButtonRounded::None)
        .w_full()
        .h(px(52.))
        .px(px(14.))
        .accessibility_label(name.clone())
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(12.))
                .text_size(rems(1.))
                .child(Icon::new(IconName::Bot).size(px(18.)).text_color(muted))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(text(path).truncate()),
                )
                .child(text(project.counts()))
                .child(text(passed.map_or_default(ago)).w(px(96.)).text_right())
                .child(div().w(px(20.))),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_project(&open, window, cx);
        }));
    let remove = Button::new(("recent-remove", ix))
        .ghost()
        .xsmall()
        .icon(IconName::Close)
        .tooltip(t("recent-remove"))
        .on_click(cx.listener(move |this, _, _, cx| {
            crate::settings::change(cx, |settings| {
                settings.recent.retain(|other| Path::new(other) != forget);
            });
            if let Some(start) = &mut this.start {
                start.recent.retain(|other| other.root != forget);
            }
            cx.notify();
        }));
    div().relative().group(group.clone()).child(row).child(
        div()
            .absolute()
            .right(px(12.))
            .top(px(16.))
            .invisible()
            .group_hover(group, gpui_kit::Styled::visible)
            .child(crate::ui::on_row(remove)),
    )
}

/// A template's card: what it is, and what the bot does.
fn card(ix: usize, icon: IconName, name: String, about: String, cx: &App) -> Button {
    let theme = cx.theme();
    Button::new(("template", ix))
        .outline()
        .h_auto()
        .rounded(ButtonRounded::Size(px(8.)))
        .px(px(14.))
        .py(px(12.))
        .bg(theme.background)
        .border_color(theme.border)
        .accessibility_label(name.clone())
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .gap(px(6.))
                .whitespace_normal()
                .child(
                    h_flex()
                        .items_start()
                        .gap(px(8.))
                        .text_size(rems(1.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(
                            Icon::new(icon)
                                .size(px(16.))
                                .text_color(theme.muted_foreground),
                        )
                        .child(div().flex_1().min_w_0().child(name)),
                )
                .child(
                    crate::emoji::text(about)
                        .text_size(SMALL)
                        .line_height(relative(1.4))
                        .text_color(theme.muted_foreground),
                ),
        )
}

fn template_icon(id: &str) -> IconName {
    match id {
        "empty" => IconName::File,
        "moderation" => IconName::Shield,
        "welcome" => IconName::DoorOpen,
        "roles" => IconName::ListChecks,
        "report" => IconName::ClipboardList,
        "levels" => IconName::Trophy,
        _ => IconName::Package,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Recent, ago};

    /// A row counts the graphs, not their layouts, and a folder that is not a project has
    /// none.
    #[test]
    fn a_recent_project_tells_what_it_has() {
        let dir = tempfile::tempdir().unwrap();
        let levels = crate::templates::TEMPLATES
            .iter()
            .find(|template| template.id == "levels")
            .unwrap();
        let root = dir.path().join("levels");
        crate::templates::create(&root, levels).unwrap();
        let project = Recent::read(root);
        assert_eq!((project.commands, project.events), (2, 1));
        assert!(project.changed.is_some());

        let other = Recent::read(dir.path().to_owned());
        assert_eq!((other.commands, other.events), (0, 0));
        assert_eq!(other.counts(), "");
    }

    /// "×" takes a project off the list, and does not open it.
    #[gpui_kit::test]
    fn a_recent_project_is_removed_from_the_list(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("bot");
        crate::workspace::new_project(&root).unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            let settings = crate::settings::Settings {
                recent: vec![root.to_str().unwrap().to_owned()],
                first_run_done: true,
                ..Default::default()
            };
            crate::settings::keep_nowhere(settings, cx);
        });
        let (workspace, cx) =
            cx.add_window_view(|window, cx| super::Workspace::new(None, window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            // The button shows while the pointer is on the row.
            window.hover(("recent", 0usize), cx);
            window.render_frame(cx);
            window.click(("recent-remove", 0usize), cx);
        });
        cx.run_until_parked();
        cx.read(|cx| {
            assert_eq!(crate::settings::get(cx).recent, [""; 0]);
            assert!(workspace.read(cx).open.is_none());
        });
    }

    #[test]
    fn the_time_since_a_change_is_rounded_down() {
        let hours = |hours: u64| ago(Duration::from_secs(hours * 3600));
        assert_eq!(hours(0), crate::i18n::t("ago-now"));
        assert_eq!(hours(47), hours(24));
        assert_ne!(hours(48), hours(47));
        assert_eq!(hours(24 * 400), crate::i18n::t("ago-years"));
    }
}
