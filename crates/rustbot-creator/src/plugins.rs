//! Installed plugins (D-189–D-194): each `.wasm` file in the app's `plugins/` folder. They
//! load in the background at start, their nodes join every project's registry, and their
//! texts join the app's.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui_kit::{App, Context, Global, Subscription};
use rustbot_codegen::Crate;
use rustbot_core::{MemoryVar, Registry};
use rustbot_plugin_host::{Host, Plugin};

/// The largest file read as a plugin.
const LIMIT: u64 = 64 << 20;
/// How many answers of plugins are kept before they are all forgotten.
const KEPT: usize = 1000;

/// A node's type and props, and what its plugin made of them.
type Answers = HashMap<(String, Vec<(String, String)>), Result<String, String>>;

/// A loaded plugin and its file.
pub(crate) struct Installed {
    pub(crate) path: PathBuf,
    pub(crate) plugin: Plugin,
}

/// The installed plugins, and the files in the folder that are not plugins.
#[derive(Default)]
pub(crate) struct Plugins {
    /// Where they are installed.
    folder: Option<PathBuf>,
    host: Option<Arc<Host>>,
    pub(crate) list: Vec<Arc<Installed>>,
    /// A file that could not be loaded, and why.
    pub(crate) broken: Vec<(PathBuf, String)>,
    /// A plugin is a pure function of a node (D-189), and the app generates code often, so
    /// each answer is asked for once.
    answers: Mutex<Answers>,
}

struct Loaded(Arc<Plugins>);

impl Global for Loaded {}

/// The folder plugins are installed in.
fn folder() -> Option<PathBuf> {
    crate::settings::data_dir().map(|dir| dir.join("plugins"))
}

/// Loads the installed plugins in the background; [`observe`] tells when they are in.
pub(crate) fn init(cx: &mut App) {
    // The host is ready at once (well under a millisecond), so a plugin can be installed
    // while the installed ones still compile.
    let host = Host::new().map(Arc::new);
    cx.set_global(Loaded(Arc::new(Plugins {
        folder: folder(),
        host: host.as_ref().ok().cloned(),
        ..Plugins::default()
    })));
    let Some(folder) = folder() else { return };
    let task = cx
        .background_executor()
        .spawn(async move { load_all(&folder, host) });
    cx.spawn(async move |cx| {
        let plugins = task.await;
        cx.update(|cx| set(plugins, cx));
    })
    .detach();
}

/// The plugins as they are now.
pub(crate) fn current(cx: &App) -> Arc<Plugins> {
    cx.try_global::<Loaded>()
        .map_or_else(Arc::default, |loaded| loaded.0.clone())
}

/// Calls `f` whenever the plugins change: loaded, installed or removed.
pub(crate) fn observe<T: 'static>(
    cx: &mut Context<'_, T>,
    f: impl FnMut(&mut T, &mut Context<'_, T>) + 'static,
) -> Subscription {
    cx.observe_global::<Loaded>(f)
}

fn set(plugins: Plugins, cx: &mut App) {
    crate::i18n::set_plugin_texts(plugins.list.iter().flat_map(|installed| {
        let plugin = &installed.plugin;
        plugin
            .texts
            .iter()
            .map(|(language, text)| (plugin.id.as_str(), language.as_str(), text.as_str()))
    }));
    cx.set_global(Loaded(Arc::new(plugins)));
}

// shortcut: a plugin installed while these still load is dropped from the list if the
// folder was read before it was written; it is back at the next start. Merge if it matters.
fn load_all(folder: &Path, host: Result<Arc<Host>, rustbot_plugin_host::Error>) -> Plugins {
    let host = match host {
        Ok(host) => host,
        Err(e) => {
            return Plugins {
                folder: Some(folder.to_owned()),
                broken: vec![(folder.to_owned(), e.to_string())],
                ..Plugins::default()
            };
        }
    };
    let mut plugins = Plugins {
        folder: Some(folder.to_owned()),
        host: Some(host.clone()),
        ..Plugins::default()
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return plugins;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "wasm"))
        .collect();
    paths.sort();
    for path in paths {
        match read(&host, &path) {
            Ok((_, plugin)) if plugins.get(&plugin.id).is_some() => {
                let error = crate::i18n::t_with("plugin-twice", &[("id", &plugin.id)]);
                plugins.broken.push((path, error));
            }
            Ok((_, plugin)) => plugins.list.push(Arc::new(Installed { path, plugin })),
            Err(e) => plugins.broken.push((path, e)),
        }
    }
    plugins
}

/// A plugin file's bytes, and the plugin they are.
fn read(host: &Host, path: &Path) -> Result<(Vec<u8>, Plugin), String> {
    let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return Err(crate::i18n::t("plugin-not-a-file"));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let plugin = host.load(&bytes).map_err(|e| e.to_string())?;
    Ok((bytes, plugin))
}

/// Reads the plugin at `path` without installing it, for the user to agree first.
pub(crate) fn inspect(plugins: &Plugins, path: &Path) -> Result<(Vec<u8>, Plugin), String> {
    let host = plugins
        .host
        .as_ref()
        .ok_or_else(|| crate::i18n::t("plugin-no-host"))?;
    read(host, path)
}

/// The plugin `bytes` are, e.g. a download, without installing it.
pub(crate) fn inspect_bytes(plugins: &Plugins, bytes: &[u8]) -> Result<Plugin, String> {
    let host = plugins
        .host
        .as_ref()
        .ok_or_else(|| crate::i18n::t("plugin-no-host"))?;
    host.load(bytes).map_err(|e| e.to_string())
}

/// Copies the plugin into the folder, replacing one with its id, and uses it.
pub(crate) fn install(bytes: &[u8], plugin: Plugin, cx: &mut App) -> Result<(), String> {
    let now = current(cx);
    let folder = now
        .folder
        .clone()
        .ok_or_else(|| crate::i18n::t("plugin-no-folder"))?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(format!("{}.wasm", plugin.id));
    let part = folder.join(format!("{}.wasm.part", plugin.id));
    fs::write(&part, bytes)
        .and_then(|()| fs::rename(&part, &path))
        .map_err(|e| e.to_string())?;
    if let Some(old) = now.get(&plugin.id)
        && old.path != path
    {
        let _ = fs::remove_file(&old.path);
    }
    let mut list: Vec<Arc<Installed>> = now
        .list
        .iter()
        .filter(|installed| installed.plugin.id != plugin.id)
        .cloned()
        .collect();
    // The file may have been there, broken.
    let mut broken = now.broken.clone();
    broken.retain(|(file, _)| *file != path);
    list.push(Arc::new(Installed { path, plugin }));
    list.sort_by(|a, b| a.plugin.id.cmp(&b.plugin.id));
    set(
        Plugins {
            folder: Some(folder),
            host: now.host.clone(),
            list,
            broken,
            answers: Mutex::default(),
        },
        cx,
    );
    Ok(())
}

/// Deletes the plugin `id`'s file and stops using it.
pub(crate) fn remove(id: &str, cx: &mut App) -> Result<(), String> {
    let now = current(cx);
    if let Some(old) = now.get(id) {
        fs::remove_file(&old.path).map_err(|e| e.to_string())?;
    }
    set(
        Plugins {
            folder: now.folder.clone(),
            host: now.host.clone(),
            list: now
                .list
                .iter()
                .filter(|installed| installed.plugin.id != id)
                .cloned()
                .collect(),
            broken: now.broken.clone(),
            answers: Mutex::default(),
        },
        cx,
    );
    Ok(())
}

impl Plugins {
    /// The installed plugin `id`.
    pub(crate) fn get(&self, id: &str) -> Option<&Installed> {
        self.list
            .iter()
            .map(|installed| &**installed)
            .find(|installed| installed.plugin.id == id)
    }

    /// The built-in node types and the plugins', checked against `memory`.
    pub(crate) fn registry(&self, memory: Vec<MemoryVar>) -> Registry {
        let mut registry = Registry::with_core();
        registry.set_memory(memory);
        for installed in &self.list {
            for node in &installed.plugin.nodes {
                // The host checked the id is the plugin's own; a second one is skipped.
                let _ = registry.register(node.clone());
            }
        }
        registry
    }

    /// The plugin a node type of `kind` belongs to, if it has one.
    fn plugin_of(&self, kind: &str) -> Option<&Plugin> {
        let (id, _) = kind.split_once('.')?;
        let plugin = &self.get(id)?.plugin;
        plugin
            .nodes
            .iter()
            .any(|node| node.id == kind)
            .then_some(plugin)
    }
}

impl rustbot_codegen::Plugins for Plugins {
    fn code(&self, kind: &str, props: &[(String, String)]) -> Option<Result<String, String>> {
        let plugin = self.plugin_of(kind)?;
        let host = self.host.as_ref()?;
        let key = (kind.to_owned(), props.to_vec());
        if let Some(answer) = self.answers.lock().ok()?.get(&key) {
            return Some(answer.clone());
        }
        let answer = host
            .generate(plugin, kind, props)
            .map_err(|e| e.to_string());
        if let Ok(mut answers) = self.answers.lock() {
            if answers.len() >= KEPT {
                answers.clear();
            }
            answers.insert(key, answer.clone());
        }
        Some(answer)
    }

    fn crates(&self, kind: &str) -> Vec<Crate> {
        self.plugin_of(kind).map_or_else(Vec::new, |plugin| {
            plugin
                .crates
                .iter()
                .map(|c| Crate {
                    name: c.name.clone(),
                    version: c.version.clone(),
                    features: c.features.clone(),
                })
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    /// A plugin's key, kept out of `t_or("…")` so the used-messages check skips it.
    const PLUGIN_KEY: &str = "node-example-shout";

    use std::path::Path;
    use std::process::Command;

    use rustbot_codegen::Plugins as _;

    /// The example plugin, built for wasm32-wasip2 into the folder the host's tests use.
    fn example() -> Vec<u8> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let target = root.join("target/tmp/plugins");
        let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
            .args([
                "build",
                "--release",
                "--locked",
                "--target",
                "wasm32-wasip2",
            ])
            .arg("--manifest-path")
            .arg(root.join("examples/plugins/example/Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::read(target.join("wasm32-wasip2/release/rustbot_example_plugin.wasm")).unwrap()
    }

    /// Plugins in the folder add their nodes, code, crates and texts; the open project
    /// gets them when they change; Remove and Install change the folder.
    #[gpui_kit::test]
    fn installed_plugins_reach_the_project(cx: &mut gpui_kit::TestAppContext) {
        let _texts = crate::i18n::TEXT_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("plugins");
        std::fs::create_dir_all(&folder).unwrap();
        let wasm = example();
        std::fs::write(folder.join("example.wasm"), &wasm).unwrap();
        std::fs::write(folder.join("junk.wasm"), b"junk").unwrap();
        let plugins = super::load_all(&folder, super::Host::new().map(std::sync::Arc::new));
        let ids: Vec<&str> = plugins.list.iter().map(|p| p.plugin.id.as_str()).collect();
        assert_eq!(ids, ["example"]);
        assert_eq!(plugins.broken.len(), 1);
        assert!(plugins.registry(Vec::new()).get("example.shout").is_some());
        let props = [("text".to_owned(), "prop_text".to_owned())];
        let code = plugins.code("example.shout", &props).unwrap().unwrap();
        assert!(
            code.contains("(prop_text).to_string().to_uppercase()"),
            "{code}"
        );
        assert_eq!(plugins.crates("example.roll")[0].name, "fastrand");
        assert!(plugins.code("core.reply", &[]).is_none());
        assert!(plugins.code("example.missing", &[]).is_none());

        let root = dir.path().join("bot");
        crate::workspace::new_project(&root).unwrap();
        cx.update(gpui_kit::init);
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            crate::workspace::Workspace::new(Some(root.clone()), window, cx)
        });
        let has_node = |cx: &mut gpui_kit::VisualTestContext| {
            cx.read(|cx| {
                let (state, _) = workspace.read(cx).open.clone().unwrap();
                state.read(cx).registry.get("example.shout").is_some()
            })
        };
        assert!(!has_node(cx));
        cx.update(|_, cx| super::set(plugins, cx));
        cx.run_until_parked();
        assert!(has_node(cx));
        assert_ne!(crate::i18n::t_or(PLUGIN_KEY, "?"), "?");

        cx.update(|_, cx| super::remove("example", cx)).unwrap();
        cx.run_until_parked();
        assert!(!folder.join("example.wasm").exists());
        assert!(!has_node(cx));
        assert_eq!(crate::i18n::t_or(PLUGIN_KEY, "?"), "?");

        // Installing puts a good file in the place of a broken one.
        std::fs::write(folder.join("example.wasm"), b"cut off").unwrap();
        let host = super::Host::new().map(std::sync::Arc::new);
        let plugins = super::load_all(&folder, host);
        assert_eq!(plugins.broken.len(), 2);
        cx.update(|_, cx| super::set(plugins, cx));
        let picked = dir.path().join("picked.wasm");
        std::fs::write(&picked, &wasm).unwrap();
        cx.update(|_, cx| {
            let (bytes, plugin) = super::inspect(&super::current(cx), &picked).unwrap();
            super::install(&bytes, plugin, cx).unwrap();
        });
        cx.run_until_parked();
        let broken = cx.read(|cx| super::current(cx).broken.clone());
        assert_eq!(broken.len(), 1);
        assert_eq!(broken[0].0, folder.join("junk.wasm"));
        assert!(folder.join("example.wasm").exists());
        assert!(has_node(cx));
        crate::i18n::set_plugin_texts(std::iter::empty());
    }
}
