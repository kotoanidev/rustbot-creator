//! The "Marketplace" tab (D-202): the reviewed index of plugins, templates and themes,
//! fetched when the tab opens or on "Refresh" (D-200), with Install, Update and Remove.

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, Entity, FocusHandle, FontWeight, IntoElement,
    ParentElement as _, PromptLevel, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};

use crate::i18n::{t, t_with};
use crate::market::{Folders, Item, Kind, Status};
use crate::ui::{SMALL, heading, hint, list, page};

/// Where the panel gets files: the network, or a stand-in in tests.
type Source = Arc<crate::market::Fetch>;

enum Index {
    Loading,
    Ready(Vec<Item>),
    Failed(String),
}

pub(crate) struct MarketPanel {
    focus: FocusHandle,
    source: Source,
    folders: Option<Folders>,
    index: Index,
    /// Only items of this kind, or all.
    filter: Option<Kind>,
    search: Entity<InputState>,
    /// Each item's status, worked out when something changes rather than every frame.
    statuses: BTreeMap<(Kind, String), Status>,
    /// The item being installed or removed.
    busy: Option<(Kind, String)>,
    /// What the last Install or Remove did.
    message: Option<String>,
    _changes: Vec<Subscription>,
}

impl MarketPanel {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let source: Source = Arc::new(crate::market::get);
        Self::with(source, Folders::app(), window, cx)
    }

    pub(crate) fn with(
        source: Source,
        folders: Option<Folders>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("market-search")));
        let changes = vec![
            cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            crate::plugins::observe(cx, Self::update_statuses),
        ];
        let mut this = Self {
            focus: cx.focus_handle(),
            source,
            folders,
            index: Index::Loading,
            filter: None,
            search,
            statuses: BTreeMap::new(),
            busy: None,
            message: None,
            _changes: changes,
        };
        this.refresh(cx);
        this
    }

    /// Fetches the index again.
    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        self.index = Index::Loading;
        let source = self.source.clone();
        let task = cx
            .background_executor()
            .spawn(async move { crate::market::fetch_index(&*source) });
        cx.spawn(async move |this, cx| {
            let index = task.await;
            let _ = this.update(cx, |this, cx| {
                this.index = match index {
                    Ok(items) => Index::Ready(items),
                    Err(e) => Index::Failed(e),
                };
                this.update_statuses(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn update_statuses(&mut self, cx: &mut Context<'_, Self>) {
        let Index::Ready(items) = &self.index else {
            return;
        };
        let installed = self
            .folders
            .as_ref()
            .map_or_else(Vec::new, Folders::installed);
        let plugins = crate::plugins::current(cx);
        self.statuses = items
            .iter()
            .map(|item| {
                let present = match item.kind {
                    Kind::Plugin => plugins.get(&item.id).is_some(),
                    kind => self
                        .folders
                        .as_ref()
                        .and_then(|f| f.file(kind, &item.id))
                        .is_some_and(|path| path.exists()),
                };
                let status = crate::market::status(item, &installed, present);
                ((item.kind, item.id.clone()), status)
            })
            .collect();
        cx.notify();
    }

    /// Downloads `item`, checks it is the reviewed file, and installs it; a plugin only
    /// once the user agrees, after the same warning as "Install from file…".
    fn install(&mut self, item: Item, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(folders) = self.folders.clone() else {
            self.message = Some(t("plugin-no-folder"));
            return;
        };
        self.busy = Some((item.kind, item.id.clone()));
        self.message = None;
        cx.notify();
        let source = self.source.clone();
        let plugins = crate::plugins::current(cx);
        cx.spawn_in(window, async move |this, cx| {
            let fetched = item.clone();
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let bytes = crate::market::download(&fetched, &*source)?;
                    if fetched.kind != Kind::Plugin {
                        return Ok((bytes, None));
                    }
                    let plugin = crate::plugins::inspect_bytes(&plugins, &bytes)?;
                    if plugin.id != fetched.id {
                        return Err(t("market-other-id"));
                    }
                    Ok((bytes, Some(plugin)))
                })
                .await;
            let done = match loaded {
                Err(e) => Err(e),
                Ok((bytes, None)) => folders.install_file(&item, &bytes).map(|()| true),
                Ok((bytes, Some(plugin))) => {
                    let Ok(answer) = cx.update(|window, cx| {
                        let now = crate::plugins::current(cx);
                        let (yes, cancel) = (t("plugin-install"), t("cancel"));
                        window.prompt(
                            PromptLevel::Warning,
                            &super::settings::install_title(&now, &plugin),
                            Some(&super::settings::install_detail(&plugin)),
                            &[yes.as_str(), cancel.as_str()],
                            cx,
                        )
                    }) else {
                        return;
                    };
                    if answer.await == Ok(0) {
                        cx.update(|_, cx| crate::plugins::install(&bytes, plugin, cx))
                            .unwrap_or_else(|e| Err(e.to_string()))
                            .and_then(|()| folders.remember(&item))
                            .map(|()| true)
                    } else {
                        Ok(false)
                    }
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                this.message = match done {
                    Ok(true) => installed_message(&item),
                    Ok(false) => None,
                    Err(e) => Some(t_with(
                        "market-not-installed",
                        &[("name", &item.name), ("error", &e)],
                    )),
                };
                this.update_statuses(cx);
            });
        })
        .detach();
    }

    fn remove(&mut self, item: &Item, cx: &mut Context<'_, Self>) {
        let Some(folders) = &self.folders else { return };
        // Only what the marketplace installed: never the user's own file of that id.
        if !folders
            .installed()
            .iter()
            .any(|i| i.kind == item.kind && i.id == item.id)
        {
            return;
        }
        let removed = match item.kind {
            Kind::Plugin => crate::plugins::remove(&item.id, cx)
                .and_then(|()| folders.forget(Kind::Plugin, &item.id)),
            kind => folders.remove_file(kind, &item.id),
        };
        self.message = removed
            .err()
            .map(|e| t_with("market-not-removed", &[("name", &item.name), ("error", &e)]));
        self.update_statuses(cx);
    }

    fn shown(&self, cx: &gpui_kit::App) -> Vec<(usize, Item)> {
        let Index::Ready(items) = &self.index else {
            return Vec::new();
        };
        let search = self.search.read(cx).value().to_lowercase();
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.filter.is_none_or(|kind| item.kind == kind))
            .filter(|(_, item)| {
                search.is_empty()
                    || [&item.name, &item.author, &item.id]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&search))
                    || item.about().to_lowercase().contains(&search)
            })
            .map(|(ix, item)| (ix, item.clone()))
            .collect()
    }

    fn row(&self, ix: usize, item: &Item, cx: &mut Context<'_, Self>) -> Div {
        let status = self
            .statuses
            .get(&(item.kind, item.id.clone()))
            .copied()
            .unwrap_or(Status::NotInstalled);
        let busy = self.busy.is_some();
        let working = self
            .busy
            .as_ref()
            .is_some_and(|(kind, id)| *kind == item.kind && *id == item.id);
        let kind = t(match item.kind {
            Kind::Plugin => "market-kind-plugin",
            Kind::Template => "market-kind-template",
            Kind::Theme => "market-kind-theme",
        });
        let mut actions = h_flex().gap(px(8.));
        if working {
            actions = actions.child(t("market-working"));
        } else {
            if matches!(status, Status::Installed | Status::Theirs) {
                let text = t(if status == Status::Theirs {
                    "market-theirs"
                } else {
                    "market-installed"
                });
                actions = actions.child(hint(text, cx));
            }
            if matches!(status, Status::Installed | Status::Update) {
                let item = item.clone();
                actions = actions.child(
                    Button::new(("market-remove", ix))
                        .ghost()
                        .small()
                        .label(t("market-remove"))
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.remove(&item, cx))),
                );
            }
            if matches!(status, Status::NotInstalled | Status::Update) {
                let item = item.clone();
                let button = Button::new(("market-install", ix)).small().disabled(busy);
                // An update is the one to notice in a list of things to install.
                let button = if status == Status::Update {
                    button.primary().label(t("market-update"))
                } else {
                    button.label(t("market-install"))
                };
                actions =
                    actions.child(button.on_click(cx.listener(move |this, _, window, cx| {
                        this.install(item.clone(), window, cx);
                    })));
            }
        }
        let theme = cx.theme();
        let icon = match item.kind {
            Kind::Plugin => IconName::Package,
            Kind::Template => IconName::LayoutTemplate,
            Kind::Theme => IconName::Palette,
        };
        let icon = div()
            .size(px(36.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .bg(theme.secondary)
            .child(
                Icon::new(icon)
                    .size(px(18.))
                    .text_color(theme.muted_foreground),
            );
        let by = t_with(
            "market-by",
            &[("version", &item.version), ("author", &item.author)],
        );
        let name = h_flex()
            .gap(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(item.name.clone()),
            )
            .child(hint(format!("{kind} · {by}"), cx));
        h_flex()
            .gap(px(14.))
            .px(px(14.))
            .py(px(10.))
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(name)
                    .child(div().text_size(SMALL).child(item.about().to_owned())),
            )
            .child(actions)
    }
}

/// Where an installed item now shows.
fn installed_message(item: &Item) -> Option<String> {
    let id = match item.kind {
        Kind::Plugin => return None,
        Kind::Template => "market-template-installed",
        Kind::Theme => "market-theme-installed",
    };
    Some(t_with(id, &[("name", &item.name)]))
}

impl Render for MarketPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let shown = self.shown(cx);
        let rows: Vec<_> = shown
            .into_iter()
            .map(|(ix, item)| self.row(ix, &item, cx))
            .collect();
        let filter_button = |id: &'static str, kind: Option<Kind>| {
            Button::new(id)
                .ghost()
                .small()
                .label(t(id))
                .selected(self.filter == kind)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filter = kind;
                    cx.notify();
                }))
        };
        let filters = h_flex()
            .gap(px(4.))
            .child(filter_button("market-all", None))
            .child(filter_button("market-plugins", Some(Kind::Plugin)))
            .child(filter_button("market-templates", Some(Kind::Template)))
            .child(filter_button("market-themes", Some(Kind::Theme)));
        let refresh = |id: &'static str| {
            Button::new(id)
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
        };
        let note = |icon: AnyElement, text: String| {
            v_flex()
                .items_center()
                .gap(px(12.))
                .py(px(48.))
                .child(icon)
                .child(hint(text, cx))
        };
        let icon = |icon: IconName| {
            Icon::new(icon)
                .size(px(22.))
                .text_color(cx.theme().muted_foreground)
                .into_any_element()
        };
        let body = match &self.index {
            Index::Loading => note(Spinner::new().into_any_element(), t("market-loading")),
            Index::Failed(e) => note(
                icon(IconName::TriangleAlert),
                t_with("market-failed", &[("error", e)]),
            )
            .child(refresh("market-retry").label(t("market-refresh"))),
            Index::Ready(_) if rows.is_empty() => note(icon(IconName::Search), t("market-empty")),
            Index::Ready(_) => list(rows, cx),
        };
        let search = Input::new(&self.search)
            .small()
            .prefix(Icon::new(IconName::Search).small());
        let header = v_flex()
            .gap(px(2.))
            .child(
                h_flex()
                    .justify_between()
                    .child(heading(t("market")))
                    .child(
                        refresh("market-refresh")
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .tooltip(t("market-refresh")),
                    ),
            )
            .child(hint(t("market-about"), cx));
        let content = v_flex().child(
            v_flex()
                .gap(px(14.))
                .child(header)
                .child(
                    h_flex()
                        .justify_between()
                        .child(filters)
                        .child(div().w(px(240.)).child(search)),
                )
                .children(self.message.clone().map(|message| hint(message, cx)))
                .child(body),
        );
        page("market", content, cx)
    }
}

impl gpui_kit::component::dock::BasePanel for MarketPanel {
    fn panel_name(&self) -> &'static str {
        "market"
    }

    fn closable(&self, _: &gpui_kit::App) -> bool {
        true
    }
}

impl gpui_kit::component::dock::Panel for MarketPanel {
    fn tab_name(&self, _: &gpui_kit::App) -> Option<SharedString> {
        Some(t("market").into())
    }

    fn title(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        SharedString::from(t("market"))
    }
}

impl gpui_kit::EventEmitter<gpui_kit::component::dock::PanelEvent> for MarketPanel {}

impl gpui_kit::Focusable for MarketPanel {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::market::{Folders, Kind, Status};

    /// The tab lists the index, installs a template from it as the reviewed file, and
    /// removes it; nothing reaches the network.
    #[gpui_kit::test]
    fn the_tab_installs_and_removes_a_template(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let template = br#"{ "schema": 1, "id": "dice", "version": "1.0.0",
            "texts": { "en": "template-dice = Dice\n" },
            "commands": { "dice": { "schema": 1, "nodes": {
                "n1": { "type": "core.slash_command", "props": { "name": "dice", "description": "Rolls" } }
            }, "edges": [] } } }"#
            .to_vec();
        let sha = crate::market::sha256(&template);
        let url =
            "https://raw.githubusercontent.com/kotoanidev/rustbot-marketplace/main/items/dice.json";
        let index = serde_json::to_vec(&serde_json::json!({ "schema": 1, "items": [{
            "kind": "template", "id": "dice", "name": "Dice", "author": "someone",
            "version": "1.0.0", "description": { "en": "Rolls dice." },
            "url": url, "sha256": sha, "size": template.len()
        }] }))
        .unwrap();
        let source: super::Source = Arc::new(move |asked: &str, _| {
            if asked == crate::market::INDEX {
                Ok(index.clone())
            } else if asked == url {
                Ok(template.clone())
            } else {
                Err(format!("no {asked}"))
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let folders = Folders {
            record: dir.path().join("market.json"),
            templates: dir.path().join("templates"),
            themes: dir.path().join("themes"),
        };
        cx.update(gpui_kit::init);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            super::MarketPanel::with(source, Some(folders.clone()), window, cx)
        });
        cx.run_until_parked();
        let status = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| panel.read(cx).statuses[&(Kind::Template, "dice".to_owned())])
        };
        assert_eq!(status(cx), Status::NotInstalled);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("market-install", 0_usize), cx);
        });
        cx.run_until_parked();
        assert_eq!(status(cx), Status::Installed);
        assert!(dir.path().join("templates/dice.json").exists());
        assert_eq!(folders.installed()[0].version, "1.0.0");
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("market-remove", 0_usize), cx);
        });
        cx.run_until_parked();
        assert_eq!(status(cx), Status::NotInstalled);
        assert!(!dir.path().join("templates/dice.json").exists());
    }
}
