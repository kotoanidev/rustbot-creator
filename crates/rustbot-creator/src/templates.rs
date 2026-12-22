//! Bot templates (D-115–D-118): projects to start from, made of the built-in nodes. A
//! template's texts are Fluent messages, written `"$tpl-…"` in its graphs, so the bot
//! speaks the app's language. Channels and roles stay empty for Problems to point at
//! (D-117).

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use rustbot_core::{
    Graph, GraphFile, GraphKind, Layout, Manifest, MemoryScope, MemoryType, MemoryVar, NodeId,
    Project, Registry,
};

use crate::i18n::t;

/// A template: its graphs, as `(kind, name, JSON)`, and its memory variables.
pub(crate) struct Template {
    /// Its card's Fluent messages are `template-<id>` and `template-<id>-about`.
    pub(crate) id: &'static str,
    graphs: &'static [(GraphKind, &'static str, &'static str)],
    memory: &'static [(&'static str, MemoryType, MemoryScope)],
}

macro_rules! graph {
    ($kind:ident, $template:literal, $name:literal) => {
        (
            GraphKind::$kind,
            $name,
            include_str!(concat!("../templates/", $template, "/", $name, ".json")),
        )
    };
}

/// Every template, in the order the cards show them; the first is "Empty".
pub(crate) const TEMPLATES: [Template; 6] = [
    Template {
        id: "empty",
        graphs: &[graph!(Command, "empty", "ping")],
        memory: &[],
    },
    Template {
        id: "moderation",
        graphs: &[
            graph!(Command, "moderation", "ban"),
            graph!(Command, "moderation", "kick"),
            graph!(Command, "moderation", "timeout"),
            graph!(Command, "moderation", "warn"),
        ],
        memory: &[("warnings", MemoryType::Number, MemoryScope::Member)],
    },
    Template {
        id: "welcome",
        graphs: &[
            graph!(Event, "welcome", "member_join"),
            graph!(Event, "welcome", "member_leave"),
        ],
        memory: &[],
    },
    Template {
        id: "roles",
        graphs: &[graph!(Command, "roles", "roles")],
        memory: &[],
    },
    Template {
        id: "report",
        graphs: &[graph!(Command, "report", "report")],
        memory: &[],
    },
    Template {
        id: "levels",
        graphs: &[
            graph!(Event, "levels", "message"),
            graph!(Command, "levels", "level"),
            graph!(Command, "levels", "top"),
        ],
        memory: &[("xp", MemoryType::Number, MemoryScope::Member)],
    },
];

/// The largest template file read.
const LIMIT: u64 = 1 << 20;

/// A template from the marketplace (D-201): one JSON file with its texts, memory and
/// graphs, as a built-in template has them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TemplateFile {
    /// `1`.
    schema: u32,
    /// Lower-case letters, digits and `_`.
    pub(crate) id: String,
    pub(crate) version: String,
    /// Fluent texts by language: `template-<id>` and `template-<id>-about` for its card,
    /// and the `tpl-<id>-…` its graphs name as `"$tpl-<id>-…"`.
    texts: BTreeMap<String, String>,
    #[serde(default)]
    memory: Vec<MemoryVar>,
    #[serde(default)]
    commands: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    events: BTreeMap<String, serde_json::Value>,
}

impl TemplateFile {
    /// A template file, if it keeps the rules.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let file: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        file.check()?;
        Ok(file)
    }

    fn check(&self) -> Result<(), String> {
        let id = &self.id;
        if self.schema != 1 {
            return Err(format!("schema {} is not 1", self.schema));
        }
        let name_ok = id.starts_with(|c: char| c.is_ascii_lowercase())
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !name_ok || TEMPLATES.iter().any(|t| t.id == id) {
            return Err(format!("{id:?} is not a free template id"));
        }
        if self.version.is_empty() || self.version.len() > 32 {
            return Err("the version is empty or too long".to_owned());
        }
        let languages_ok = self.texts.contains_key("en")
            && self.texts.keys().all(|l| matches!(l.as_str(), "en" | "pl"));
        if !languages_ok {
            return Err("texts are needed in English, and may be in Polish".to_owned());
        }
        // A text Fluent cannot read would be left out quietly, so the author hears now.
        for (language, source) in &self.texts {
            if let Err((_, errors)) = fluent_bundle::FluentResource::try_new(source.clone()) {
                return Err(format!(
                    "the {language} texts are not valid Fluent: {:?}",
                    errors[0]
                ));
            }
        }
        for (ix, var) in self.memory.iter().enumerate() {
            let twice = self.memory[..ix].iter().any(|other| other.name == var.name);
            if !rustbot_core::registry::valid_memory_name(&var.name) || twice {
                return Err(format!("{:?} is not a memory variable name", var.name));
            }
        }
        if self.commands.is_empty() && self.events.is_empty() {
            return Err("it has no graphs".to_owned());
        }
        for (_, name, value) in self.graphs() {
            let valid = !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if !valid {
                return Err(format!("{name:?} is not a graph name"));
            }
            let mut missing = None;
            let graph = graph(value.clone(), &mut |key| {
                let text = self.text_in("en", key);
                if text.is_none() {
                    missing = Some(key.to_owned());
                }
                text.unwrap_or_default()
            })
            .map_err(|e| format!("{name}: {e}"))?;
            if let Some(key) = missing {
                return Err(format!("{name}: no English text {key:?}"));
            }
            let known = |pin: &rustbot_core::PinRef| graph.nodes.contains_key(&pin.node);
            if !graph.edges.iter().all(|e| known(&e.from) && known(&e.to)) {
                return Err(format!("{name}: a wire leads to a node it does not have"));
            }
        }
        Ok(())
    }

    fn graphs(&self) -> impl Iterator<Item = (GraphKind, &String, &serde_json::Value)> {
        let commands = self
            .commands
            .iter()
            .map(|(n, g)| (GraphKind::Command, n, g));
        let events = self.events.iter().map(|(n, g)| (GraphKind::Event, n, g));
        commands.chain(events)
    }

    /// One of its own texts in `language`: only its card's and its `tpl-<id>-…` ones.
    fn text_in(&self, language: &str, key: &str) -> Option<String> {
        let id = &self.id;
        let own = key == format!("template-{id}")
            || key == format!("template-{id}-about")
            || key.starts_with(&format!("tpl-{id}-"));
        let source = self.texts.get(language).filter(|_| own)?;
        crate::i18n::format_in(source, language, key)
    }

    /// Its text in the app's language, or else in English.
    fn text(&self, key: &str) -> Option<String> {
        self.text_in(crate::i18n::language(), key)
            .or_else(|| self.text_in("en", key))
    }

    /// The name on its card.
    pub(crate) fn title(&self) -> String {
        self.text(&format!("template-{}", self.id))
            .unwrap_or_else(|| self.id.clone())
    }

    /// The line under its name.
    pub(crate) fn about(&self) -> String {
        self.text(&format!("template-{}-about", self.id))
            .unwrap_or_default()
    }
}

/// The folder downloaded templates are kept in.
pub(crate) fn folder() -> Option<PathBuf> {
    crate::settings::data_dir().map(|dir| dir.join("templates"))
}

/// The downloaded templates, by id; files that are not templates are skipped.
pub(crate) fn downloaded() -> Vec<TemplateFile> {
    folder().map_or_else(Vec::new, |dir| read_all(&dir))
}

fn read_all(dir: &Path) -> Vec<TemplateFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<TemplateFile> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .filter(|path| std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LIMIT))
        .filter_map(|path| TemplateFile::parse(&std::fs::read(path).ok()?).ok())
        .collect();
    files.sort_by(|a, b| a.id.cmp(&b.id));
    files
}

/// A project named after its folder, made from `template`.
pub(crate) fn create(root: &Path, template: &Template) -> Result<Project, rustbot_core::Error> {
    let memory = template
        .memory
        .iter()
        .map(|&(name, ty, scope)| MemoryVar {
            name: name.to_owned(),
            ty,
            scope,
            initial: String::new(),
        })
        .collect();
    let graphs = template.graphs.iter().map(|&(kind, name, json)| {
        let value = serde_json::from_str(json).expect("a template's graph is JSON");
        let graph = graph(value, &mut |id| t(id)).expect("a template's graph is a graph");
        (kind, name.to_owned(), graph)
    });
    make(root, memory, graphs)
}

/// A project named after its folder, made from a downloaded template, its texts in the
/// app's language.
pub(crate) fn create_from_file(
    root: &Path,
    template: &TemplateFile,
) -> Result<Project, rustbot_core::Error> {
    let mut graphs = Vec::new();
    for (kind, name, value) in template.graphs() {
        // Checked when it was read, so only a text can differ here.
        let graph = graph(value.clone(), &mut |id| {
            template.text(id).unwrap_or_default()
        })
        .map_err(|_| rustbot_core::Error::InvalidGraphName(name.clone()))?;
        graphs.push((kind, name.clone(), graph));
    }
    make(root, template.memory.clone(), graphs.into_iter())
}

fn make(
    root: &Path,
    memory: Vec<MemoryVar>,
    graphs: impl Iterator<Item = (GraphKind, String, Graph)>,
) -> Result<Project, rustbot_core::Error> {
    let name = root
        .file_name()
        .map_or_else(|| "bot".to_owned(), |n| n.to_string_lossy().into_owned());
    let mut manifest = Manifest::new(&name);
    manifest.memory = memory;
    let mut project = Project::create(root, manifest)?;
    for (kind, name, graph) in graphs {
        let file = GraphFile {
            kind,
            name,
            layout: layout(&graph),
            graph,
        };
        project.save_graph(&file)?;
        project.graphs.push(file);
    }
    Ok(project)
}

/// A template's graph, each `"$<id>"` text of a node's fields replaced by `text(id)`. Wires
/// and node types are left as they are, so every language has the graph that was checked.
fn graph(
    mut value: serde_json::Value,
    text: &mut dyn FnMut(&str) -> String,
) -> Result<Graph, serde_json::Error> {
    let nodes = value
        .get_mut("nodes")
        .and_then(serde_json::Value::as_object_mut);
    for node in nodes.into_iter().flat_map(serde_json::Map::values_mut) {
        if let Some(props) = node.get_mut("props") {
            translate(props, text);
        }
    }
    serde_json::from_value(value)
}

fn translate(value: &mut serde_json::Value, text: &mut dyn FnMut(&str) -> String) {
    match value {
        serde_json::Value::String(string) => {
            if let Some(id) = string.strip_prefix('$') {
                *string = text(id);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|v| translate(v, text)),
        serde_json::Value::Object(map) => map.values_mut().for_each(|v| translate(v, text)),
        _ => {}
    }
}

/// Columns by the distance from the trigger along the wires, and rows in the order the
/// wires reach the nodes, as a person would lay them out.
fn layout(graph: &Graph) -> Layout {
    let starts = graph
        .nodes
        .keys()
        .filter(|id| !graph.edges.iter().any(|edge| &edge.to.node == *id));
    let mut column: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut order = Vec::new();
    let mut next: VecDeque<NodeId> = starts.cloned().collect();
    for id in &next {
        column.insert(id.clone(), 0);
    }
    while let Some(id) = next.pop_front() {
        order.push(id.clone());
        for edge in graph.edges.iter().filter(|edge| edge.from.node == id) {
            if !column.contains_key(&edge.to.node) {
                column.insert(edge.to.node.clone(), column[&id] + 1);
                next.push_back(edge.to.node.clone());
            }
        }
    }
    // Templates use only built-in nodes (D-115).
    let registry = Registry::with_core();
    let mut tops: BTreeMap<usize, f32> = BTreeMap::new();
    let mut layout = Layout::default();
    for id in order {
        // A wire may lead to a node the graph does not have.
        let Some(node) = graph.nodes.get(&id) else {
            continue;
        };
        let col = column[&id];
        let top = tops.entry(col).or_insert(120.);
        // Columns 300 apart fit a node and its wires.
        #[allow(clippy::cast_precision_loss)] // a few dozen nodes
        let position = [80. + 300. * col as f32, *top];
        // Rows are 150 apart, and more below a tall node, which may still grow by a line.
        let (pins, lines) = crate::canvas::shape(node, &registry);
        let [_, height] = crate::canvas::size(&pins, lines);
        *top += f32::max(150., ((height + 40.) / 20.).ceil() * 20.);
        layout.nodes.insert(id, position);
    }
    layout
}

#[cfg(test)]
mod tests {
    use rustbot_core::registry::ProblemKind;

    use super::TEMPLATES;

    /// Projects to try the app on, in Polish.
    #[test]
    #[ignore = "writes a project of every template to the folder in RUSTBOT_PROJECTS"]
    fn write_template_projects() {
        let _texts = crate::i18n::TEXT_LOCK.lock();
        let folder = std::env::var_os("RUSTBOT_PROJECTS").expect("set RUSTBOT_PROJECTS");
        crate::i18n::set_language("pl");
        for template in &TEMPLATES {
            super::create(&std::path::Path::new(&folder).join(template.id), template).unwrap();
        }
    }

    /// Every template makes a project whose only problems are the channels and roles to
    /// fill in (D-117); filled in, it generates. Its texts exist in both languages.
    #[test]
    fn templates_make_projects_with_only_ids_to_fill_in() {
        let english = include_str!("../locales/en/main.ftl");
        let polish = include_str!("../locales/pl/main.ftl");
        for template in &TEMPLATES {
            for key in [
                format!("template-{}", template.id),
                format!("template-{}-about", template.id),
            ] {
                assert!(english.contains(&format!("\n{key} = ")), "{key}");
            }
            for &(_, name, json) in template.graphs {
                for id in json.split('"').filter_map(|part| part.strip_prefix('$')) {
                    for source in [english, polish] {
                        assert!(source.contains(&format!("\n{id} = ")), "{name}: {id}");
                    }
                }
            }
            let dir = tempfile::tempdir().unwrap();
            let mut project = super::create(&dir.path().join("bot"), template).unwrap();
            let mut registry = rustbot_core::Registry::with_core();
            registry.set_memory(project.manifest.memory.clone());
            for file in &mut project.graphs {
                for problem in registry.validate(&file.graph) {
                    let ProblemKind::MissingProp(prop) = &problem.kind else {
                        panic!("{} {}: {problem:?}", template.id, file.name);
                    };
                    assert!(matches!(prop.as_str(), "channel" | "role"), "{prop}");
                    let node = file.graph.nodes.get_mut(&problem.node.unwrap()).unwrap();
                    node.props.insert(prop.clone(), "123456789012345678".into());
                }
                assert_eq!(registry.validate(&file.graph), Vec::new());
                assert_eq!(file.layout.nodes.len(), file.graph.nodes.len());
                // No node covers another, however much it shows (C-061).
                let boxes: Vec<_> = file
                    .graph
                    .nodes
                    .iter()
                    .map(|(id, node)| {
                        let (pins, lines) = crate::canvas::shape(node, &registry);
                        let [w, h] = crate::canvas::size(&pins, lines);
                        let [x, y] = file.layout.nodes[id];
                        (id, [x, y, x + w, y + h])
                    })
                    .collect();
                for (ix, (a, first)) in boxes.iter().enumerate() {
                    for (b, second) in &boxes[ix + 1..] {
                        let apart = first[2] <= second[0]
                            || second[2] <= first[0]
                            || first[3] + 20. <= second[1]
                            || second[3] + 20. <= first[1];
                        assert!(apart, "{} {}: {a} and {b}", template.id, file.name);
                    }
                }
            }
            rustbot_codegen::generate(&project, &registry).unwrap();
            let reopened = rustbot_core::Project::open(&project.root).unwrap();
            assert_eq!(reopened.manifest.memory, project.manifest.memory);
        }
    }

    /// A downloaded template like the marketplace gives (D-201): `/dice` with a memory
    /// variable, in English and Polish.
    fn dice() -> serde_json::Value {
        serde_json::json!({
            "schema": 1,
            "id": "dice",
            "version": "1.0.0",
            "texts": {
                "en": "template-dice = Dice\ntemplate-dice-about = Rolls dice.\ntpl-dice-description = Rolls a die\ntpl-dice-reply = You rolled, {\"{\"}user.name{\"}\"}!\n",
                "pl": "template-dice = Kości\ntpl-dice-description = Rzuca kością\ntpl-dice-reply = Rzuciłeś, {\"{\"}user.name{\"}\"}!\n"
            },
            "memory": [ { "name": "rolls", "type": "number", "scope": "member" } ],
            "commands": {
                "dice": {
                    "schema": 1,
                    "nodes": {
                        "n1": { "type": "core.slash_command", "props": {
                            "name": "dice", "description": "$tpl-dice-description" } },
                        "n2": { "type": "core.reply", "props": { "content": "$tpl-dice-reply" } }
                    },
                    "edges": [ { "from": "n1.then", "to": "n2.run" } ]
                }
            }
        })
    }

    #[test]
    fn a_downloaded_template_makes_a_project() {
        let bytes = serde_json::to_vec(&dice()).unwrap();
        let file = super::TemplateFile::parse(&bytes).unwrap();
        let polish = crate::i18n::language() == "pl";
        assert_eq!(file.title(), if polish { "Kości" } else { "Dice" });
        // Not in Polish, so in English.
        assert_eq!(file.about(), "Rolls dice.");
        let dir = tempfile::tempdir().unwrap();
        let project = super::create_from_file(&dir.path().join("bot"), &file).unwrap();
        let graph = &project.graphs[0].graph;
        let reply = graph
            .nodes
            .values()
            .find(|n| n.kind == "core.reply")
            .unwrap();
        let expected = if polish {
            "Rzuciłeś, {user.name}!"
        } else {
            "You rolled, {user.name}!"
        };
        assert_eq!(reply.props["content"], expected);
        let mut registry = rustbot_core::Registry::with_core();
        registry.set_memory(project.manifest.memory.clone());
        assert_eq!(registry.validate(graph), Vec::new());
        let reopened = rustbot_core::Project::open(&project.root).unwrap();
        assert_eq!(reopened.manifest.memory[0].name, "rolls");

        // The folder's templates, without the files that are not ones.
        std::fs::write(dir.path().join("dice.json"), &bytes).unwrap();
        std::fs::write(dir.path().join("junk.json"), b"{}").unwrap();
        let read = super::read_all(dir.path());
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].id, "dice");
    }

    #[test]
    fn a_template_that_breaks_the_rules_is_refused() {
        let refused = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut value = dice();
            change(&mut value);
            let bytes = serde_json::to_vec(&value).unwrap();
            assert!(super::TemplateFile::parse(&bytes).is_err(), "{value}");
        };
        refused(&|v| v["schema"] = 2.into());
        refused(&|v| v["id"] = "levels".into());
        refused(&|v| v["id"] = "Dice".into());
        refused(&|v| v["extra"] = true.into());
        refused(&|v| {
            v["texts"].as_object_mut().unwrap().remove("en");
        });
        refused(&|v| v["texts"]["de"] = "x = y".into());
        // A second line must be indented, or Fluent cannot read it.
        refused(&|v| v["texts"]["en"] = "template-dice = Dice\ntpl-dice-top = Top:\n{x}\n".into());
        refused(&|v| {
            let var = v["memory"][0].clone();
            v["memory"].as_array_mut().unwrap().push(var);
        });
        refused(&|v| v["memory"][0]["name"] = "no spaces".into());
        refused(&|v| {
            let graph = v["commands"]["dice"].clone();
            v["commands"]["../escape"] = graph;
        });
        refused(&|v| v["commands"] = serde_json::json!({}));
        // A text it does not have, or another template's.
        refused(&|v| {
            v["commands"]["dice"]["nodes"]["n2"]["props"]["content"] = "$tpl-dice-missing".into();
        });
        refused(&|v| {
            v["commands"]["dice"]["nodes"]["n2"]["props"]["content"] = "$tpl-ping-reply".into();
        });
        refused(&|v| v["commands"]["dice"]["nodes"] = "not nodes".into());
        refused(&|v| v["commands"]["dice"]["edges"][0]["to"] = "n9.run".into());
        refused(&|v| v["commands"]["dice"]["edges"][0]["from"] = "n9.then".into());
        // A wire is not a text: a translated one could lead elsewhere in each language.
        refused(&|v| {
            let texts = v["texts"]["en"].as_str().unwrap();
            v["texts"]["en"] = format!("{texts}tpl-dice-wire = n2.run\n").into();
            v["commands"]["dice"]["edges"][0]["to"] = "$tpl-dice-wire".into();
        });
    }

    /// Laying out a graph whose wire leads nowhere leaves that node out.
    #[test]
    fn a_wire_to_a_missing_node_is_laid_out_without_it() {
        let mut value = dice()["commands"]["dice"].take();
        value["edges"][0]["to"] = "n9.run".into();
        let layout = super::layout(&serde_json::from_value(value).unwrap());
        assert_eq!(layout.nodes.len(), 2);
    }

    /// The bots the templates make build against djs-rs with clippy, their IDs filled in.
    /// Fills the empty IDs a template leaves for the user, checks that nothing else is a
    /// problem, and builds the bot with clippy.
    fn fill_and_compile(mut project: rustbot_core::Project, name: &str) {
        let target =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/generated-bots");
        let mut registry = rustbot_core::Registry::with_core();
        registry.set_memory(project.manifest.memory.clone());
        for file in &mut project.graphs {
            for problem in registry.validate(&file.graph) {
                if let ProblemKind::MissingProp(prop) = problem.kind {
                    let node = file.graph.nodes.get_mut(&problem.node.unwrap()).unwrap();
                    node.props.insert(prop, "123456789012345678".into());
                }
            }
            let left = registry.validate(&file.graph);
            assert_eq!(left, Vec::new(), "{name}: {}", file.name);
            // Shown, not refused: a ticket's "Close" deletes its own channel on purpose.
            for warning in registry.warnings(&file.graph) {
                eprintln!("{name}: {}: warning: {warning:?}", file.name);
            }
        }
        let output = rustbot_codegen::generate(&project, &registry).unwrap();
        rustbot_codegen::write(&project, &output).unwrap();
        let status = std::process::Command::new(env!("CARGO"))
            .args(["clippy", "--quiet", "--", "-D", "warnings"])
            .current_dir(project.root.join("generated"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .unwrap();
        assert!(status.success(), "{name}");
    }

    /// Run by hand (see CLAUDE.md): CI's compile job does not build the app.
    #[test]
    #[ignore = "builds bots: needs network or a filled cargo cache"]
    fn template_bots_compile() {
        for template in &TEMPLATES {
            let dir = tempfile::tempdir().unwrap();
            let project = super::create(&dir.path().join("bot"), template).unwrap();
            fill_and_compile(project, template.id);
        }
    }

    /// The marketplace's templates (D-212) in `RUSTBOT_TEMPLATES`, e.g. a clone's
    /// `items/templates`: each file reads, makes a project with no problems, and builds.
    #[test]
    #[ignore = "needs RUSTBOT_TEMPLATES, and builds bots"]
    fn marketplace_templates_compile() {
        let folder = std::env::var_os("RUSTBOT_TEMPLATES").expect("RUSTBOT_TEMPLATES");
        let mut files: Vec<std::path::PathBuf> = walk(std::path::Path::new(&folder));
        files.retain(|path| path.extension().is_some_and(|e| e == "json"));
        assert_ne!(files, Vec::<std::path::PathBuf>::new());
        for path in files {
            let file = super::TemplateFile::parse(&std::fs::read(&path).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let dir = tempfile::tempdir().unwrap();
            let project = super::create_from_file(&dir.path().join("bot"), &file).unwrap();
            fill_and_compile(project, &file.id);
            eprintln!("{}: ok", file.id);
        }
    }

    fn walk(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(walk(&path));
            } else {
                found.push(path);
            }
        }
        found
    }
}
