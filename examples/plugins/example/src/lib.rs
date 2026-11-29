//! An example plugin with two nodes. "Shout" gives its text in capitals. "Roll" gives a
//! dice roll, through the `fastrand` crate that the bot gets when it uses the node
//! (D-191).

use rustbot_plugin_sdk::{About, CrateDependency, Guest, Node};
use serde_json::json;

struct Example;

impl Guest for Example {
    fn describe() -> About {
        let action = |name: &str, props: serde_json::Value, gives: serde_json::Value| {
            json!({
                "id": format!("example.{name}"),
                "category": "action",
                "pins": [
                    { "name": "run", "kind": "flow", "direction": "in" },
                    { "name": "then", "kind": "flow", "direction": "out" },
                    { "name": "error", "kind": "flow", "direction": "out" }
                ],
                "props": props,
                "provides": gives,
                "intents": []
            })
            .to_string()
        };
        About {
            id: "example".to_owned(),
            name: "Example".to_owned(),
            version: "0.1.0".to_owned(),
            nodes: vec![
                action(
                    "shout",
                    json!([{ "name": "text", "kind": { "text": { "templates": true } }, "required": true }]),
                    json!([{ "name": "example.shout", "ty": "text" }]),
                ),
                action(
                    "roll",
                    json!([{ "name": "sides", "kind": { "number": { "max": 1000 } }, "required": true }]),
                    json!([{ "name": "example.roll", "ty": "number" }]),
                ),
            ],
            texts: vec![
                (
                    "en".to_owned(),
                    "node-example-shout = Shout\nprop-example-shout-text = Text\n\
                     node-example-roll = Roll a die\nprop-example-roll-sides = Sides\n"
                        .to_owned(),
                ),
                (
                    "pl".to_owned(),
                    "node-example-shout = Krzyk\nprop-example-shout-text = Tekst\n\
                     node-example-roll = Rzut kostką\nprop-example-roll-sides = Ścianki\n"
                        .to_owned(),
                ),
            ],
            crates: vec![CrateDependency {
                name: "fastrand".to_owned(),
                version: "2.3.0".to_owned(),
                features: Vec::new(),
            }],
        }
    }

    fn generate(node: Node) -> Result<String, String> {
        let prop = |name: &str| {
            node.props
                .iter()
                .find(|(prop, _)| prop == name)
                .map(|(_, value)| value.clone())
                .ok_or_else(|| format!("{} has no {name}", node.kind))
        };
        match node.kind.as_str() {
            "example.shout" => Ok(format!(
                "async {{ Ok::<String, djs_rs::HandlerError>(({}).to_string().to_uppercase()) }}",
                prop("text")?
            )),
            "example.roll" => Ok(format!(
                "async {{ \
                 let sides = ({}).max(1.0) as u32; \
                 Ok::<f64, djs_rs::HandlerError>(f64::from(fastrand::u32(1..=sides))) \
                 }}",
                prop("sides")?
            )),
            other => Err(format!("this plugin has no node {other}")),
        }
    }
}

rustbot_plugin_sdk::export!(Example);
