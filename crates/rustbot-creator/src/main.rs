//! RustBot Creator, the desktop application. `rustbot-creator <folder>` opens a project.

// A window of its own on Windows, without a console behind it.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod canvas;
mod cloud;
mod cloudflare;
mod code;
mod discord;
mod emoji;
mod export;
mod github;
mod guide;
mod host;
mod i18n;
mod install;
mod lsp;
mod market;
mod measure;
mod panels;
mod plugins;
mod preview;
mod publish;
mod run;
mod settings;
#[cfg(test)]
mod shots;
mod state;
mod summary;
mod templates;
mod trust;
mod ui;
mod wizard;
mod workspace;

use gpui_kit::{AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() -> std::process::ExitCode {
    // What the hosted bot's service runs (D-138): no window, and no gpui.
    // `args_os`: a project path that is not UTF-8 must not panic here.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).take(3).collect();
    if let [flag, id, package] = args.as_slice()
        && flag == "--host"
        && let (Some(id), Some(package)) = (id.to_str(), package.to_str())
    {
        return host::launch(id, package);
    }
    measure::start();
    let path = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    // Without the assets no icon is drawn: chevrons, check marks, close buttons.
    let app = gpui_kit::application().with_assets(ui::Assets);
    app.run(move |cx| {
        gpui_kit::init(cx);
        // Without a home folder the defaults are used, and changes are not kept: nothing
        // is written to the current folder instead.
        let config = settings::config_dir();
        settings::init(config.as_ref().map(|dir| dir.join("settings.toml")), cx);
        plugins::init(cx);
        // The user's own themes (D-127), loaded again whenever one changes.
        if let Some(themes) = config.map(|dir| dir.join("themes"))
            && std::fs::create_dir_all(&themes).is_ok()
        {
            let _ = gpui_kit::component::ThemeRegistry::watch_dir(themes, cx, |cx| {
                settings::apply(None, cx);
            });
        }

        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("RustBot Creator".into()),
                ..Default::default()
            }),
            // Matches the desktop file, so the desktop shows the app's name and icon (D-147).
            app_id: Some("io.github.kotoanidev.RustBotCreator".to_owned()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1280.), px(800.)),
                cx,
            ))),
            ..Default::default()
        };
        let window = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| workspace::Workspace::new(path, window, cx))
        });
        cx.spawn(async move |_| {
            // Without its only window the app would run on unseen.
            if let Err(e) = window.await {
                eprintln!("failed to open the main window: {e:#}");
                std::process::exit(1);
            }
        })
        .detach();
    });
    std::process::ExitCode::SUCCESS
}
