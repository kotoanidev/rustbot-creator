//! The marketplace (D-196–D-204): free plugins, templates and themes listed in the
//! reviewed `index.json` of `kotoanidev/rustbot-marketplace`. The index is fetched only
//! when the tab is opened or refreshed (D-200), files come only from GitHub (D-203), and
//! each must have the SHA-256 the index gives (D-199).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// Gets a URL, at most so many bytes: [`get`], or a stand-in in tests.
pub(crate) type Fetch = dyn Fn(&str, u64) -> Result<Vec<u8>, String> + Send + Sync;

/// Where the index is.
pub(crate) const INDEX: &str =
    "https://raw.githubusercontent.com/kotoanidev/rustbot-marketplace/main/index.json";
/// The largest index read.
const INDEX_LIMIT: u64 = 4 << 20;

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Kind {
    Plugin,
    Template,
    Theme,
}

impl Kind {
    /// The largest file of this kind.
    fn limit(self) -> u64 {
        match self {
            Self::Plugin => 64 << 20,
            Self::Template | Self::Theme => 1 << 20,
        }
    }
}

/// An item of the index.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Item {
    pub(crate) kind: Kind,
    /// A plugin's id, or the template's or theme's file name.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) author: String,
    pub(crate) version: String,
    /// By language; `en` is always there.
    pub(crate) description: BTreeMap<String, String>,
    pub(crate) url: String,
    pub(crate) sha256: String,
    pub(crate) size: u64,
}

impl Item {
    /// Its description in the app's language, or else in English.
    pub(crate) fn about(&self) -> &str {
        self.description
            .get(crate::i18n::language())
            .or_else(|| self.description.get("en"))
            .map_or("", String::as_str)
    }
}

#[derive(Deserialize)]
struct Index {
    schema: u32,
    items: Vec<serde_json::Value>,
}

/// The items of an index. One this app cannot read, e.g. of a kind added later, is left
/// out.
pub(crate) fn parse_index(bytes: &[u8]) -> Result<Vec<Item>, String> {
    let index: Index = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if index.schema != 1 {
        return Err(crate::i18n::t("market-newer-index"));
    }
    let mut items: Vec<Item> = index
        .items
        .into_iter()
        .filter_map(|value| serde_json::from_value::<Item>(value).ok())
        .filter(|item| check(item).is_ok())
        .collect();
    items.sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
    items.dedup_by(|a, b| a.kind == b.kind && a.id == b.id);
    Ok(items)
}

/// Why an item breaks the index's rules, if it does.
fn check(item: &Item) -> Result<(), String> {
    let id = &item.id;
    let id_ok = id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    let short = |text: &str, max: usize| !text.trim().is_empty() && text.chars().count() <= max;
    let sha_ok = item.sha256.len() == 64
        && item
            .sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let descriptions_ok =
        item.description.contains_key("en") && item.description.values().all(|d| short(d, 500));
    if !id_ok
        || !short(&item.name, 64)
        || !short(&item.author, 64)
        || !short(&item.version, 32)
        || !descriptions_ok
        || !sha_ok
        || item.size == 0
        || item.size > item.kind.limit()
        || !on_github(&item.url)
    {
        return Err(format!("{id}: not a valid item"));
    }
    Ok(())
}

/// Whether `url` is a release asset or a file in a repository on GitHub (D-203).
pub(crate) fn on_github(url: &str) -> bool {
    let rest = if let Some(rest) = url.strip_prefix("https://github.com/") {
        // owner/repo/releases/download/tag/file
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() != 6 || parts[2] != "releases" || parts[3] != "download" {
            return false;
        }
        rest
    } else if let Some(rest) = url.strip_prefix("https://raw.githubusercontent.com/") {
        // owner/repo/ref/path…
        if rest.split('/').count() < 4 {
            return false;
        }
        rest
    } else {
        return false;
    };
    rest.split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+%/".contains(&b))
}

/// Gets `url`, at most `limit` bytes, over the network.
pub(crate) fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(concat!("rustbot-creator/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    if response.status() != 200 {
        return Err(crate::i18n::t_with(
            "market-http",
            &[("status", &response.status().as_u16().to_string())],
        ));
    }
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

/// The index, fetched through `get`.
pub(crate) fn fetch_index(get: &Fetch) -> Result<Vec<Item>, String> {
    parse_index(&get(INDEX, INDEX_LIMIT)?)
}

/// The item's file, fetched through `get`, if it is the one the index describes.
pub(crate) fn download(item: &Item, get: &Fetch) -> Result<Vec<u8>, String> {
    check(item)?;
    let bytes = get(&item.url, item.size + 1)?;
    if bytes.len() as u64 != item.size || sha256(&bytes) != item.sha256 {
        return Err(crate::i18n::t("market-changed"));
    }
    Ok(bytes)
}

/// The SHA-256 of `bytes`, in lower-case hex.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

/// An item installed from the marketplace, as `market.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Installed {
    pub(crate) kind: Kind,
    pub(crate) id: String,
    pub(crate) version: String,
    pub(crate) sha256: String,
}

/// Where the installed items are, and where each kind's files go.
#[derive(Debug, Clone)]
pub(crate) struct Folders {
    /// `market.json`.
    pub(crate) record: PathBuf,
    pub(crate) templates: PathBuf,
    pub(crate) themes: PathBuf,
}

impl Folders {
    /// The app's own folders.
    pub(crate) fn app() -> Option<Self> {
        Some(Self {
            record: crate::settings::data_dir()?.join("market.json"),
            templates: crate::templates::folder()?,
            themes: crate::settings::config_dir()?.join("themes"),
        })
    }

    /// What was installed from the marketplace.
    pub(crate) fn installed(&self) -> Vec<Installed> {
        fs::read(&self.record)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write_record(&self, installed: &[Installed]) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(installed).map_err(|e| e.to_string())?;
        write(&self.record, &json)
    }

    /// Keeps that `item` is installed, in place of an older version.
    pub(crate) fn remember(&self, item: &Item) -> Result<(), String> {
        let mut installed = self.installed();
        installed.retain(|i| !(i.kind == item.kind && i.id == item.id));
        installed.push(Installed {
            kind: item.kind,
            id: item.id.clone(),
            version: item.version.clone(),
            sha256: item.sha256.clone(),
        });
        self.write_record(&installed)
    }

    /// Forgets the item, once removed.
    pub(crate) fn forget(&self, kind: Kind, id: &str) -> Result<(), String> {
        let mut installed = self.installed();
        installed.retain(|i| !(i.kind == kind && i.id == id));
        self.write_record(&installed)
    }

    /// Where a template's or theme's file goes.
    pub(crate) fn file(&self, kind: Kind, id: &str) -> Option<PathBuf> {
        match kind {
            Kind::Plugin => None,
            Kind::Template => Some(self.templates.join(format!("{id}.json"))),
            Kind::Theme => Some(self.themes.join(format!("{id}.json"))),
        }
    }

    /// Installs a downloaded template or theme, checked as one.
    pub(crate) fn install_file(&self, item: &Item, bytes: &[u8]) -> Result<(), String> {
        match item.kind {
            Kind::Plugin => return Err("plugins are installed by the plugins module".to_owned()),
            Kind::Template => {
                let template = crate::templates::TemplateFile::parse(bytes)?;
                if template.id != item.id {
                    return Err(crate::i18n::t("market-other-id"));
                }
            }
            Kind::Theme => {
                serde_json::from_slice::<gpui_kit::component::ThemeSet>(bytes)
                    .map_err(|e| e.to_string())?;
            }
        }
        let path = self
            .file(item.kind, &item.id)
            .ok_or_else(|| crate::i18n::t("plugin-no-folder"))?;
        write(&path, bytes)?;
        self.remember(item)
    }

    /// Removes a template's or theme's file.
    pub(crate) fn remove_file(&self, kind: Kind, id: &str) -> Result<(), String> {
        if let Some(path) = self.file(kind, id)
            && path.exists()
        {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        self.forget(kind, id)
    }
}

/// Writes through a temporary file, so a half-written file is never read.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let part = path.with_extension("part");
    fs::write(&part, bytes)
        .and_then(|()| fs::rename(&part, path))
        .map_err(|e| e.to_string())
}

/// Where an item stands here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    NotInstalled,
    /// Installed as the index has it.
    Installed,
    /// Installed from the marketplace, but not this version.
    Update,
    /// There, but not from the marketplace, e.g. the user's own theme or a plugin from a
    /// file: never replaced or removed from the marketplace.
    Theirs,
}

/// `item`'s status, from what is installed and whether its file or plugin is there.
pub(crate) fn status(item: &Item, installed: &[Installed], present: bool) -> Status {
    let recorded = installed
        .iter()
        .find(|i| i.kind == item.kind && i.id == item.id);
    match (present, recorded) {
        (false, _) => Status::NotInstalled,
        (true, Some(i)) if i.sha256 == item.sha256 => Status::Installed,
        (true, Some(_)) => Status::Update,
        (true, None) => Status::Theirs,
    }
}

#[cfg(test)]
mod tests {
    use super::{Folders, Item, Kind, Status};

    use super::sha256 as sha;

    fn item(kind: &str, id: &str, bytes: &[u8]) -> serde_json::Value {
        serde_json::json!({
            "kind": kind, "id": id, "name": "Dice", "author": "someone",
            "version": "1.0.0", "description": { "en": "Rolls.", "pl": "Rzuca." },
            "url": format!("https://raw.githubusercontent.com/kotoanidev/rustbot-marketplace/main/items/{id}.json"),
            "sha256": sha(bytes), "size": bytes.len(),
            "homepage": "https://github.com/someone/dice"
        })
    }

    /// The real index on GitHub reads, and each of its files is the reviewed one; a plugin
    /// also loads in the plugin host.
    #[test]
    #[ignore = "reads kotoanidev/rustbot-marketplace on GitHub"]
    fn the_real_marketplace_reads() {
        let items = super::fetch_index(&super::get).unwrap();
        assert_ne!(items, Vec::new());
        let host = rustbot_plugin_host::Host::new().unwrap();
        for item in &items {
            let bytes = super::download(item, &super::get).unwrap();
            if item.kind == Kind::Plugin {
                assert_eq!(host.load(&bytes).unwrap().id, item.id);
            }
            eprintln!("{:?} {} {}: ok", item.kind, item.id, item.version);
        }
    }

    #[test]
    fn only_github_files_are_allowed() {
        for good in [
            "https://github.com/a/b/releases/download/v1.0.0/plugin.wasm",
            "https://raw.githubusercontent.com/a/b/main/items/x.json",
        ] {
            assert!(super::on_github(good), "{good}");
        }
        for bad in [
            "http://github.com/a/b/releases/download/v1/x.wasm",
            "https://github.com/a/b/blob/main/x.wasm",
            "https://github.com/a/b/releases/download/v1/../x.wasm",
            "https://example.com/x.wasm",
            "https://github.com.evil.example/a/b/releases/download/v1/x",
            "https://raw.githubusercontent.com/a/b/main/x?y=1",
            "https://raw.githubusercontent.com@evil.example/a/b/main/x",
            "https://raw.githubusercontent.com/a/b/x",
        ] {
            assert!(!super::on_github(bad), "{bad}");
        }
    }

    #[test]
    fn the_index_keeps_only_valid_items() {
        let good = item("template", "dice", b"x");
        let mut bad_sha = item("template", "other", b"x");
        bad_sha["sha256"] = "ab".into();
        let mut elsewhere = item("theme", "night", b"x");
        elsewhere["url"] = "https://example.com/night.json".into();
        let future = serde_json::json!({ "kind": "agent", "id": "x" });
        let index = serde_json::json!({ "schema": 1, "items": [good, bad_sha, elsewhere, future] });
        let items = super::parse_index(&serde_json::to_vec(&index).unwrap()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "dice");
        assert_eq!(items[0].kind, Kind::Template);
        let newer = serde_json::json!({ "schema": 2, "items": [] });
        assert!(super::parse_index(&serde_json::to_vec(&newer).unwrap()).is_err());
    }

    #[test]
    fn a_download_must_be_the_reviewed_file() {
        let bytes = b"the reviewed file".to_vec();
        let item: Item = serde_json::from_value(item("template", "dice", &bytes)).unwrap();
        let serve = |body: Vec<u8>| move |_: &str, _: u64| Ok::<_, String>(body.clone());
        assert_eq!(
            super::download(&item, &serve(bytes.clone())).unwrap(),
            bytes
        );
        assert!(super::download(&item, &serve(b"another file!!!!!".to_vec())).is_err());
        assert!(super::download(&item, &serve(b"short".to_vec())).is_err());
    }

    #[test]
    fn templates_and_themes_install_update_and_go() {
        let dir = tempfile::tempdir().unwrap();
        let folders = Folders {
            record: dir.path().join("market.json"),
            templates: dir.path().join("templates"),
            themes: dir.path().join("themes"),
        };
        let theme = br#"{ "name": "Night", "themes": [] }"#;
        let night: Item = serde_json::from_value(item("theme", "night", theme)).unwrap();
        let present = |kind, id| folders.file(kind, id).unwrap().exists();
        assert_eq!(
            super::status(&night, &folders.installed(), present(Kind::Theme, "night")),
            Status::NotInstalled
        );
        folders.install_file(&night, theme).unwrap();
        assert_eq!(
            super::status(&night, &folders.installed(), present(Kind::Theme, "night")),
            Status::Installed
        );
        // A newer version in the index.
        let newer = br#"{ "name": "Night 2", "themes": [] }"#;
        let night2: Item = serde_json::from_value(item("theme", "night", newer)).unwrap();
        assert_eq!(
            super::status(&night2, &folders.installed(), true),
            Status::Update
        );
        // The user's own file with that id.
        assert_eq!(super::status(&night2, &[], true), Status::Theirs);
        assert!(folders.install_file(&night2, b"not a theme").is_err());
        folders.remove_file(Kind::Theme, "night").unwrap();
        assert!(!present(Kind::Theme, "night"));
        assert_eq!(folders.installed(), Vec::new());

        // A template must be the one the index names.
        let template = br#"{ "schema": 1, "id": "other", "version": "1", "texts": { "en": "" },
            "commands": { "x": { "schema": 1, "nodes": {}, "edges": [] } } }"#;
        let dice: Item = serde_json::from_value(item("template", "dice", template)).unwrap();
        assert!(folders.install_file(&dice, template).is_err());
    }
}
