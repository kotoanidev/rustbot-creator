use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Entity, MouseButton, TestAppContext, VisualTestContext, point, px,
};
use rustbot_core::{NodeId, PinRef};

use super::Editor;
use crate::state::AppState;

/// The editor alone in a window, on a new project's `/ping` graph: the slash command
/// `n1` at [80, 120] wired to the reply `n2` at [380, 120].
fn editor(
    cx: &mut TestAppContext,
) -> (Entity<AppState>, &mut VisualTestContext, tempfile::TempDir) {
    let (_, state, cx, dir) = editor_view(cx);
    (state, cx, dir)
}

/// [`editor`], with the editor itself.
fn editor_view(
    cx: &mut TestAppContext,
) -> (
    Entity<Editor>,
    Entity<AppState>,
    &mut VisualTestContext,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
    cx.update(gpui_kit::init);
    let mut state = None;
    let (editor, cx) = cx.add_window_view(|_, cx| {
        let app = cx.new(|cx| AppState::new(project, cx));
        state = Some(app.clone());
        Editor::new(app, cx)
    });
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    (editor, state.unwrap(), cx, dir)
}

/// Sends `event` to the window, then draws a frame.
fn send(cx: &mut VisualTestContext, event: impl gpui_kit::InputEvent) {
    cx.update(|window, cx| {
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(event), cx);
        window.render_frame(cx);
    });
}

/// Far out, a line's bar is about as long as its text, and stays inside the node
/// (D-227).
#[test]
fn bars_fit_the_node() {
    use crate::summary::Line;
    let text = |text: &str| Line::Text {
        label: None,
        text: text.to_owned(),
    };
    assert!((super::draw::bar_width(&text("Hi"), 200.) - 16.).abs() < f32::EPSILON);
    assert!((super::draw::bar_width(&text("Pong, friend"), 200.) - 72.).abs() < f32::EPSILON);
    assert!((super::draw::bar_width(&text(&"x".repeat(500)), 200.) - 180.).abs() < f32::EPSILON);
}

/// Problem marks are kept between frames, and follow a change to the graph.
#[gpui_kit::test]
fn marks_follow_a_change(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let marks = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let app = state.read(cx);
            editor.read(cx).marks(app, &app.open_file().unwrap().graph)
        })
    };
    assert!(marks(cx).is_empty());
    let n2 = rustbot_core::NodeId("n2".to_owned());
    let set = |content: &str, cx: &mut VisualTestContext| {
        let n2 = n2.clone();
        let content = serde_json::Value::from(content);
        state.update(cx, |state, cx| {
            state.edit(true, cx, |file, _| {
                file.graph
                    .nodes
                    .get_mut(&n2)
                    .unwrap()
                    .props
                    .insert("content".to_owned(), content);
            });
        });
    };
    set("", cx);
    assert_eq!(marks(cx).get(&n2), Some(&true));
    set("Pong!", cx);
    assert!(marks(cx).is_empty());
}

/// A wheel notch zooms around the pointer, a touchpad pans, and a pinch zooms (D-218).
#[gpui_kit::test]
fn the_wheel_zooms_and_the_touchpad_pans(cx: &mut TestAppContext) {
    use gpui_kit::{PinchEvent, ScrollDelta, ScrollEvent};
    let (editor, _state, cx, _dir) = editor_view(cx);
    let pointer = point(px(500.), px(300.));
    let under = editor.read_with(cx, |editor, _| editor.graph_point(pointer));
    send(
        cx,
        ScrollEvent {
            position: pointer,
            delta: ScrollDelta::Lines(point(0., 1.)),
            ..Default::default()
        },
    );
    editor.read_with(cx, |editor, _| {
        assert!(
            (editor.zoom - super::view::WHEEL_ZOOM).abs() < 1e-4,
            "{}",
            editor.zoom
        );
        let still = editor.graph_point(pointer);
        assert!((still[0] - under[0]).abs() < 0.01 && (still[1] - under[1]).abs() < 0.01);
    });
    let (zoom, pan) = editor.read_with(cx, |editor, _| (editor.zoom, editor.pan));
    send(
        cx,
        ScrollEvent {
            position: pointer,
            delta: ScrollDelta::Pixels(point(px(0.), px(-30.))),
            ..Default::default()
        },
    );
    editor.read_with(cx, |editor, _| {
        assert!((editor.zoom - zoom).abs() < 1e-6);
        assert_eq!(editor.pan, pan + point(px(0.), px(-30.)));
    });
    send(
        cx,
        PinchEvent {
            position: pointer,
            delta: 0.1,
            ..Default::default()
        },
    );
    editor.read_with(cx, |editor, _| {
        assert!((editor.zoom - zoom * 1.1).abs() < 1e-4);
    });
}

/// The middle button pans, and so does the left one while Space is held (D-219).
#[gpui_kit::test]
fn the_middle_button_and_space_pan(cx: &mut TestAppContext) {
    use gpui_kit::{
        KeyDownEvent, KeyUpEvent, Keystroke, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    };
    let (editor, state, cx, _dir) = editor_view(cx);
    let pan = editor.read_with(cx, |editor, _| editor.pan);
    let (from, to) = (point(px(600.), px(400.)), point(px(650.), px(420.)));
    send(
        cx,
        MouseDownEvent {
            button: MouseButton::Middle,
            position: from,
            click_count: 1,
            ..Default::default()
        },
    );
    send(
        cx,
        MouseMoveEvent {
            position: to,
            pressed_button: Some(MouseButton::Middle),
            ..Default::default()
        },
    );
    send(
        cx,
        MouseUpEvent {
            button: MouseButton::Middle,
            position: to,
            click_count: 1,
            ..Default::default()
        },
    );
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.pan, pan + point(px(50.), px(20.)));
    });
    // With Space held, dragging the slash command `n1` pans instead of moving it.
    let space = Keystroke::parse("space").unwrap();
    send(
        cx,
        KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        },
    );
    let pan = editor.read_with(cx, |editor, _| editor.pan);
    let on_n1 = point(px(150.), px(135.)) + point(px(50.), px(20.));
    cx.update(|window, cx| window.drag(on_n1, on_n1 + point(px(100.), px(100.)), cx));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.pan, pan + point(px(100.), px(100.)));
    });
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.layout.nodes[&id("n1")], [80., 120.]);
    });
    send(cx, KeyUpEvent { keystroke: space });
    editor.read_with(cx, |editor, _| assert!(!editor.space));
}

/// A left press and release at `at`, with Shift if `shift`.
fn click(cx: &mut VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>, shift: bool) {
    let modifiers = gpui_kit::Modifiers {
        shift,
        ..Default::default()
    };
    send(
        cx,
        gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers,
            click_count: 1,
            first_mouse: false,
        },
    );
    send(
        cx,
        gpui_kit::MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers,
            click_count: 1,
        },
    );
    // Shift is let go again, as the window learns it from mouse events.
    send(cx, gpui_kit::ModifiersChangedEvent::default());
}

/// Shift+click and a Shift+drag box select several nodes, which move, undo and are
/// deleted together (D-220).
#[gpui_kit::test]
fn several_nodes_are_selected_moved_and_deleted(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let (on_n1, on_n2) = (point(px(150.), px(135.)), point(px(450.), px(135.)));
    click(cx, on_n1, false);
    click(cx, on_n2, true);
    let selection =
        |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.selection.clone());
    assert_eq!(selection(cx), [id("n1"), id("n2")].into());
    cx.read(|cx| assert_eq!(state.read(cx).selected_node, Some(id("n2"))));
    cx.update(|window, cx| window.drag(on_n1, on_n1 + point(px(100.), px(50.)), cx));
    let at = |node: &str, cx: &mut VisualTestContext| {
        cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id(node)])
    };
    // 120 + 50 snaps to 180, and n2 keeps its place beside n1.
    assert_eq!((at("n1", cx), at("n2", cx)), ([180., 180.], [480., 180.]));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!((at("n1", cx), at("n2", cx)), ([80., 120.], [380., 120.]));
    // A click on empty canvas clears the selection; a box selects both again.
    click(cx, point(px(700.), px(500.)), false);
    assert!(selection(cx).is_empty());
    let shift = gpui_kit::Modifiers {
        shift: true,
        ..Default::default()
    };
    let (from, to) = (point(px(50.), px(100.)), point(px(700.), px(300.)));
    send(
        cx,
        gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            modifiers: shift,
            click_count: 1,
            first_mouse: false,
        },
    );
    send(
        cx,
        gpui_kit::MouseMoveEvent {
            position: to,
            pressed_button: Some(MouseButton::Left),
            modifiers: shift,
        },
    );
    send(
        cx,
        gpui_kit::MouseUpEvent {
            button: MouseButton::Left,
            position: to,
            modifiers: shift,
            click_count: 1,
        },
    );
    send(cx, gpui_kit::ModifiersChangedEvent::default());
    assert_eq!(selection(cx), [id("n1"), id("n2")].into());
    cx.read(|cx| assert_eq!(state.read(cx).selected_node, None));
    cx.update(|window, cx| window.press("delete", cx));
    cx.read(|cx| assert!(state.read(cx).open_file().unwrap().graph.nodes.is_empty()));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    cx.read(|cx| assert_eq!(state.read(cx).open_file().unwrap().graph.nodes.len(), 2));
}

/// Ctrl+A, Ctrl+C and Ctrl+V paste at the pointer, leaving the trigger out, and
/// Ctrl+D duplicates beside (D-220).
#[gpui_kit::test]
fn copy_paste_and_duplicate(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    click(cx, point(px(700.), px(500.)), false);
    cx.update(|window, cx| {
        window.press("ctrl-a", cx);
        window.press("ctrl-c", cx);
    });
    send(
        cx,
        gpui_kit::MouseMoveEvent {
            position: point(px(600.), px(400.)),
            ..Default::default()
        },
    );
    cx.update(|window, cx| window.press("ctrl-v", cx));
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.graph.nodes[&id("n3")].kind, "core.reply");
        assert_eq!(file.layout.nodes[&id("n3")], [600., 400.]);
        assert!(!file.graph.nodes.contains_key(&id("n4")));
    });
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.selection, [id("n3")].into());
    });
    cx.update(|window, cx| window.press("ctrl-d", cx));
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.layout.nodes[&id("n4")], [640., 440.]);
        assert_eq!(state.read(cx).selected_node, Some(id("n4")));
    });
}

/// The zoom buttons and Ctrl+=, Ctrl+− and Ctrl+0 zoom around the middle, and the
/// arrow keys move the selected node or the view (D-220).
#[gpui_kit::test]
fn zoom_buttons_shortcuts_and_arrows(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let zoom = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.zoom);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    cx.update(|window, cx| window.click("zoom-in", cx));
    assert!(near(zoom(cx), super::view::BUTTON_ZOOM));
    cx.update(|window, cx| window.click("zoom-reset", cx));
    assert!(near(zoom(cx), 1.));
    click(cx, point(px(150.), px(135.)), false);
    cx.update(|window, cx| window.press("ctrl-=", cx));
    assert!(near(zoom(cx), super::view::BUTTON_ZOOM));
    cx.update(|window, cx| window.press("ctrl-0", cx));
    assert!(near(zoom(cx), 1.));
    cx.update(|window, cx| window.press("ctrl--", cx));
    assert!(near(zoom(cx), 1. / super::view::BUTTON_ZOOM));
    cx.update(|window, cx| window.press("ctrl-0", cx));
    // n1 is selected: the arrows move it by a grid step, or five with Shift.
    cx.update(|window, cx| {
        window.press("right", cx);
        window.press("shift-down", cx);
    });
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.layout.nodes[&id("n1")], [100., 220.]);
    });
    click(cx, point(px(700.), px(500.)), false);
    let pan = editor.read_with(cx, |editor, _| editor.pan);
    cx.update(|window, cx| window.press("left", cx));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.pan, pan + point(px(60.), px(0.)));
    });
}

/// A glide eases the zoom from one value to the other in log scale, and keeps the
/// graph point it slides to under its canvas point (D-220).
#[test]
fn a_glide_eases_and_keeps_its_point() {
    let glide = super::view::Glide {
        start: std::time::Instant::now(),
        zoom: (1., 2.),
        at: ([0., 0.], [100., 50.]),
        on: point(px(300.), px(200.)),
    };
    let (zoom, pan) = glide.at(0.);
    assert!((zoom - 1.).abs() < 1e-6);
    assert_eq!(pan, point(px(300.), px(200.)));
    let (zoom, pan) = glide.at(1.);
    assert!((zoom - 2.).abs() < 1e-5);
    assert_eq!(pan, point(px(100.), px(100.)));
    // Eased out: well past half the way at half the time.
    let (zoom, _) = glide.at(0.5);
    assert!(zoom > 2f32.powf(0.8) && zoom < 2., "{zoom}");
}

/// A node held near the canvas's edge scrolls the canvas and moves along, until it is
/// let go (D-220).
#[gpui_kit::test]
fn a_drag_at_the_edge_scrolls(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let width = cx.update(|window, _| window.viewport_size().width);
    let (on_n1, edge) = (point(px(150.), px(135.)), point(width - px(5.), px(135.)));
    send(
        cx,
        gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: on_n1,
            click_count: 1,
            ..Default::default()
        },
    );
    send(
        cx,
        gpui_kit::MouseMoveEvent {
            position: edge,
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        },
    );
    let (pan, x) = (
        editor.read_with(cx, |editor, _| editor.pan),
        cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")][0]),
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    let scrolled = editor.read_with(cx, |editor, _| editor.pan);
    assert!(scrolled.x < pan.x - px(100.), "{pan:?} {scrolled:?}");
    let moved = cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")][0]);
    assert!(moved > x + 100., "{x} {moved}");
    send(
        cx,
        gpui_kit::MouseUpEvent {
            button: MouseButton::Left,
            position: edge,
            click_count: 1,
            ..Default::default()
        },
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| assert_eq!(editor.pan, scrolled));
}

/// A double click on empty canvas opens the node list there (D-215).
#[gpui_kit::test]
fn a_double_click_adds_a_node(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    let at = point(px(700.), px(400.));
    cx.update(|window, cx| {
        for click_count in 1..=2 {
            let down = gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: gpui_kit::Modifiers::default(),
                click_count,
                first_mouse: false,
            };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
            let up = gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: gpui_kit::Modifiers::default(),
                click_count,
            };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(up), cx);
            window.render_frame(cx);
        }
    });
    let reply = super::node_name("core.reply");
    cx.update(|window, cx| window.input(&reply, cx));
    cx.update(|window, cx| window.press("enter", cx));
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.graph.nodes[&id("n3")].kind, "core.reply");
    });
}

/// Ctrl+wheel keeps the graph point under the pointer still, and F shows the whole
/// graph (D-215).
#[gpui_kit::test]
fn zoom_and_fit(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let pointer = point(px(300.), px(200.));
    editor.update(cx, |editor, _| {
        let before = editor.graph_point(pointer);
        editor.zoom_at(1.5, pointer);
        let after = editor.graph_point(pointer);
        assert!((before[0] - after[0]).abs() < 0.01, "{before:?} {after:?}");
        assert!((before[1] - after[1]).abs() < 0.01, "{before:?} {after:?}");
        assert!((editor.zoom - 1.5).abs() < 1e-6);
    });
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.edit(false, cx, |file, _| {
                file.layout.nodes.insert(id("n2"), [4000., 3000.]);
            });
        });
        window.render_frame(cx);
        window.drag(point(px(5.), px(5.)), point(px(5.), px(5.)), cx);
        window.press("f", cx);
    });
    editor.update(cx, |editor, cx| {
        let view = editor.view.get();
        let [left, top] = editor.graph_point(view.origin);
        let [right, bottom] =
            editor.graph_point(view.origin + point(view.size.width, view.size.height));
        let state = editor.state.read(cx);
        let [l, t, r, b] =
            super::view::bounds(state.open_file().unwrap(), &state.registry).unwrap();
        assert!(left <= l && top <= t && right >= r && bottom >= b);
        assert!(editor.zoom < 1.);
    });
}

fn id(id: &str) -> NodeId {
    NodeId(id.to_owned())
}

/// A problem marks its node red, a warning yellow, and a problem wins (D-090).
#[test]
fn problems_and_warnings_mark_their_nodes() {
    let graph: rustbot_core::Graph = serde_json::from_value(serde_json::json!({
        "schema": 1,
        "nodes": {
            "n1": { "type": "core.slash_command", "props": {
                "name": "ban", "description": "Bans", "options": [
                    { "name": "cel", "type": "user", "description": "Who" } ] } },
            "n2": { "type": "core.ban", "props": {
                "user": "option.cel", "delete_messages": "none" } },
            "n3": { "type": "core.kick", "props": { "user": "option.cel", "reason": "{nope}" } }
        },
        "edges": [
            { "from": "n1.then", "to": "n2.run" },
            { "from": "n2.then", "to": "n3.run" }
        ]
    }))
    .unwrap();
    let marks = super::draw::marks(&rustbot_core::Registry::with_core(), &graph);
    // n1 may not reply, n2 has no permission check, n3 has both and a bad variable.
    assert_eq!(
        marks.into_iter().collect::<Vec<_>>(),
        [(id("n1"), false), (id("n2"), false), (id("n3"), true)]
    );
}

/// Showing a node from Problems centres it, so a click in the middle hits it (D-090).
#[gpui_kit::test]
fn a_shown_node_is_centred(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    cx.update(|window, cx| {
        state.update(cx, |state, cx| state.show_node(0, Some(id("n1")), cx));
        window.render_frame(cx);
        let size = window.viewport_size();
        let middle = point(size.width / 2., size.height / 2.);
        window.drag(middle, middle, cx);
    });
    cx.read(|cx| assert_eq!(state.read(cx).selected_node, Some(id("n1"))));
    // Without a request, clicking the middle again hits empty canvas only if it moved.
    cx.update(|window, cx| {
        let size = window.viewport_size();
        window.drag(
            point(px(5.), size.height - px(5.)),
            point(px(5.), size.height - px(5.)),
            cx,
        );
    });
    cx.read(|cx| assert_eq!(state.read(cx).selected_node, None));
}

#[gpui_kit::test]
fn a_node_is_dragged(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    cx.update(|window, cx| {
        window.drag(point(px(150.), px(135.)), point(px(250.), px(235.)), cx);
    });
    cx.read(|cx| {
        let state = state.read(cx);
        assert_eq!(
            state.open_file().unwrap().layout.nodes[&id("n1")],
            [180., 220.]
        );
        assert_eq!(state.selected_node, Some(id("n1")));
    });
}

/// A dragged node snaps to the grid, unless Alt is held (D-220).
#[gpui_kit::test]
fn a_dragged_node_snaps_unless_alt_is_held(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    let at = |cx: &mut VisualTestContext| {
        cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")])
    };
    cx.update(|window, cx| {
        window.drag(point(px(150.), px(135.)), point(px(157.), px(149.)), cx);
    });
    assert_eq!(at(cx), [80., 140.]);
    let alt = gpui_kit::Modifiers {
        alt: true,
        ..Default::default()
    };
    let (from, to) = (point(px(150.), px(155.)), point(px(157.), px(162.)));
    send(
        cx,
        gpui_kit::MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            modifiers: alt,
            click_count: 1,
            first_mouse: false,
        },
    );
    send(
        cx,
        gpui_kit::MouseMoveEvent {
            position: to,
            pressed_button: Some(MouseButton::Left),
            modifiers: alt,
        },
    );
    send(
        cx,
        gpui_kit::MouseUpEvent {
            button: MouseButton::Left,
            position: to,
            modifiers: alt,
            click_count: 1,
        },
    );
    assert_eq!(at(cx), [87., 147.]);
}

/// A wire pulled from the reply's `then` and dropped on empty canvas lists the nodes
/// that fit; typing narrows the list, and Enter adds the first and wires it.
#[gpui_kit::test]
fn a_dropped_wire_adds_a_wired_node(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    let then = point(
        px(380. + crate::canvas::WIDTH),
        px(120. + crate::canvas::HEADER / 2.),
    );
    cx.update(|window, cx| window.drag(then, point(px(700.), px(400.)), cx));
    let reply = super::node_name("core.reply");
    cx.update(|window, cx| window.input(&reply, cx));
    cx.update(|window, cx| window.press("enter", cx));
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.graph.nodes[&id("n3")].kind, "core.reply");
        let from = PinRef {
            node: id("n2"),
            pin: "then".to_owned(),
        };
        let to = PinRef {
            node: id("n3"),
            pin: "run".to_owned(),
        };
        assert!(
            file.graph
                .edges
                .iter()
                .any(|edge| edge.from == from && edge.to == to)
        );
    });
}

#[gpui_kit::test]
fn delete_then_undo_and_redo(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    let reply = point(px(450.), px(135.));
    cx.update(|window, cx| {
        window.pointer_down(reply, MouseButton::Left, cx);
        window.pointer_up(reply, MouseButton::Left, cx);
        window.press("delete", cx);
    });
    let count = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap().clone();
            (file.graph.nodes.len(), file.graph.edges.len())
        })
    };
    assert_eq!(count(cx), (1, 0));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!(count(cx), (2, 1));
    cx.update(|window, cx| window.press("ctrl-shift-z", cx));
    assert_eq!(count(cx), (1, 0));
}

/// A right click on a node selects it and opens its menu, which does what the shortcuts
/// do; Shift+F10 opens it too, and the keyboard goes back to the canvas (C-082).
#[gpui_kit::test]
fn a_node_s_menu_copies_unwires_and_deletes(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let right_click = |at, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.pointer_down(at, MouseButton::Right, cx);
            window.pointer_up(at, MouseButton::Right, cx);
        });
        cx.run_until_parked();
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
    };
    // The `nth` item that can be chosen now.
    let choose = |nth: usize, cx: &mut VisualTestContext| {
        for _ in 0..nth {
            cx.update(|window, cx| window.press("down", cx));
        }
        cx.update(|window, cx| window.press("enter", cx));
        cx.run_until_parked();
        cx.update(gpui_kit::test::TestWindowExt::render_frame);
        cx.read(|cx| assert!(editor.read(cx).menu.is_none()));
    };
    let count = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            (file.graph.nodes.len(), file.graph.edges.len())
        })
    };
    let reply = point(px(450.), px(135.));
    right_click(reply, cx);
    cx.read(|cx| assert_eq!(state.read(cx).selected_node, Some(id("n2"))));
    // Copy, Cut, Duplicate, Remove its wires, Delete: nothing was copied to paste yet.
    choose(3, cx);
    assert_eq!(count(cx), (3, 1));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!(count(cx), (2, 1));

    right_click(reply, cx);
    choose(1, cx);
    right_click(reply, cx);
    choose(3, cx);
    assert_eq!(count(cx), (3, 1));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    right_click(reply, cx);
    choose(5, cx);
    assert_eq!(count(cx), (2, 0));
    cx.update(|window, cx| window.press("ctrl-z", cx));

    cx.update(|window, cx| window.press("shift-f10", cx));
    cx.run_until_parked();
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    choose(6, cx);
    assert_eq!(count(cx), (1, 0));
    // With nothing selected there is no menu, and Escape closes one that is open.
    cx.update(|window, cx| window.press("shift-f10", cx));
    cx.read(|cx| assert!(editor.read(cx).menu.is_none()));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    right_click(reply, cx);
    cx.read(|cx| assert!(editor.read(cx).menu.is_some()));
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();
    cx.read(|cx| assert!(editor.read(cx).menu.is_none()));
}

/// A right-click opens the full list; typing filters it.
#[gpui_kit::test]
fn a_right_click_lists_and_searches_nodes(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    let at = point(px(600.), px(450.));
    cx.update(|window, cx| {
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
        window.render_frame(cx);
    });
    // Triggers are not offered: a graph has its own (D-091).
    cx.update(|window, cx| window.input("compare", cx));
    cx.update(|window, cx| window.press("enter", cx));
    cx.read(|cx| {
        let file = state.read(cx).open_file().unwrap();
        assert_eq!(file.graph.nodes[&id("n3")].kind, "core.compare");
        assert_eq!(file.graph.edges.len(), 1);
    });
}

/// Escape closes the list at once, and the keyboard is the canvas's again. The down
/// arrow goes to the next node, and a deleted trigger can be added again.
#[gpui_kit::test]
fn the_list_is_used_by_keyboard(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    let open = |cx: &mut VisualTestContext| {
        let at = point(px(600.), px(450.));
        cx.update(|window, cx| {
            window.pointer_down(at, MouseButton::Right, cx);
            window.pointer_up(at, MouseButton::Right, cx);
            window.render_frame(cx);
        });
    };
    let kinds = |cx: &mut VisualTestContext| -> Vec<String> {
        cx.read(|cx| {
            let file = state.read(cx).open_file().unwrap();
            let nodes = file.graph.nodes.values();
            nodes.map(|node| node.kind.clone()).collect()
        })
    };
    open(cx);
    cx.update(|window, cx| window.input("compare", cx));
    cx.update(|window, cx| window.press("escape", cx));
    editor.read_with(cx, |editor, _| assert!(editor.picker.is_none()));
    cx.update(|window, cx| window.press("ctrl-a", cx));
    cx.update(|window, cx| window.press("ctrl-x", cx));
    assert_eq!(kinds(cx), ["core.slash_command"], "the trigger stays");
    cx.update(|window, cx| window.press("ctrl-a", cx));
    cx.update(|window, cx| window.press("delete", cx));
    assert_eq!(kinds(cx), [""; 0]);

    // The first group is then the triggers, of which a command has one.
    open(cx);
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(kinds(cx), ["core.slash_command"]);
    open(cx);
    cx.update(|window, cx| {
        window.press("down", cx);
        window.press("enter", cx);
    });
    let added = kinds(cx);
    assert_eq!(added.len(), 2);
    assert_ne!(added[1], "core.slash_command");
}

/// A click in which the pointer slips by a pixel selects the node and changes nothing: no
/// step of undo, and what was undone can still be redone.
#[gpui_kit::test]
fn a_click_that_slips_moves_nothing(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    state.update(cx, |state, cx| {
        state.edit(true, cx, |file, _| {
            file.layout.nodes.insert(id("n1"), [83., 127.]);
        });
        state.edit(true, cx, |file, _| {
            file.layout.nodes.insert(id("n2"), [400., 300.]);
        });
        state.undo(false, cx);
    });
    cx.update(|window, cx| {
        window.drag(point(px(150.), px(140.)), point(px(151.), px(141.)), cx);
    });
    cx.read(|cx| {
        let state = state.read(cx);
        assert_eq!(state.selected_node, Some(id("n1")));
        assert_eq!(
            state.open_file().unwrap().layout.nodes[&id("n1")],
            [83., 127.]
        );
        assert!(state.can_undo(true));
    });
}

/// The end of a wire taken off its input: let go there it goes back, on another input it
/// joins that one, and on empty canvas the wire is gone, without the node list.
#[gpui_kit::test]
fn a_wire_s_end_is_moved_or_dropped(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    state.update(cx, |state, cx| {
        state.edit(true, cx, |file, registry| {
            crate::canvas::add_node(file, registry, "core.reply", [380., 320.]);
        });
    });
    let wires = |cx: &mut VisualTestContext| -> Vec<(String, String)> {
        cx.read(|cx| {
            let edges = &state.read(cx).open_file().unwrap().graph.edges;
            edges
                .iter()
                .map(|edge| (edge.from.node.0.clone(), edge.to.node.0.clone()))
                .collect()
        })
    };
    let pair = |from: &str, to: &str| vec![(from.to_owned(), to.to_owned())];
    let run = |y: f32| point(px(380.), px(y + crate::canvas::HEADER / 2.));
    let drag = |cx: &mut VisualTestContext, from, to| {
        cx.update(|window, cx| {
            window.drag(from, to, cx);
            window.render_frame(cx);
        });
    };
    drag(cx, run(120.), point(px(376.), px(146.)));
    assert_eq!(wires(cx), pair("n1", "n2"));
    drag(cx, run(120.), run(320.));
    assert_eq!(wires(cx), pair("n1", "n3"));
    drag(cx, run(320.), point(px(300.), px(500.)));
    assert_eq!(wires(cx), []);
    editor.read_with(cx, |editor, _| assert!(editor.picker.is_none()));
    // Each was one step of undo.
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!(wires(cx), pair("n1", "n3"));
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!(wires(cx), pair("n1", "n2"));
}

/// The wires of the open graph, as `n1 n2`.
fn wires(state: &Entity<AppState>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.read(|cx| {
        let edges = &state.read(cx).open_file().unwrap().graph.edges;
        edges
            .iter()
            .map(|edge| format!("{} {}", edge.from.node.0, edge.to.node.0))
            .collect()
    })
}

/// [`editor_view`] with a second reply, `n3` at [380, 320], that nothing leads to.
fn two_replies(
    cx: &mut TestAppContext,
) -> (
    Entity<Editor>,
    Entity<AppState>,
    &mut VisualTestContext,
    tempfile::TempDir,
) {
    let (editor, state, cx, dir) = editor_view(cx);
    state.update(cx, |state, cx| {
        state.edit(true, cx, |file, registry| {
            crate::canvas::add_node(file, registry, "core.reply", [380., 320.]);
        });
    });
    (editor, state, cx, dir)
}

/// Where the command's and the first reply's outputs are, and the bodies of the replies.
const N1_THEN: [f32; 2] = [270., 135.];
const N2_THEN: [f32; 2] = [570., 135.];
const N2_BODY: [f32; 2] = [480., 160.];
const N3_BODY: [f32; 2] = [480., 340.];

fn drag(cx: &mut VisualTestContext, from: [f32; 2], to: [f32; 2]) {
    let at = |[x, y]: [f32; 2]| point(px(x), px(y));
    cx.update(|window, cx| {
        window.drag(at(from), at(to), cx);
        window.render_frame(cx);
    });
}

/// A wire pulled out of a wired output goes to the node it is dropped on, anywhere on it;
/// with Shift the old one stays too. Several nodes may lead to one (C-083).
#[gpui_kit::test]
fn a_wire_is_switched_to_another_node(cx: &mut TestAppContext) {
    let (_, state, cx, _dir) = two_replies(cx);
    drag(cx, N1_THEN, N3_BODY);
    assert_eq!(wires(&state, cx), ["n1 n3"]);
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!(wires(&state, cx), ["n1 n2"]);
    // Dropped where it is, on its own node or by its pin, nothing changes.
    for to in [N2_BODY, [150., 135.], [285., 140.]] {
        drag(cx, N1_THEN, to);
        assert_eq!(wires(&state, cx), ["n1 n2"]);
    }

    let shift = |on: bool, cx: &mut VisualTestContext| {
        let modifiers = gpui_kit::Modifiers {
            shift: on,
            ..gpui_kit::Modifiers::default()
        };
        cx.update(|window, cx| window.change_modifiers(modifiers, cx));
    };
    shift(true, cx);
    drag(cx, N1_THEN, N3_BODY);
    shift(false, cx);
    assert_eq!(wires(&state, cx), ["n1 n2", "n1 n3"]);
    drag(cx, N2_THEN, N3_BODY);
    assert_eq!(wires(&state, cx), ["n1 n2", "n1 n3", "n2 n3"]);
}

/// On empty canvas, a wire pulled out of a wired output asks for a node, which takes the
/// old one's place; Escape leaves the wire as it was.
#[gpui_kit::test]
fn a_wire_is_switched_to_a_new_node(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    drag(cx, N1_THEN, [300., 400.]);
    editor.read_with(cx, |editor, _| assert!(editor.picker.is_some()));
    cx.update(|window, cx| window.press("escape", cx));
    editor.read_with(cx, |editor, _| assert!(editor.picker.is_none()));
    assert_eq!(wires(&state, cx), ["n1 n2"]);
    drag(cx, N1_THEN, [300., 400.]);
    let reply = super::node_name("core.reply");
    cx.update(|window, cx| window.input(&reply, cx));
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(wires(&state, cx), ["n1 n3"]);
}

/// A click selects a wire and Delete removes it, a right click offers that, and either end
/// is taken near its pin (C-083).
#[gpui_kit::test]
fn a_wire_is_taken_by_itself(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = two_replies(cx);
    let middle = point(px(325.), px(137.));
    cx.update(|window, cx| {
        window.pointer_move(middle, None, cx);
        window.pointer_down(middle, MouseButton::Left, cx);
        window.pointer_up(middle, MouseButton::Left, cx);
    });
    editor.read_with(cx, |editor, _| {
        assert!(editor.wire.is_some() && editor.hover.is_some());
    });
    cx.update(|window, cx| window.press("delete", cx));
    assert_eq!(wires(&state, cx), [""; 0]);
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert_eq!(wires(&state, cx), ["n1 n2"]);

    cx.update(|window, cx| {
        window.pointer_down(middle, MouseButton::Right, cx);
        window.pointer_up(middle, MouseButton::Right, cx);
    });
    cx.run_until_parked();
    cx.update(gpui_kit::test::TestWindowExt::render_frame);
    editor.read_with(cx, |editor, _| assert!(editor.menu.is_some()));
    cx.update(|window, cx| window.press("down", cx));
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(wires(&state, cx), [""; 0]);
    cx.update(|window, cx| window.press("ctrl-z", cx));

    // The end at n2, then the one at n1, which goes to the output of the node it is on.
    drag(cx, [355., 135.], N3_BODY);
    assert_eq!(wires(&state, cx), ["n1 n3"]);
    let (a, b) = cx.read(|cx| {
        let app = state.read(cx);
        let file = app.open_file().unwrap();
        let edge = &file.graph.edges[0];
        let at = |pin| crate::canvas::pin_position(file, &app.registry, pin).unwrap();
        (at(&edge.from), at(&edge.to))
    });
    assert!(b[1] > a[1]);
    drag(cx, [a[0] + 18., a[1] + 2.], N2_BODY);
    assert_eq!(wires(&state, cx), ["n2 n3"]);
}

/// Drawn small, a pin is taken from as far on screen.
#[gpui_kit::test]
fn a_pin_is_easy_to_take_when_small(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = two_replies(cx);
    editor.update(cx, |editor, cx| {
        editor.zoom = 0.4;
        editor.pan = gpui_kit::Point::default();
        cx.notify();
    });
    let small = |[x, y]: [f32; 2]| [x * 0.4, y * 0.4];
    let [x, y] = small(N1_THEN);
    drag(cx, [x + 9., y + 3.], small(N3_BODY));
    assert_eq!(wires(&state, cx), ["n1 n3"]);
}

/// The node list of a wire closes when another graph opens, and a selection does not pass
/// to the graph that takes a deleted one's place.
#[gpui_kit::test]
fn nothing_passes_from_one_graph_to_another(cx: &mut TestAppContext) {
    let (editor, state, cx, _dir) = editor_view(cx);
    state.update(cx, |state, cx| {
        let command = rustbot_core::GraphKind::Command;
        state
            .add_graph(command, "kick", "core.slash_command", cx)
            .unwrap();
        state.show_node(0, None, cx);
    });
    let then = point(
        px(380. + crate::canvas::WIDTH),
        px(120. + crate::canvas::HEADER / 2.),
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.drag(then, point(px(700.), px(400.)), cx);
    });
    editor.read_with(cx, |editor, _| assert!(editor.picker.is_some()));
    state.update(cx, |state, cx| state.show_node(1, None, cx));
    editor.read_with(cx, |editor, _| assert!(editor.picker.is_none()));

    state.update(cx, |state, cx| state.show_node(0, None, cx));
    cx.update(|window, cx| {
        let focus = editor.read(cx).focus.clone();
        focus.focus(window, cx);
        window.render_frame(cx);
        window.press("ctrl-a", cx);
    });
    editor.read_with(cx, |editor, _| assert_eq!(editor.selection.len(), 2));
    state.update(cx, |state, cx| state.delete_graph(0, cx));
    editor.read_with(cx, |editor, _| assert!(editor.selection.is_empty()));
}

/// An arrow key held down is one step of undo.
#[gpui_kit::test]
fn a_held_arrow_is_one_step(cx: &mut TestAppContext) {
    let (state, cx, _dir) = editor(cx);
    click(cx, point(px(150.), px(135.)), false);
    for held in [false, true, true, true] {
        send(
            cx,
            gpui_kit::KeyDownEvent {
                keystroke: gpui_kit::Keystroke::parse("right").unwrap(),
                is_held: held,
                prefer_character_input: false,
            },
        );
    }
    let left = |cx: &mut VisualTestContext| {
        cx.read(|cx| state.read(cx).open_file().unwrap().layout.nodes[&id("n1")][0])
    };
    let moved = left(cx);
    assert!((moved - (80. + 4. * super::view::GRID)).abs() < f32::EPSILON);
    cx.update(|window, cx| window.press("ctrl-z", cx));
    assert!((left(cx) - 80.).abs() < f32::EPSILON);
}
