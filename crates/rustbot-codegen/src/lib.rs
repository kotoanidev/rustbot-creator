//! Turns a RustBot Creator project into Rust code on djs-rs (D-012, D-057–D-059).
//!
//! [`generate`] builds every file of `generated/` from a validated project, as tokens
//! formatted by `prettyplease` (D-058), so project content can never escape a string
//! literal. [`write`] puts them on disk. The output is deterministic: the same project
//! gives the same bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rustbot_core::registry::Problem;
use rustbot_core::{GraphKind, NodeId, Project, Registry};

mod cargo;
mod command;
mod event;
mod memory;

/// The gateway intents djs-rs knows, by their `Intents` constant names (D-049).
const INTENTS: &[&str] = &[
    "GUILDS",
    "GUILD_MEMBERS",
    "GUILD_MODERATION",
    "GUILD_EXPRESSIONS",
    "GUILD_INTEGRATIONS",
    "GUILD_WEBHOOKS",
    "GUILD_INVITES",
    "GUILD_VOICE_STATES",
    "GUILD_PRESENCES",
    "GUILD_MESSAGES",
    "GUILD_MESSAGE_REACTIONS",
    "GUILD_MESSAGE_TYPING",
    "DIRECT_MESSAGES",
    "DIRECT_MESSAGE_REACTIONS",
    "DIRECT_MESSAGE_TYPING",
    "MESSAGE_CONTENT",
    "GUILD_SCHEDULED_EVENTS",
    "AUTO_MODERATION_CONFIGURATION",
    "AUTO_MODERATION_EXECUTION",
    "GUILD_MESSAGE_POLLS",
    "DIRECT_MESSAGE_POLLS",
];

/// The code of the node types plugins add (D-189). The app answers it through
/// `rustbot-plugin-host`, so code generation does not depend on wasmtime.
pub trait Plugins {
    /// The Rust expression that runs a node of `kind`: a future whose output is
    /// `Result<T, djs_rs::HandlerError>`, with `T` from the variable the node gives.
    /// `props` names each prop's local, e.g. `("text", "prop_text")`. `None` when no
    /// plugin has the node type, and an error when its plugin refuses the node.
    fn code(&self, kind: &str, props: &[(String, String)]) -> Option<Result<String, String>>;

    /// The crates.io crates a bot that uses a node of `kind` needs (D-191).
    fn crates(&self, kind: &str) -> Vec<Crate>;
}

/// No plugins: only the built-in nodes have code.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPlugins;

impl Plugins for NoPlugins {
    fn code(&self, _: &str, _: &[(String, String)]) -> Option<Result<String, String>> {
        None
    }

    fn crates(&self, _: &str) -> Vec<Crate> {
        Vec::new()
    }
}

/// A crates.io crate a plugin node needs (D-191). The bot asks for `version` or a later
/// compatible one, and its Cargo.lock pins the one built (D-195).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crate {
    /// Its name on crates.io.
    pub name: String,
    /// The lowest version it needs.
    pub version: String,
    /// The features it is used with.
    pub features: Vec<String>,
}

/// Why a project cannot be generated.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A graph has problems; the "Problems" panel shows them.
    #[error("{graph}: {} problem(s), the first: {}", .problems.len(), .problems[0])]
    Invalid {
        /// The graph's file name.
        graph: String,
        /// What is wrong.
        problems: Vec<Problem>,
    },
    /// A node type has no code generator, e.g. one from a plugin that is not installed.
    #[error("{graph}: node {node} of type {kind:?} cannot be generated")]
    NoCodegen {
        /// The graph's file name.
        graph: String,
        /// The node.
        node: NodeId,
        /// Its type.
        kind: String,
    },
    /// An intent in `project.toml` that djs-rs does not know.
    #[error("unknown gateway intent {0:?}")]
    UnknownIntent(String),
    /// Two graphs would become the same Rust module.
    #[error("graphs {0:?} and {1:?} would become the same Rust module")]
    NameClash(String, String),
    /// Two graphs are the same slash command, and Discord then refuses all of them.
    #[error("the command /{name} is in two graphs, {:?} and {:?}", .graphs.0, .graphs.1)]
    CommandClash {
        /// The command's name.
        name: String,
        /// The graphs.
        graphs: (String, String),
    },
    /// A plugin refused a node, or gave code that is not Rust.
    #[error("{graph}: node {node} of type {kind:?}: {message}")]
    Plugin {
        /// The graph's file name.
        graph: String,
        /// The node.
        node: NodeId,
        /// Its type.
        kind: String,
        /// What the plugin said, or what is wrong with its code.
        message: String,
    },
    /// The code of a file is not Rust: a bug in this crate, not in the project.
    #[error("the code made for {file} is broken, which is a bug in RustBot Creator: {message}")]
    Broken {
        /// The file, in `generated/src/`.
        file: String,
        /// What is wrong with it.
        message: String,
    },
    /// Plugins ask for a crate in two ways, or for one the bot has already.
    #[error("plugins need the crate {0:?} in a way the bot cannot have it")]
    CrateClash(String),
    /// Two "Custom code" nodes call one function with other inputs or another result.
    #[error(
        "the function {function:?} is called with other inputs or another result in {0:?} and {1:?}",
        .graphs.0, .graphs.1
    )]
    FunctionClash {
        /// The function in `src/`.
        function: String,
        /// The graphs whose nodes differ.
        graphs: (String, String),
    },
}

/// The generated files, by path relative to the project folder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Output {
    /// Each file's contents.
    pub files: BTreeMap<PathBuf, String>,
    /// The plugins' crates the bot uses, which an export's manifest needs too.
    pub crates: Vec<Crate>,
}

/// Generates `generated/` for `project`, with only the built-in nodes.
///
/// # Errors
/// As [`generate_with`]; a plugin node has no generator here.
pub fn generate(project: &Project, registry: &Registry) -> Result<Output, Error> {
    generate_with(project, registry, &NoPlugins)
}

/// Generates `generated/` for `project`, asking `plugins` for their nodes' code.
///
/// # Errors
/// A graph with problems or without a generator for one of its nodes, an unknown intent,
/// two graphs that map to one module or are one command, a plugin that refuses a node, or
/// plugin crates that clash.
#[allow(clippy::too_many_lines)] // one pass over the project, file by file
pub fn generate_with(
    project: &Project,
    registry: &Registry,
    plugins: &dyn Plugins,
) -> Result<Output, Error> {
    // Graphs are checked against this project's memory, whatever the caller's registry has.
    let mut registry = registry.clone();
    registry.set_memory(project.manifest.memory.clone());
    let registry = &registry;
    let has_memory = !project.manifest.memory.is_empty();
    let has_code = project.graphs.iter().any(|file| {
        file.graph
            .nodes
            .values()
            .any(|node| node.kind == "core.custom_code")
    });
    same_functions(project)?;
    different_commands(project)?;
    let mut intents: BTreeSet<&str> = BTreeSet::new();
    for intent in &project.manifest.gateway.extra_intents {
        intents.insert(intent);
    }
    let mut commands = BTreeMap::new();
    let mut events = BTreeMap::new();
    for file in &project.graphs {
        let problems = registry.validate(&file.graph);
        if !problems.is_empty() {
            return Err(Error::Invalid {
                graph: file.name.clone(),
                problems,
            });
        }
        for node in file.graph.nodes.values() {
            if let Some(node_type) = registry.get(&node.kind) {
                intents.extend(node_type.intents.iter().map(String::as_str));
            }
        }
        match file.kind {
            GraphKind::Command => {
                let module = module_name(&file.name);
                if let Some(other) = commands.insert(module.clone(), file) {
                    return Err(Error::NameClash(other.name.clone(), file.name.clone()));
                }
            }
            GraphKind::Event => {
                let module = module_name(&file.name);
                if let Some(other) = events.insert(module.clone(), file) {
                    return Err(Error::NameClash(other.name.clone(), file.name.clone()));
                }
            }
        }
    }
    if let Some(unknown) = intents.iter().find(|i| !INTENTS.contains(i)) {
        return Err(Error::UnknownIntent((*unknown).to_owned()));
    }
    let crates = plugin_crates(project, registry, plugins)?;

    // The user's own code, from the project's `src/` (D-175).
    let user_mod = has_code.then(|| {
        quote!(
            #[path = "../../src/lib.rs"]
            mod user;
        )
    });
    let mut output = Output::default();
    let src = Path::new("generated/src");
    output.files.insert(
        "generated/Cargo.toml".into(),
        cargo::manifest(&project.manifest, false, &crates),
    );
    // A hand build of an export uses the same Rust as the app (D-062).
    output.files.insert(
        "generated/rust-toolchain.toml".into(),
        format!(
            "# Generated by RustBot Creator: do not edit, it is overwritten.\n\n\
             [toolchain]\nchannel = \"{}\"\n",
            rustbot_core::RUST_VERSION
        ),
    );
    let mut put = |file: &str, code: TokenStream| {
        let code = rust(file, code)?;
        output.files.insert(src.join(file), code);
        Ok(())
    };
    let user_mod = user_mod.as_ref();
    put(
        "main.rs",
        main_rs(&intents, !events.is_empty(), has_memory, user_mod),
    )?;
    if has_memory {
        put("memory.rs", memory::module())?;
    }
    put("settings.rs", settings_rs())?;
    let mut modules = Vec::new();
    for (module, file) in &commands {
        let code = command::module(file, registry, plugins)?;
        put(&format!("commands/{module}.rs"), code)?;
        modules.push(format_ident!("{module}"));
    }
    put("commands/mod.rs", commands_mod(&modules))?;
    for (module, file) in &events {
        // Validation leaves exactly one trigger; in a hand-edited file it may be a command.
        let trigger = file.graph.nodes.iter().find(|(_, node)| {
            registry
                .get(&node.kind)
                .is_some_and(|t| t.category == rustbot_core::registry::Category::Trigger)
        });
        let Some((trigger, node)) = trigger else {
            continue;
        };
        let Some(kind) = event::Event::of(&node.kind) else {
            return Err(Error::NoCodegen {
                graph: file.name.clone(),
                node: trigger.clone(),
                kind: node.kind.clone(),
            });
        };
        let code = event::module(file, trigger, kind, registry, plugins)?;
        put(&format!("events/{module}.rs"), code)?;
    }
    if !events.is_empty() {
        let modules = events.keys().cloned().collect();
        put("events/mod.rs", event::mod_rs(&modules))?;
    }
    output.crates = crates;
    Ok(output)
}

/// The crates of the plugin nodes `project` uses, once each and sorted by name.
fn plugin_crates(
    project: &Project,
    registry: &Registry,
    plugins: &dyn Plugins,
) -> Result<Vec<Crate>, Error> {
    // The bot's own dependencies; crates.io treats `-` and `_` alike.
    const OWN: [&str; 4] = ["djs-rs", "tokio", "tracing-subscriber", "serde-json"];
    let kinds: BTreeSet<&str> = project
        .graphs
        .iter()
        .flat_map(|file| file.graph.nodes.values())
        .map(|node| node.kind.as_str())
        .filter(|kind| !kind.starts_with("core.") && registry.get(kind).is_some())
        .collect();
    let mut crates: BTreeMap<String, Crate> = BTreeMap::new();
    for kind in kinds {
        for dependency in plugins.crates(kind) {
            let key = dependency.name.replace('_', "-");
            if OWN.contains(&key.as_str()) {
                return Err(Error::CrateClash(dependency.name));
            }
            // shortcut: two plugins asking for one crate differently clash; take the
            // higher version and both feature lists if that turns out to be common.
            match crates.get(&key) {
                Some(other) if *other != dependency => {
                    return Err(Error::CrateClash(dependency.name));
                }
                _ => {
                    crates.insert(key, dependency);
                }
            }
        }
    }
    // "Random number" (D-213) needs fastrand; djs-rs brings it anyway, and any 2.x has
    // what it calls, so a plugin's own requirement of it is kept as it is.
    let random = project
        .graphs
        .iter()
        .flat_map(|file| file.graph.nodes.values())
        .any(|node| node.kind == "core.random");
    if random && !crates.contains_key("fastrand") {
        let fastrand = Crate {
            name: "fastrand".to_owned(),
            version: "2".to_owned(),
            features: Vec::new(),
        };
        crates.insert("fastrand".to_owned(), fastrand);
    }
    Ok(crates.into_values().collect())
}

/// Writes `output` into the project. `generated/` belongs to the generator: every other file
/// in it is removed, except cargo's `Cargo.lock` and `target/`. A cloned project therefore
/// cannot hide a `build.rs` or a `.cargo/config.toml` there that the graph does not show.
///
/// # Errors
/// An I/O error, or a symbolic link in the way.
pub fn write(project: &Project, output: &Output) -> Result<(), rustbot_core::Error> {
    // shortcut: every file is rewritten, so cargo rebuilds the bot even when nothing changed;
    // compare before writing once runs feel slow.
    for (path, text) in &output.files {
        project.write_file(path, text)?;
    }
    let generated = Path::new("generated");
    let keep = generated.join("Cargo.lock");
    for path in project.files_under(generated, &[&generated.join("target")])? {
        if path != keep && !output.files.contains_key(&path) {
            project.remove_file(&path)?;
        }
    }
    Ok(())
}

/// A Rust module name for a graph file name: `ping` stays `ping`, `My Cmd!` becomes `my_cmd_`.
fn module_name(graph: &str) -> String {
    let mut name: String = graph
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        name.insert_str(0, "command_");
    }
    // Keywords (`type`, `match`, …) are not identifiers, and Windows has no `aux.rs`.
    if syn::parse_str::<syn::Ident>(&name).is_err() || rustbot_core::is_device_name(&name) {
        name.push_str("_command");
    }
    name
}

/// Logs in and runs; a refusal of the intents is explained in plain words (D-095).
fn login() -> TokenStream {
    quote! {
    if let Err(error) = client.login().await {
        // Discord refuses privileged intents the portal has not switched on (D-095).
        let refused = matches!(
            &error,
            djs_rs::Error::Gateway(gateway) if matches!(
                gateway.kind(),
                djs_rs::gateway::ReceiveErrorKind::FatallyClosed {
                    code: djs_rs::model::gateway::CloseCode::DisallowedIntents,
                    ..
                }
            )
        );
        if refused {
            eprintln!(
                "Discord refused the bot's intents. Switch on the privileged intents \
                 its events need (Server Members, Message Content) in the Developer \
                 Portal: your application, Bot, Privileged Gateway Intents."
            );
            eprintln!("https://discord.com/developers/applications");
        }
        return Err(error.into());
    }
    }
}

/// The `Cargo.toml` at the root of a source export or a Cloud deploy, which has
/// `generated/` and the user's `src/` side by side, as the project does (D-175).
/// `crates` are the plugins' crates, [`Output::crates`].
#[must_use]
pub fn export_manifest(manifest: &rustbot_core::Manifest, crates: &[Crate]) -> String {
    cargo::manifest(manifest, true, crates)
}

/// Every "Custom code" node that calls a function calls it the same way, since there is
/// one function in `src/` for all of them; otherwise rustc would fail in `generated/`.
fn same_functions(project: &Project) -> Result<(), Error> {
    use rustbot_core::registry::{CodeInput, DataType};
    let mut seen: BTreeMap<&str, (&str, Vec<DataType>, Option<&str>)> = BTreeMap::new();
    for file in &project.graphs {
        for node in file.graph.nodes.values() {
            let text = |name: &str| node.props.get(name).and_then(serde_json::Value::as_str);
            let Some(function) = text("function").filter(|_| node.kind == "core.custom_code")
            else {
                continue;
            };
            // The inputs' types in order and the result make the signature.
            let types: Vec<DataType> = CodeInput::list(node.props.get("inputs"))
                .iter()
                .map(|input| input.ty)
                .collect();
            let result = text("result").filter(|r| matches!(*r, "text" | "number"));
            match seen.get(function) {
                Some((graph, other, other_result))
                    if *other != types || *other_result != result =>
                {
                    return Err(Error::FunctionClash {
                        function: function.to_owned(),
                        graphs: ((*graph).to_owned(), file.name.clone()),
                    });
                }
                Some(_) => {}
                None => {
                    seen.insert(function, (&file.name, types, result));
                }
            }
        }
    }
    Ok(())
}

/// No two graphs are the same slash command. A command's name is a field of its node, so
/// it can differ from its graph's.
fn different_commands(project: &Project) -> Result<(), Error> {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for file in &project.graphs {
        for node in file.graph.nodes.values() {
            let name = node.props.get("name").and_then(serde_json::Value::as_str);
            let Some(name) = name.filter(|_| node.kind == "core.slash_command") else {
                continue;
            };
            if let Some(other) = seen.insert(name, &file.name) {
                return Err(Error::CommandClash {
                    name: name.to_owned(),
                    graphs: (other.to_owned(), file.name.clone()),
                });
            }
        }
    }
    Ok(())
}

/// The function a "Custom code" node calls, as a stub to add to the user's `src/lib.rs`
/// (D-176): the signature the generated call needs, and a body that gives an empty
/// result. `None` unless `node` is one whose function and inputs are valid.
#[must_use]
pub fn code_stub(file: &rustbot_core::GraphFile, node: &NodeId) -> Option<String> {
    use std::fmt::Write as _;

    use rustbot_core::registry::{CodeInput, DataType, is_rust_name};
    let node = file.graph.nodes.get(node)?;
    let text = |name: &str| node.props.get(name).and_then(serde_json::Value::as_str);
    let function = text("function").filter(|name| is_rust_name(name))?;
    let mut params = "    ctx: &djs_rs::Context,\n".to_owned();
    for input in CodeInput::list(node.props.get("inputs")) {
        let ty = match input.ty {
            DataType::Text => "String",
            DataType::Number => "f64",
            DataType::User => "djs_rs::model::id::UserId",
            DataType::Channel => "djs_rs::model::id::ChannelId",
            DataType::Role => "djs_rs::model::id::RoleId",
            DataType::Server => "djs_rs::model::id::GuildId",
            DataType::Bool => return None,
        };
        if !is_rust_name(&input.name) || input.name == "ctx" {
            return None;
        }
        let _ = writeln!(params, "    {}: {ty},", input.name);
    }
    let (result, empty) = match text("result") {
        Some("text") => ("String", "String::new()"),
        Some("number") => ("f64", "0.0"),
        _ => ("()", "()"),
    };
    let graph = match file.kind {
        GraphKind::Command => format!("/{}", file.name),
        GraphKind::Event => format!("the event {}", file.name),
    };
    Some(format!(
        "/// Called by the \"Custom code\" node in {graph}.\n\
         #[allow(unused_variables)]\n\
         pub async fn {function}(\n{params}) -> Result<{result}, djs_rs::HandlerError> {{\n    \
         // Your code here.\n    Ok({empty})\n}}\n"
    ))
}

fn main_rs(
    intents: &BTreeSet<&str>,
    has_events: bool,
    has_memory: bool,
    user_mod: Option<&TokenStream>,
) -> TokenStream {
    let login = login();
    let (memory_mod, memory_load) = if has_memory {
        (
            quote!(
                mod memory;
            ),
            quote!(memory::load()?;),
        )
    } else {
        (TokenStream::new(), TokenStream::new())
    };
    let (events_mod, events_register) = if has_events {
        (
            quote!(
                mod events;
            ),
            quote!(events::register(&client);),
        )
    } else {
        (TokenStream::new(), TokenStream::new())
    };
    let intents = if intents.is_empty() {
        quote!(Intents::empty())
    } else {
        let names = intents.iter().map(|i| format_ident!("{i}"));
        quote!(#(Intents::#names)|*)
    };
    quote! {
        #![doc = " The bot. Generated by RustBot Creator from the project's graphs: do not edit,"]
        #![doc = " it is overwritten on every build."]

        mod commands;
        #events_mod
        #memory_mod
        mod settings;
        #user_mod

        use std::sync::Arc;

        use djs_rs::model::id::GuildId;
        use djs_rs::model::oauth2::Scope;
        use djs_rs::prelude::*;
        use djs_rs::rest::oauth2::AuthorizeUrl;

        #[tokio::main]
        async fn main() -> Result<(), Box<dyn std::error::Error>> {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
                )
                .init();

            let token = settings::get("DISCORD_TOKEN").ok_or("DISCORD_TOKEN is not set")?;
            // Commands go to this server while testing, and everywhere without it (D-055).
            let test_guild: Option<GuildId> = settings::get("DISCORD_TEST_GUILD_ID")
                .map(|id| id.parse())
                .transpose()
                .map_err(|_| "DISCORD_TEST_GUILD_ID is not a server ID")?;

            #memory_load
            let client = Client::builder(token).intents(#intents).build();
            let definitions = Arc::new(commands::definitions()?);
            client.on(Events::ClientReady, move |ctx, ready| {
                let definitions = Arc::clone(&definitions);
                async move {
                    match test_guild {
                        // Discord refuses commands for a server the bot is not on (D-072).
                        Some(guild) if !ready.guilds.iter().any(|g| g.id == guild) => {
                            let invite = AuthorizeUrl::bot(ready.application.id)
                                .scopes([Scope::ApplicationsCommands])
                                .guild_id(guild)
                                .build();
                            // The link on a line of its own, which the Logs panel opens.
                            eprintln!(
                                "The bot is not on the test server {guild}, so its commands \
                                 cannot be added there. Check the server ID in the bot \
                                 settings, or invite the bot with the link below and run it \
                                 again:"
                            );
                            eprintln!("{invite}");
                        }
                        Some(guild) => {
                            ctx.guild_commands(guild).set(&definitions).await?;
                        }
                        None => {
                            ctx.commands().set(&definitions).await?;
                        }
                    }
                    println!("Ready as {}", ready.user.tag());
                    Ok(())
                }
            });
            commands::register(&client);
            #events_register

            let shutdown = client.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    shutdown.shutdown();
                }
            });
            #login
            Ok(())
        }
    }
}

fn settings_rs() -> TokenStream {
    quote! {
        #![doc = " Settings from the environment, or from a `.env` file in the current folder or a"]
        #![doc = " folder above it (D-056). Generated by RustBot Creator: do not edit."]

        /// The setting `key`. An empty value counts as unset.
        pub(crate) fn get(key: &str) -> Option<String> {
            if let Ok(value) = std::env::var(key) {
                return Some(value).filter(|value| !value.is_empty());
            }
            let mut dir = std::env::current_dir().ok()?;
            loop {
                if let Ok(text) = std::fs::read_to_string(dir.join(".env")) {
                    return text.lines().find_map(|line| {
                        let (name, value) = line.trim().split_once('=')?;
                        let value = value.trim().trim_matches('"');
                        (name.trim() == key && !value.is_empty()).then(|| value.to_owned())
                    });
                }
                if !dir.pop() {
                    return None;
                }
            }
        }
    }
}

fn commands_mod(modules: &[proc_macro2::Ident]) -> TokenStream {
    // A bot of events only has no commands to route (D-116's "Welcome").
    let client = if modules.is_empty() {
        format_ident!("_client")
    } else {
        format_ident!("client")
    };
    let routes = modules
        .iter()
        .map(|module| quote!(#module::register(#client);));
    quote! {
        #![doc = " The slash commands, one module per graph. Generated by RustBot Creator: do not edit."]

        #(mod #modules;)*

        use djs_rs::Client;
        use djs_rs::builders::ValidationError;
        use djs_rs::model::rest::CreateApplicationCommand;

        /// What is registered with Discord.
        pub(crate) fn definitions() -> Result<Vec<CreateApplicationCommand>, ValidationError> {
            Ok(Vec::from([#(#modules::definition()?),*]))
        }

        /// Routes each command to its handler.
        pub(crate) fn register(#client: &Client) {
            #(#routes)*
        }
    }
}

/// Formats the tokens this crate built for `file`.
fn rust(file: &str, tokens: TokenStream) -> Result<String, Error> {
    let parsed = syn::parse2(tokens).map_err(|error| Error::Broken {
        file: file.to_owned(),
        message: error.to_string(),
    })?;
    Ok(prettyplease::unparse(&parsed))
}

#[cfg(test)]
mod tests {
    use super::module_name;

    #[test]
    fn module_names() {
        assert_eq!(module_name("ping"), "ping");
        assert_eq!(module_name("My Cmd!"), "my_cmd_");
        assert_eq!(module_name("8ball"), "command_8ball");
        assert_eq!(module_name("type"), "type_command");
        assert_eq!(module_name("Aux"), "aux_command");
        assert_eq!(module_name("zażółć"), "za____");
    }
}
