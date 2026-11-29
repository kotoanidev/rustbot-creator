//! Runs RustBot Creator plugins (D-016, D-189–D-193): WebAssembly components of the WIT
//! world in `rustbot-plugin-sdk/wit`, which add node types and make their Rust code.
//!
//! A plugin gets WASI with nothing in it: no files, no network, no environment, no
//! arguments and no stdio (D-193). Each call runs in a fresh store with fuel, memory and
//! time limits, so a plugin that loops, grows or waits forever is stopped.

use rustbot_core::registry::{Category, DataType, Direction, NodeType, Pin, PinKind, PropKind};
use std::time::Duration;

use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

#[allow(missing_docs, clippy::pedantic)]
mod bindings {
    wasmtime::component::bindgen!({
        world: "plugin",
        path: "../rustbot-plugin-sdk/wit",
        exports: { default: async },
    });
}

use bindings::rustbot::plugin::types;

/// The instructions one call may run, about a second of work.
const FUEL: u64 = 2_000_000_000;
/// The memory one call may use: one linear memory of this size.
const MEMORY: usize = 64 << 20;
/// How long one call may take, waiting included, which fuel does not count.
const TIME: Duration = Duration::from_secs(3);
/// The longest Rust code one node may get.
const CODE: usize = 1 << 20;

/// A plugin could not be loaded or used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The file is not a component of the plugin world, or it needs more than WASI.
    #[error("not a RustBot plugin: {0}")]
    NotAPlugin(String),
    /// The plugin crashed, ran too long or used too much memory.
    #[error("the plugin failed: {0}")]
    Failed(String),
    /// What the plugin describes or makes breaks the rules of D-189–D-191.
    #[error("the plugin is invalid: {0}")]
    Invalid(String),
    /// The plugin would not make code for a node, and said why.
    #[error("{0}")]
    Refused(String),
}

/// A crates.io crate a bot gets when it uses one of a plugin's nodes (D-191).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crate {
    /// Its name on crates.io.
    pub name: String,
    /// The lowest version it needs, a full semver version (D-195).
    pub version: String,
    /// The features it is used with.
    pub features: Vec<String>,
}

/// A loaded plugin.
pub struct Plugin {
    /// The first part of its node types' ids.
    pub id: String,
    /// Its name, as it calls itself.
    pub name: String,
    /// Its version, as it states it.
    pub version: String,
    /// The node types it adds, all `<id>.<name>` actions.
    pub nodes: Vec<NodeType>,
    /// Fluent texts by language, e.g. `("pl", "node-example-shout = Krzyk\n")`.
    pub texts: Vec<(String, String)>,
    /// The crates its nodes need.
    pub crates: Vec<Crate>,
    component: Component,
}

/// Loads plugins and runs them.
pub struct Host {
    engine: Engine,
    linker: Linker<State>,
}

impl std::fmt::Debug for Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugin")
            .field("id", &self.id)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

/// One call's store: an empty WASI and the memory limit.
struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl Host {
    /// A host with the plugin engine set up.
    ///
    /// # Errors
    /// When wasmtime cannot be set up on this machine.
    pub fn new() -> Result<Self, Error> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(failed)?;
        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_async(&mut linker).map_err(failed)?;
        Ok(Self { engine, linker })
    }

    /// Compiles a plugin and reads what it adds.
    ///
    /// # Errors
    /// When `wasm` is not a plugin, fails, or describes itself against the rules.
    pub fn load(&self, wasm: &[u8]) -> Result<Plugin, Error> {
        let component =
            Component::new(&self.engine, wasm).map_err(|e| Error::NotAPlugin(format!("{e:#}")))?;
        let about = self.call(&component, async |plugin, store| {
            plugin.call_describe(store).await
        })?;
        let (nodes, crates) = check(&about)?;
        Ok(Plugin {
            id: about.id,
            name: about.name,
            version: about.version,
            nodes,
            texts: about.texts,
            crates,
            component,
        })
    }

    /// The Rust expression that runs a node of `kind`, from its props as Rust
    /// expressions.
    ///
    /// # Errors
    /// When the plugin fails, refuses the node, or gives too much code.
    pub fn generate(
        &self,
        plugin: &Plugin,
        kind: &str,
        props: &[(String, String)],
    ) -> Result<String, Error> {
        let node = types::Node {
            kind: kind.to_owned(),
            props: props.to_vec(),
        };
        let code = self
            .call(&plugin.component, async |p, store| {
                p.call_generate(store, &node).await
            })?
            .map_err(Error::Refused)?;
        if code.len() > CODE {
            return Err(Error::Invalid(format!(
                "the code for {kind} is longer than {CODE} bytes"
            )));
        }
        Ok(code)
    }

    /// Runs one export in a fresh store, and drops it when it takes too long.
    fn call<T>(
        &self,
        component: &Component,
        run: impl AsyncFnOnce(&bindings::Plugin, &mut Store<State>) -> wasmtime::Result<T>,
    ) -> Result<T, Error> {
        let wasi = WasiCtx::builder()
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false)
            .build();
        let state = State {
            wasi,
            table: ResourceTable::new(),
            // A component has several core instances and tables, but needs one memory.
            limits: StoreLimitsBuilder::new()
                .memory_size(MEMORY)
                .memories(1)
                .instances(16)
                .tables(16)
                .table_elements(100_000)
                .build(),
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(FUEL).map_err(failed)?;
        // Busy code yields now and then, so the time limit holds for it too.
        store
            .fuel_async_yield_interval(Some(10_000_000))
            .map_err(failed)?;
        let work = async {
            let plugin = bindings::Plugin::instantiate_async(&mut store, component, &self.linker)
                .await
                .map_err(|e| Error::NotAPlugin(format!("{e:#}")))?;
            run(&plugin, &mut store).await.map_err(failed)
        };
        let late = async {
            smol::Timer::after(TIME).await;
            Err(Error::Failed(format!(
                "it took longer than {} seconds",
                TIME.as_secs()
            )))
        };
        wasmtime_wasi::runtime::in_tokio(smol::future::or(work, late))
    }
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Failed(format!("{error:#}"))
}

/// The node types and crates of `about`, if it keeps the rules.
fn check(about: &types::About) -> Result<(Vec<NodeType>, Vec<Crate>), Error> {
    let invalid = |why: String| Err(Error::Invalid(why));
    if !is_name(&about.id) || about.id == "core" {
        return invalid(format!(
            "its id {:?} is not lower-case letters, digits and _",
            about.id
        ));
    }
    let mut nodes: Vec<NodeType> = Vec::new();
    for json in &about.nodes {
        let node: NodeType = serde_json::from_str(json)
            .map_err(|e| Error::Invalid(format!("a node type is not one: {e}")))?;
        if nodes.iter().any(|other| other.id == node.id) {
            return invalid(format!("{} is there twice", node.id));
        }
        check_node(&node, &about.id)
            .map_err(|why| Error::Invalid(format!("{}: {why}", node.id)))?;
        nodes.push(node);
    }
    for (language, _) in &about.texts {
        if language.is_empty()
            || !language
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'-')
        {
            return invalid(format!("{language:?} is not a language"));
        }
    }
    let mut crates = Vec::new();
    for dependency in &about.crates {
        let name = &dependency.name;
        let crate_name = name.len() <= 64
            && name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !crate_name {
            return invalid(format!("{name:?} is not a crate name"));
        }
        if !is_version(&dependency.version) {
            return invalid(format!(
                "{name} {:?} is not a full version",
                dependency.version
            ));
        }
        let feature = |f: &String| {
            !f.is_empty()
                && f.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-+.".contains(&b))
        };
        if let Some(bad) = dependency.features.iter().find(|f| !feature(f)) {
            return invalid(format!("{name} has the feature {bad:?}, which is not one"));
        }
        crates.push(Crate {
            name: name.clone(),
            version: dependency.version.clone(),
            features: dependency.features.clone(),
        });
    }
    Ok((nodes, crates))
}

/// Why a plugin's node type breaks D-189's rules, if it does.
fn check_node(node: &NodeType, plugin: &str) -> Result<(), String> {
    let name = node
        .id
        .strip_prefix(plugin)
        .and_then(|rest| rest.strip_prefix('.'));
    if !name.is_some_and(is_name) {
        return Err(format!("its id is not {plugin}.<name>"));
    }
    if node.category != Category::Action {
        return Err("it is not an action".to_owned());
    }
    let pin = |name: &str, direction| Pin {
        name: name.to_owned(),
        direction,
        kind: PinKind::Flow,
    };
    let pins = [
        pin("run", Direction::In),
        pin("then", Direction::Out),
        pin("error", Direction::Out),
    ];
    if node.pins.len() != pins.len() || !pins.iter().all(|p| node.pins.contains(p)) {
        return Err("its pins are not run, then and error".to_owned());
    }
    for (ix, prop) in node.props.iter().enumerate() {
        if !is_name(&prop.name) || node.props[..ix].iter().any(|p| p.name == prop.name) {
            return Err(format!(
                "{:?} is not a prop name, or is there twice",
                prop.name
            ));
        }
        let allowed = matches!(
            prop.kind,
            PropKind::Text { .. } | PropKind::Number { .. } | PropKind::Bool | PropKind::Choice(_)
        );
        if !allowed {
            return Err(format!(
                "{} is not text, a number, a switch or a choice",
                prop.name
            ));
        }
    }
    match node.provides.as_slice() {
        [] => {}
        [variable] => {
            let own = variable
                .name
                .strip_prefix(plugin)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(is_name);
            if !own || !matches!(variable.ty, DataType::Text | DataType::Number) {
                return Err(format!(
                    "it gives {:?}, which is not a {plugin}.<name> text or number",
                    variable.name
                ));
            }
        }
        _ => return Err("it gives more than one variable".to_owned()),
    }
    let intent =
        |i: &String| !i.is_empty() && i.bytes().all(|b| b.is_ascii_uppercase() || b == b'_');
    if let Some(bad) = node.intents.iter().find(|i| !intent(i)) {
        return Err(format!("{bad:?} is not an intent"));
    }
    if node.permission.is_some() {
        return Err("plugin nodes cannot ask for a permission yet".to_owned());
    }
    Ok(())
}

/// Lower-case letters, digits and `_`, starting with a letter.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A full semver version, e.g. `2.3.0` or `1.0.0-beta.1`.
fn is_version(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::types::{About, CrateDependency};

    fn about(nodes: &[&str], crates: Vec<CrateDependency>) -> About {
        About {
            id: "demo".to_owned(),
            name: "Demo".to_owned(),
            version: "1.0.0".to_owned(),
            nodes: nodes.iter().map(|&n| n.to_owned()).collect(),
            texts: vec![("en".to_owned(), String::new())],
            crates,
        }
    }

    fn node(id: &str, extra: &str) -> String {
        format!(
            r#"{{"id":"{id}","category":"action","pins":[
              {{"name":"run","direction":"in","kind":"flow"}},
              {{"name":"then","direction":"out","kind":"flow"}},
              {{"name":"error","direction":"out","kind":"flow"}}],
              "props":[{{"name":"text","kind":{{"text":{{"templates":true}}}},"required":true}}],
              "intents":[]{extra}}}"#
        )
    }

    fn fastrand(version: &str) -> CrateDependency {
        CrateDependency {
            name: "fastrand".to_owned(),
            version: version.to_owned(),
            features: Vec::new(),
        }
    }

    #[test]
    fn a_plugin_that_keeps_the_rules_is_read() {
        let gives = r#","provides":[{"name":"demo.say","ty":"text"}]"#;
        let (nodes, crates) =
            super::check(&about(&[&node("demo.say", gives)], vec![fastrand("2.3.0")])).unwrap();
        assert_eq!(nodes[0].id, "demo.say");
        assert_eq!(crates[0].version, "2.3.0");
    }

    #[test]
    fn a_plugin_that_breaks_them_is_refused() {
        let refused = |about: About| {
            let error = super::check(&about).unwrap_err();
            assert!(matches!(error, super::Error::Invalid(_)), "{error}");
        };
        let mut core = about(&[], Vec::new());
        core.id = "core".to_owned();
        refused(core);
        // Another plugin's or a built-in's node type.
        refused(about(
            &[&node("core.reply", ",\"provides\":[]")],
            Vec::new(),
        ));
        refused(about(
            &[&node("demo.say", ",\"provides\":[]").replace("action", "trigger")],
            Vec::new(),
        ));
        refused(about(
            &[&node("demo.say", ",\"provides\":[]").replace("\"then\"", "\"else\"")],
            Vec::new(),
        ));
        let other = r#","provides":[{"name":"user.name","ty":"text"}]"#;
        refused(about(&[&node("demo.say", other)], Vec::new()));
        refused(about(
            &[&node("demo.say", ",\"provides\":[]")
                .replace("\"intents\":[]", "\"intents\":[\"x\\\"y\"]")],
            Vec::new(),
        ));
        refused(about(
            &[
                &node("demo.say", ",\"provides\":[]"),
                &node("demo.say", ",\"provides\":[]"),
            ],
            Vec::new(),
        ));
        // A crate whose version or name would reach into the bot's Cargo.toml.
        refused(about(&[], vec![fastrand("2")]));
        refused(about(&[], vec![fastrand("^2.3.0")]));
        refused(about(&[], vec![fastrand("2.3.0\"\n[patch]")]));
        let mut name = fastrand("2.3.0");
        name.name = "fast rand".to_owned();
        refused(about(&[], vec![name]));
    }

    #[test]
    fn versions_are_full() {
        for good in ["2.3.0", "1.0.0-beta.1", "0.1.0+build.5"] {
            assert!(super::is_version(good), "{good}");
        }
        for bad in ["2", "2.3", "=2.3.0", "2.3.x", "2.3.0 ", ""] {
            assert!(!super::is_version(bad), "{bad}");
        }
    }
}
