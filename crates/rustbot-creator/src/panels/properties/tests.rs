use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use rustbot_core::NodeId;
use rustbot_core::registry::{CommandOption, DataType};

use super::Properties;
use crate::state::AppState;

/// A field's chips are the variables the bot fills in: doubled braces are text, a path
/// is trimmed, and an unclosed or empty variable or one over two lines is no chip.
#[test]
fn variables_are_found_as_the_parser_reads_them() {
    let spans = |text: &str| super::text::variable_spans(text);
    assert_eq!(
        spans("Pong, {user.name}!"),
        [(6..17, "user.name".to_owned())]
    );
    assert_eq!(spans("{{literal}} {a}"), [(12..15, "a".to_owned())]);
    assert_eq!(spans("{ user . name }"), [(0..15, "user.name".to_owned())]);
    assert_eq!(spans("{user.} {open"), []);
    assert_eq!(spans("a{b\nc}d"), []);
    let content = super::text::tokens(&"Hi {user.mention}".into()).unwrap();
    assert_eq!(content.tokens()[0].token().label().as_ref(), "user.mention");
}

/// "+ Add option" adds a text option with a free name; typing its description writes it,
/// undo takes the option back out, and "Remove" deletes it (D-076).
#[gpui_kit::test]
fn the_options_list_edits_the_command(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| {
            app.selected_node = Some(NodeId("n1".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let options = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            CommandOption::list(
                file.graph.nodes[&NodeId("n1".to_owned())]
                    .props
                    .get("options"),
            )
        })
    };
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("option-add", cx);
    });
    let name = format!("{}1", crate::i18n::t("option-default-name"));
    assert_eq!(
        options(cx),
        vec![CommandOption {
            name: name.clone(),
            ty: DataType::Text,
            description: String::new(),
            required: false,
        }]
    );

    cx.update(|window, cx| {
        let field = properties.read(cx).options[0].description.clone();
        field.update(cx, |input, cx| input.focus(window, cx));
        window.render_frame(cx);
    });
    cx.update(|window, cx| window.input("Who to ban", cx));
    assert_eq!(options(cx)[0].description, "Who to ban");

    // The reply uses the option; its uses follow the name, also through an empty one,
    // and one undo takes both back.
    let id = |id: &str| NodeId(id.to_owned());
    let content = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            file.graph.nodes[&id("n2")].props["content"].clone()
        })
    };
    let before = format!("Hi {{option.{name}}}");
    // Only an active window tells its fields that they have the focus.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| {
                let reply = file.graph.nodes.get_mut(&id("n2")).unwrap();
                let content = before.clone().into();
                reply.props.insert("content".to_owned(), content);
            });
        });
        let field = properties.read(cx).options[0].name.clone();
        field.update(cx, |input, cx| input.focus(window, cx));
        window.render_frame(cx);
    });
    cx.update(|window, cx| window.press("ctrl-a", cx));
    cx.update(|window, cx| window.press("backspace", cx));
    assert_eq!(
        (options(cx)[0].name.as_str(), content(cx)),
        ("", before.clone().into())
    );
    cx.update(|window, cx| window.input("who", cx));
    assert_eq!(content(cx), "Hi {option.who}");
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    assert_eq!(
        (options(cx)[0].name.clone(), content(cx)),
        (name, before.into())
    );
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });

    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    assert_eq!(options(cx)[0].description, "");
    let shown = cx.read(|cx| properties.read(cx).options[0].description.read(cx).value());
    assert_eq!(shown.as_str(), "");

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("option-remove", 0usize), cx);
    });
    assert_eq!(options(cx), Vec::new());
    assert_eq!(cx.read(|cx| properties.read(cx).options.len()), 0);
}

/// "Add input" adds a text input with a free name, and "Create function" writes the
/// function with it into `src/lib.rs`, once (D-176).
#[gpui_kit::test]
fn custom_code_adds_inputs_and_creates_its_function(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    let node = serde_json::json!({"type": "core.custom_code", "props": {
        "function": "give_points", "inputs": [], "result": "number"}});
    let n3 = NodeId("n3".to_owned());
    project.graphs[0]
        .graph
        .nodes
        .insert(n3.clone(), serde_json::from_value(node).unwrap());
    let lib = project.root.join("src/lib.rs");
    cx.update(gpui_kit::init);
    let mut state = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| app.selected_node = Some(n3.clone()));
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("code-input-add", cx);
    });
    let inputs = cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        file.graph.nodes[&NodeId("n3".to_owned())].props["inputs"].clone()
    });
    assert_eq!(
        inputs,
        serde_json::json!([{"name": "input1", "type": "text", "value": ""}])
    );
    for _ in 0..2 {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("code-create", cx);
        });
    }
    let code = std::fs::read_to_string(&lib).unwrap();
    assert_eq!(
        code.matches("pub async fn give_points(").count(),
        1,
        "{code}"
    );
    assert!(code.contains("    input1: String,\n) -> Result<f64, djs_rs::HandlerError>"));
    let logs = cx.read(|cx| state.read(cx).logs.len());
    assert!(logs >= 2);
}

/// A user field lists the user variables; a role field also offers "Role with ID…",
/// whose field writes the typed ID; undo brings the list back (D-078, D-080).
#[gpui_kit::test]
fn pickers_write_variables_and_ids(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, cx| {
            app.edit(false, cx, |file, registry| {
                let options = serde_json::json!([
                    { "name": "cel", "type": "user", "description": "Who" },
                    { "name": "rola", "type": "role", "description": "Role" }
                ]);
                file.graph
                    .nodes
                    .get_mut(&NodeId("n1".to_owned()))
                    .unwrap()
                    .props
                    .insert("options".to_owned(), options);
                crate::canvas::add_node(file, registry, "core.has_role", [0., 0.]);
            });
            app.selected_node = Some(NodeId("n3".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let prop = |cx: &mut gpui_kit::VisualTestContext, name: &str| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            file.graph.nodes[&NodeId("n3".to_owned())].props[name].clone()
        })
    };
    let values = cx.read(|cx| properties.read(cx).pickers[0].values.clone());
    assert_eq!(values, ["user", "option.cel"]);
    let labels = cx.read(|cx| properties.read(cx).pickers[1].labels.clone());
    assert_eq!(labels.len(), 2, "option.rola and Role with ID…");

    cx.update(|window, cx| {
        properties.update(cx, |this, cx| this.pick(0, 1, window, cx));
        properties.update(cx, |this, cx| this.pick(1, 1, window, cx));
        window.render_frame(cx);
    });
    assert_eq!(prop(cx, "user"), "option.cel");
    assert!(cx.read(|cx| properties.read(cx).pickers[1].id_chosen));
    // Typed key by key: a part of an ID keeps the field open (the owner's report).
    for (typed, value) in [
        ("1", "1"),
        ("2345", "12345"),
        ("6789012345678", "123456789012345678"),
    ] {
        cx.update(|window, cx| window.input(typed, cx));
        assert_eq!(prop(cx, "role"), value);
        assert!(
            cx.read(|cx| properties.read(cx).pickers[1].id_chosen),
            "{value}"
        );
    }

    cx.update(|window, cx| {
        properties.update(cx, |this, cx| this.pick(1, 0, window, cx));
        window.render_frame(cx);
    });
    assert_eq!(prop(cx, "role"), "option.rola");
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    assert_eq!(prop(cx, "role"), "123456789012345678");
    assert!(cx.read(|cx| properties.read(cx).pickers[1].id_chosen));
}

/// {x} inserts the chosen variable at the cursor, as one undo step (D-078).
#[gpui_kit::test]
fn a_variable_goes_in_at_the_cursor(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| {
            app.selected_node = Some(NodeId("n2".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    // Only an active window tells its fields that they have the focus.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let insert = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| {
            properties.update(cx, |this, cx| {
                this.insert_variable(0, "{user.mention} ", window, cx);
            });
        });
        cx.run_until_parked();
    };
    let content = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            file.graph.nodes[&NodeId("n2".to_owned())].props["content"].clone()
        })
    };
    // A field nobody clicked has no cursor of the user's: it goes to the end.
    insert(cx);
    assert_eq!(content(cx), "Pong, {user.name}!{user.mention} ");
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    cx.update(|window, cx| {
        let field = properties.read(cx).fields[0].input.clone();
        window.blur(cx);
        window.render_frame(cx);
        field.focus(window, cx);
        window.render_frame(cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.press("home", cx));
    insert(cx);
    assert_eq!(content(cx), "{user.mention} Pong, {user.name}!");
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    assert_eq!(content(cx), "Pong, {user.name}!");
}

/// Typing into the reply's field changes the graph; Ctrl+Z in the canvas puts the old
/// text back into the field too.
/// The reply's embed fields stay folded until the header opens them, and the
/// "only the author" switch writes `true`, as one undo step (D-086, D-087).
#[gpui_kit::test]
fn the_embed_section_folds_and_the_switch_writes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| {
            app.selected_node = Some(NodeId("n2".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let shown = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            properties.update(cx, |this, cx| {
                let (file, node) = (
                    this.state.read(cx).open_file().unwrap().clone(),
                    NodeId("n2".to_owned()),
                );
                let this_entity = cx.entity().downgrade();
                this.rows(&file, &node, "core-reply", &[], &this_entity, cx)
                    .len()
            })
        })
    };
    // Message, the switch and the folded "Embed" and "Buttons and menu" headers.
    assert_eq!(shown(cx), 4);
    cx.update(|window, cx| window.click("embed-section", cx));
    assert_eq!(shown(cx), 9);

    cx.update(|window, cx| {
        properties.update(cx, |this, cx| {
            this.fresh = true;
            this.write("private", true, cx);
        });
        window.render_frame(cx);
    });
    let private = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            file.graph.nodes[&NodeId("n2".to_owned())]
                .props
                .get("private")
                .cloned()
        })
    };
    assert_eq!(private(cx), Some(serde_json::Value::Bool(true)));
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    assert_eq!(private(cx), None);
}

/// "Buttons and menu" adds buttons, each an output of the node; removing one takes its
/// wire along, and "only the author" fills in the answer for others (D-098, D-100).
#[gpui_kit::test]
fn buttons_add_outputs_and_take_their_wires_along(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (_properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| {
            app.selected_node = Some(NodeId("n2".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let n2 = NodeId("n2".to_owned());
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    cx.update(|window, cx| window.click("clicks-section", cx));
    for _ in 0..2 {
        cx.update(|window, cx| window.click("button-add", cx));
    }
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let node = &state.open_file().unwrap().graph.nodes[&n2];
            let pins: Vec<String> = state
                .registry
                .pins(node)
                .into_iter()
                .map(|pin| pin.name)
                .collect();
            assert_eq!(pins, ["run", "then", "b1", "b2"]);
            state.edit(true, cx, |file, registry| {
                let n3 = crate::canvas::add_node(file, registry, "core.reply", [0., 0.]);
                file.graph.edges.push(rustbot_core::Edge {
                    from: rustbot_core::PinRef {
                        node: n2.clone(),
                        pin: "b2".to_owned(),
                    },
                    to: rustbot_core::PinRef {
                        node: n3,
                        pin: "run".to_owned(),
                    },
                });
            });
        });
    });
    let graph = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| state.read(cx).open_file().unwrap().graph.clone())
    };
    assert_eq!(graph(cx).edges.len(), 2);
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    cx.update(|window, cx| window.click(("button-remove", 1_usize), cx));
    let after = graph(cx);
    assert_eq!(
        after.nodes[&n2].props["buttons"].as_array().unwrap().len(),
        1
    );
    assert_eq!(after.edges.len(), 1, "the wire from b2 went with it");

    // "private" is the first switch, "only_author" the second.
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    cx.update(|window, cx| window.click(("prop-check", 1_usize), cx));
    let props = graph(cx).nodes[&n2].props.clone();
    assert_eq!(props["only_author"], serde_json::Value::Bool(true));
    assert_eq!(props["not_yours"], crate::i18n::t("not-yours-default"));

    // One undo for the switch and its answer, one for the removal.
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.undo(false, cx);
            state.undo(false, cx);
        });
        window.render_frame(cx);
    });
    let back = graph(cx);
    assert_eq!(back.nodes[&n2].props.get("only_author"), None);
    assert_eq!(
        back.nodes[&n2].props["buttons"].as_array().unwrap().len(),
        2
    );
    assert_eq!(back.edges.len(), 2);
}

#[gpui_kit::test]
fn a_field_edits_the_node_and_follows_undo(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| {
            app.selected_node = Some(NodeId("n2".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    cx.update(|window, cx| {
        let field = properties.read(cx).fields[0].input.clone();
        field.focus(window, cx);
        window.render_frame(cx);
    });
    cx.update(|window, cx| window.press("end", cx));
    cx.update(|window, cx| window.input(" Hi", cx));
    let content = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            file.graph.nodes[&NodeId("n2".to_owned())].props["content"].clone()
        })
    };
    assert_eq!(content(cx), "Pong, {user.name}! Hi");

    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.undo(false, cx));
        window.render_frame(cx);
    });
    assert_eq!(content(cx), "Pong, {user.name}!");
    let shown = cx.read(|cx| properties.read(cx).fields[0].input.value(cx));
    assert_eq!(shown.as_str(), "Pong, {user.name}!");
}

/// "New variable…" makes a variable under a valid, free name and picks it; its
/// settings show under the list, and a number refuses a starting text (D-109).
#[gpui_kit::test]
fn memory_variables_are_made_in_the_node(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, cx| {
            app.edit(false, cx, |file, registry| {
                crate::canvas::add_node(file, registry, "core.memory_change", [0., 0.]);
            });
            app.selected_node = Some(NodeId("n3".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let labels = cx.read(|cx| properties.read(cx).pickers[0].labels.clone());
    assert_eq!(labels, [crate::i18n::t("memory-new")]);
    // Escape gives up, also with a name typed in.
    cx.update(|window, cx| {
        properties.update(cx, |this, cx| this.pick(0, 0, window, cx));
        window.render_frame(cx);
    });
    cx.update(|window, cx| {
        window.input("gold", cx);
        window.press("escape", cx);
    });
    assert!(cx.read(|cx| properties.read(cx).new_memory.is_none()));
    for (name, error) in [("XP", true), ("xp", false)] {
        cx.update(|window, cx| {
            properties.update(cx, |this, cx| this.pick(0, 0, window, cx));
            window.render_frame(cx);
        });
        cx.update(|window, cx| {
            window.input(name, cx);
            window.press("enter", cx);
        });
        let failed = cx.read(|cx| {
            let new = properties.read(cx).new_memory.as_ref();
            new.is_some_and(|new| new.error.is_some())
        });
        assert_eq!(failed, error, "{name}");
    }
    cx.read(|cx| {
        let state = state.read(cx);
        let var = &state.project.manifest.memory[0];
        assert_eq!(
            (var.name.as_str(), var.ty),
            ("xp", rustbot_core::MemoryType::Number)
        );
        let node = &state.open_file().unwrap().graph.nodes[&NodeId("n3".to_owned())];
        assert_eq!(node.props["variable"], "xp");
    });
    assert!(cx.read(|cx| properties.read(cx).memory.is_some()));

    let initial = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| state.read(cx).project.manifest.memory[0].initial.clone())
    };
    cx.update(|window, cx| {
        let field = properties.read(cx).memory.as_ref().unwrap().initial.clone();
        field.update(cx, |input, cx| input.focus(window, cx));
        window.render_frame(cx);
    });
    cx.update(|window, cx| window.input("5", cx));
    assert_eq!(initial(cx), "5");
    cx.update(|window, cx| window.input("x", cx));
    assert_eq!(initial(cx), "5");
    assert!(cx.read(|cx| properties.read(cx).memory.as_ref().unwrap().bad_initial));

    // As a text, what was no number is fine; as a number again, it goes.
    for (ty, value) in [("type-text", "5x"), ("type-number", "")] {
        cx.update(|_, cx| {
            let list = properties.read(cx).memory.as_ref().unwrap().ty.clone();
            let label = crate::i18n::t(ty).into();
            list.update(cx, |_, cx| {
                cx.emit(gpui_kit::component::select::SelectEvent::Confirm(Some(
                    label,
                )));
            });
        });
        cx.run_until_parked();
        assert_eq!(initial(cx), value);
        assert!(!cx.read(|cx| properties.read(cx).memory.as_ref().unwrap().bad_initial));
    }

    // Another language makes the fields again: a list's choices are known by their words.
    let list = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| properties.read(cx).memory.as_ref().unwrap().ty.entity_id())
    };
    let before = list(cx);
    state.update(cx, |_, cx| cx.notify());
    assert_eq!(list(cx), before);
    properties.update(cx, |this, _| this.language = "other");
    state.update(cx, |_, cx| cx.notify());
    assert_ne!(list(cx), before);

    // A node without a variable has no settings to show.
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.selected_node = Some(NodeId("n1".to_owned()));
            cx.notify();
        });
    });
    assert!(cx.read(|cx| properties.read(cx).memory.is_none()));
}

/// "+ Add field" adds text fields with free names, up to 5; typing and the switches
/// write them, and "Remove" takes one out (D-112).
#[gpui_kit::test]
fn form_fields_are_edited_in_the_form(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, cx| {
            app.edit(false, cx, |file, registry| {
                crate::canvas::add_node(file, registry, "core.show_form", [0., 0.]);
            });
            app.selected_node = Some(NodeId("n3".to_owned()));
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let fields = |cx: &mut gpui_kit::VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            rustbot_core::registry::FormField::list(
                file.graph.nodes[&NodeId("n3".to_owned())]
                    .props
                    .get("fields"),
            )
        })
    };
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    for _ in 0..6 {
        cx.update(|window, cx| {
            window.click("field-add", cx);
            window.render_frame(cx);
        });
    }
    let names: Vec<String> = fields(cx).into_iter().map(|field| field.name).collect();
    assert_eq!(names, ["field1", "field2", "field3", "field4", "field5"]);
    assert!(fields(cx)[0].required);

    cx.update(|window, cx| {
        let input = properties.read(cx).form_fields[0].name.clone();
        input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        window.render_frame(cx);
    });
    cx.update(|window, cx| window.input("reason", cx));
    cx.update(|window, cx| {
        window.click(("field-long", 0_usize), cx);
        window.click(("field-remove", 4_usize), cx);
        window.render_frame(cx);
    });
    let first = &fields(cx)[0];
    assert_eq!((first.name.as_str(), first.long), ("reason", true));
    assert_eq!(fields(cx).len(), 4);
    assert_eq!(cx.read(|cx| properties.read(cx).form_fields.len()), 4);
}

/// The test server the guide picked shows in the bot settings, and leaving its field does
/// not write back what the form held before.
#[gpui_kit::test]
fn the_guide_s_test_server_stays(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    let toolchain =
        rustbot_toolchain::Toolchain::in_folders(dir.path().join("data"), dir.path().join("cache"));
    let bot_dir = toolchain.bot_dir(&project);
    cx.update(gpui_kit::init);
    let mut state = None;
    let (properties, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        app.update(cx, |app, _| {
            app.toolchain = Some(toolchain);
            app.bot_selected = true;
        });
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let leave_field = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| {
            let field = properties.read(cx).bot.as_ref().unwrap().server.clone();
            field.update(cx, |input, cx| input.focus(window, cx));
            window.render_frame(cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.blur(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    };
    let kept = || rustbot_runner::test_server(&bot_dir).unwrap();
    let id = "123456789012345678";
    rustbot_runner::set_test_server(&bot_dir, Some(id)).unwrap();
    // The form was made before, and nobody told it.
    leave_field(cx);
    assert_eq!(kept().as_deref(), Some(id));
    state.update(cx, |_, cx| cx.emit(crate::state::BotKept));
    cx.run_until_parked();
    cx.read(|cx| {
        let bot = properties.read(cx).bot.as_ref().unwrap();
        assert_eq!(bot.server.read(cx).value().as_ref(), id);
    });
    // An emptied field still removes it.
    cx.update(|window, cx| {
        let field = properties.read(cx).bot.as_ref().unwrap().server.clone();
        field.update(cx, |input, cx| input.set_value("", window, cx));
    });
    leave_field(cx);
    assert_eq!(kept(), None);
}

/// The form can be drawn after a change and before it hears of it: its node may be gone,
/// or have fewer options and buttons, or no memory variable any longer.
#[gpui_kit::test]
fn a_form_drawn_before_it_hears_of_a_change(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    project.manifest.memory.push(rustbot_core::MemoryVar {
        name: "xp".to_owned(),
        ty: rustbot_core::MemoryType::Number,
        scope: rustbot_core::MemoryScope::Member,
        initial: String::new(),
    });
    let id = |id: &str| NodeId(id.to_owned());
    let nodes = &mut project.graphs[0].graph.nodes;
    let set = |node: &mut rustbot_core::Node, prop: &str, value: serde_json::Value| {
        node.props.insert(prop.to_owned(), value);
    };
    let option = serde_json::json!([{ "name": "who", "type": "text", "description": "Who" }]);
    set(nodes.get_mut(&id("n1")).unwrap(), "options", option);
    let button = serde_json::json!([{ "id": "b1", "label": "Go" }]);
    set(nodes.get_mut(&id("n2")).unwrap(), "buttons", button);
    let memory = serde_json::json!({ "type": "core.memory_set", "props": { "variable": "xp" } });
    nodes.insert(id("n3"), serde_json::from_value(memory).unwrap());

    cx.update(gpui_kit::init);
    let mut state = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        state = Some(app.clone());
        Properties::new(app, window, cx)
    });
    let state = state.unwrap();
    let draw = |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
        window.refresh();
        window.render_frame(cx);
    };
    for node in ["n1", "n2", "n3"] {
        for gone in [false, true] {
            state.update(cx, |state, cx| state.show_node(0, Some(id(node)), cx));
            cx.update(draw);
            cx.update(|window, cx| {
                state.update(cx, |state, cx| {
                    state.project.manifest.memory.clear();
                    state.edit(true, cx, |file, _| {
                        if gone {
                            file.graph.nodes.remove(&id(node));
                        } else {
                            file.graph.nodes.get_mut(&id(node)).unwrap().props.clear();
                        }
                    });
                });
                draw(window, cx);
            });
            cx.update(draw);
        }
    }
}
