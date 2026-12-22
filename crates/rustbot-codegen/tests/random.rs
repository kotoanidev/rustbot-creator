//! Random graphs that the registry finds no problem in: the bot made of them must compile.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use rustbot_codegen::{generate, write};
use rustbot_core::registry::{
    Button, ButtonStyle, Category, CodeInput, CommandOption, DataType, Direction, FormField,
    MenuOption, PinKind, PropKind, Registry, Variable,
};
use rustbot_core::{
    Edge, Graph, GraphFile, GraphKind, Layout, Manifest, MemoryScope, MemoryType, MemoryVar, Node,
    NodeId, PinRef, Project,
};
use serde_json::{Value, json};

/// Numbers that look random and are the same for the same seed (xorshift64).
struct Dice(u64);

impl Dice {
    fn below(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % sides
    }

    fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

/// Names that Discord takes, and that Rust would not.
const NAMES: [&str; 13] = [
    "who", "type", "self", "ctx", "user", "a-b", "a_b", "1st", "żółw", "名前", "memory", "option",
    "m²",
];

fn memory() -> Vec<MemoryVar> {
    let mut memory = Vec::new();
    for (ty, kind) in [(MemoryType::Number, "n"), (MemoryType::Text, "t")] {
        for (scope, name) in [
            (MemoryScope::Global, "all"),
            (MemoryScope::Server, "type"),
            (MemoryScope::User, "who-1"),
            (MemoryScope::Member, "żółw"),
        ] {
            memory.push(MemoryVar {
                name: format!("{kind}-{name}"),
                ty,
                scope,
                initial: String::new(),
            });
        }
    }
    memory
}

/// Text for a template field: plain, quoted, braced and with variables of `scope`.
fn template(dice: &mut Dice, scope: &[Variable], memory: &[MemoryVar]) -> String {
    let mut text = String::new();
    for _ in 0..dice.below(4) {
        match dice.below(6) {
            0 => text.push_str("say \"hi\" \\ {{not a variable}} "),
            1 => text.push_str("line\nnext\t'x' "),
            2 if !memory.is_empty() => {
                let var = &dice.pick(memory).name;
                let users: Vec<&Variable> =
                    scope.iter().filter(|v| v.ty == DataType::User).collect();
                if users.is_empty() || dice.one_in(2) {
                    let _ = write!(text, "{{memory.{var}}}");
                } else {
                    let _ = write!(text, "{{memory.{var}.{}}}", dice.pick(&users).name);
                }
            }
            _ if !scope.is_empty() => {
                let var = dice.pick(scope);
                let fields = var.ty.fields();
                if fields.is_empty() {
                    let _ = write!(text, "{{{}}}", var.name);
                } else {
                    let _ = write!(text, "{{{}.{}}}", var.name, dice.pick(fields));
                }
            }
            _ => text.push_str("text "),
        }
    }
    text
}

fn variable(dice: &mut Dice, ty: DataType, scope: &[Variable]) -> Option<String> {
    let fit: Vec<&Variable> = scope.iter().filter(|var| var.ty == ty).collect();
    let id = matches!(ty, DataType::Role | DataType::Channel);
    if fit.is_empty() || (id && dice.one_in(4)) {
        return id.then(|| "123456789012345678".to_owned());
    }
    Some(dice.pick(&fit).name.clone())
}

fn number(dice: &mut Dice, max: u32, scope: &[Variable]) -> String {
    let numbers: Vec<&Variable> = scope
        .iter()
        .filter(|v| matches!(v.ty, DataType::Number | DataType::Text))
        .collect();
    match dice.below(4) {
        0 if !numbers.is_empty() => format!("{{{}}}", dice.pick(&numbers).name),
        1 => "0.5".to_owned(),
        2 => max.to_string(),
        _ => "1".to_owned(),
    }
}

/// Names from [`NAMES`], each once.
fn names(dice: &mut Dice, most: usize) -> Vec<&'static str> {
    let mut names: Vec<&str> = Vec::new();
    for _ in 0..dice.below(most + 1) {
        let name = *dice.pick(&NAMES);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn value(
    dice: &mut Dice,
    kind: PropKind,
    scope: &[Variable],
    memory: &[MemoryVar],
    function: &str,
) -> Option<Value> {
    Some(match kind {
        PropKind::Text { templates: true } => template(dice, scope, memory).into(),
        PropKind::Text { templates: false } => function.into(),
        PropKind::Options => {
            let mut options: Vec<CommandOption> = names(dice, 6)
                .into_iter()
                .map(|name| CommandOption {
                    name: name.to_owned(),
                    ty: *dice.pick(&CommandOption::TYPES),
                    description: "An \"option\"".to_owned(),
                    required: dice.one_in(2),
                })
                .collect();
            options.sort_by_key(|option| !option.required);
            json!(options)
        }
        PropKind::Variable(ty) => variable(dice, ty, scope)?.into(),
        PropKind::Choice(choices) => (*dice.pick(choices.values())).into(),
        PropKind::Number { max } => number(dice, max, scope).into(),
        PropKind::Bool => dice.one_in(2).into(),
        PropKind::Color => (*dice.pick(&["#ff8800", "", "{user.name}"])).into(),
        PropKind::Buttons => {
            let buttons: Vec<Button> = (1..=dice.below(4))
                .map(|n| {
                    let style = *dice.pick(&ButtonStyle::ALL);
                    Button {
                        id: format!("b{n}"),
                        label: format!("Button {n}"),
                        style,
                        url: if style == ButtonStyle::Link {
                            "https://example.com".to_owned()
                        } else {
                            String::new()
                        },
                    }
                })
                .collect();
            json!(buttons)
        }
        PropKind::MenuOptions => {
            let options: Vec<MenuOption> = (1..=dice.below(4))
                .map(|n| MenuOption {
                    id: format!("o{n}"),
                    label: format!("Option {n}"),
                })
                .collect();
            json!(options)
        }
        PropKind::Memory => dice.pick(memory).name.clone().into(),
        PropKind::FormFields => {
            let fields: Vec<FormField> = names(dice, 5)
                .into_iter()
                .map(|name| FormField {
                    name: name.to_owned(),
                    label: "A \"label\"".to_owned(),
                    long: dice.one_in(2),
                    required: dice.one_in(2),
                    placeholder: (*dice.pick(&["", "type here"])).to_owned(),
                    min: (*dice.pick(&["", "2"])).to_owned(),
                    max: (*dice.pick(&["", "200"])).to_owned(),
                })
                .collect();
            json!(fields)
        }
        PropKind::CodeInputs => {
            let inputs: Vec<CodeInput> = ["a", "user", "server", "_x", "result"]
                .into_iter()
                .take(dice.below(6))
                .filter_map(|name| {
                    let ty = *dice.pick(&CodeInput::TYPES);
                    let value = match ty {
                        DataType::Text => template(dice, scope, memory),
                        DataType::Number => number(dice, 9, scope),
                        DataType::Server => String::new(),
                        _ => format!("{{{}}}", variable(dice, ty, scope)?),
                    };
                    Some(CodeInput {
                        name: name.to_owned(),
                        ty,
                        value,
                    })
                })
                .collect();
            json!(inputs)
        }
    })
}

/// Fields for a new node of the type `kind`, whose variables are `scope`.
fn node(
    dice: &mut Dice,
    registry: &Registry,
    kind: &str,
    scope: &[Variable],
    function: &str,
) -> Option<Node> {
    let mut node = Node {
        kind: kind.to_owned(),
        props: BTreeMap::new(),
    };
    for prop in &registry.get(kind)?.props {
        // A field left empty, or not in the file at all.
        if !prop.required && dice.one_in(3) {
            if dice.one_in(2) {
                node.props
                    .insert(prop.name.clone(), prop.kind.default_value());
            }
            continue;
        }
        let value = value(dice, prop.kind, scope, registry.memory(), function);
        if value.is_none() && prop.required {
            return None;
        }
        if let Some(value) = value {
            node.props.insert(prop.name.clone(), value);
        }
    }
    Some(node)
}

/// A graph without problems that starts with `trigger`, of up to `size` nodes.
fn graph(dice: &mut Dice, registry: &Registry, trigger: &str, name: &str, size: usize) -> Graph {
    let kinds: Vec<&str> = registry
        .iter()
        .filter(|t| t.category != Category::Trigger)
        .map(|t| t.id.as_str())
        .collect();
    let mut graph = Graph::default();
    loop {
        let mut first = node(dice, registry, trigger, &[], "unused").unwrap();
        if trigger == "core.slash_command" {
            first.props.insert("name".to_owned(), name.into());
            first.props.insert("description".to_owned(), "Tries".into());
        }
        graph.nodes.insert(NodeId("n1".to_owned()), first);
        if registry.validate(&graph).is_empty() {
            break;
        }
    }
    for n in 0..size * 3 {
        if graph.nodes.len() >= size {
            break;
        }
        // An output that is free, or one more node on one that is not.
        let outputs: Vec<PinRef> = graph
            .nodes
            .iter()
            .flat_map(|(id, node)| {
                registry
                    .pins(node)
                    .into_iter()
                    .filter(|pin| pin.direction == Direction::Out && pin.kind == PinKind::Flow)
                    .map(|pin| PinRef {
                        node: id.clone(),
                        pin: pin.name,
                    })
            })
            .collect();
        let from = dice.pick(&outputs).clone();
        let mut next = graph.clone();
        if dice.one_in(6) && graph.nodes.len() > 2 {
            // Two ways lead to one node.
            let ids: Vec<&NodeId> = graph.nodes.keys().collect();
            let to = PinRef {
                node: (*dice.pick(&ids)).clone(),
                pin: "run".to_owned(),
            };
            let edge = Edge { from, to };
            if graph.edges.contains(&edge) {
                continue;
            }
            next.edges.push(edge);
        } else {
            let id = NodeId(format!("n{}", n + 2));
            let kind = *dice.pick(&kinds);
            next.edges.push(Edge {
                from,
                to: PinRef {
                    node: id.clone(),
                    pin: "run".to_owned(),
                },
            });
            // Its variables are known once it is in the graph.
            next.nodes.insert(
                id.clone(),
                Node {
                    kind: kind.to_owned(),
                    props: BTreeMap::new(),
                },
            );
            let scope = registry.scope_at(&next, &id);
            // Each function is called in one way only.
            let function = format!("{name}_{n}");
            let Some(node) = node(dice, registry, kind, &scope, &function) else {
                continue;
            };
            next.nodes.insert(id, node);
        }
        if registry.validate(&next).is_empty() {
            graph = next;
        }
    }
    graph
}

/// The registry's checks and the generator agree: what has no problem compiles. Needs the
/// network the first time. `RUSTBOT_SEED` tries other graphs.
#[test]
#[ignore = "downloads and builds djs-rs"]
fn a_bot_of_random_graphs_compiles() {
    let chosen = std::env::var("RUSTBOT_SEED");
    let seed = chosen
        .as_ref()
        .map_or(1, |seed| seed.parse::<u64>().unwrap());
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ seed);
    let mut registry = Registry::with_core();
    registry.set_memory(memory());
    let events: Vec<String> = registry
        .iter()
        .filter(|t| t.category == Category::Trigger && t.id != "core.slash_command")
        .map(|t| t.id.clone())
        .collect();
    let mut graphs = Vec::new();
    for n in 0..150 {
        let size = 3 + dice.below(12);
        let event = n % 3 == 0;
        let name = format!("g{n}");
        let trigger = if event {
            dice.pick(&events).as_str()
        } else {
            "core.slash_command"
        };
        let graph = graph(&mut dice, &registry, trigger, &name, size);
        assert_eq!(registry.validate(&graph), [], "{name}");
        graphs.push(GraphFile {
            kind: if event {
                GraphKind::Event
            } else {
                GraphKind::Command
            },
            name,
            graph,
            layout: Layout::default(),
        });
    }

    for node_type in registry.iter() {
        let used = |file: &GraphFile| file.graph.nodes.values().any(|n| n.kind == node_type.id);
        // Another seed may miss a rare one.
        assert!(
            chosen.is_ok() || graphs.iter().any(used),
            "{} is in no graph",
            node_type.id
        );
    }

    // Kept for a look when it does not compile.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/random-bot");
    let _ = fs::remove_dir_all(&dir);
    let mut manifest = Manifest::new("Random Bot");
    manifest.memory = memory();
    let project = Project::create(&dir, manifest).unwrap();
    for graph in &graphs {
        project.save_graph(graph).unwrap();
    }
    let project = Project::open(&dir).unwrap();
    let output = generate(&project, &registry).unwrap();
    write(&project, &output).unwrap();
    let mut code = String::new();
    for file in &project.graphs {
        for (id, node) in &file.graph.nodes {
            if node.kind == "core.custom_code" {
                code.push_str(&rustbot_codegen::code_stub(file, id).unwrap());
            }
        }
    }
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), code).unwrap();
    let check = std::process::Command::new(env!("CARGO"))
        .args(["check", "--quiet"])
        .current_dir(dir.join("generated"))
        .env(
            "CARGO_TARGET_DIR",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/generated-bots"),
        )
        .output()
        .unwrap();
    // A warning may be a value that is computed and then not the one used.
    let said = String::from_utf8_lossy(&check.stderr);
    assert!(
        check.status.success() && !said.contains("warning"),
        "seed {seed}: {said}"
    );
}
