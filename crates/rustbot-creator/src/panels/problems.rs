//! Problems in the project's graphs, in the bottom panel.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use rustbot_core::registry::{
    CodeProblem, ComponentProblem, FormProblem, OptionProblem, Problem, ProblemKind,
};
use rustbot_core::template::TemplateError;

use crate::i18n::{t, t_with};
use crate::state::AppState;
use crate::summary::field_name;
use crate::ui::hint;

pub(crate) struct Problems {
    focus: FocusHandle,
    state: Entity<AppState>,
}

super::dock_panel!(Problems, "Problems", "panel-problems");

impl Problems {
    pub(crate) fn new(state: Entity<AppState>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            focus: cx.focus_handle(),
            state,
        }
    }
}

impl Render for Problems {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        // Problems block Run; warnings, after them, do not (D-085). A click shows the node
        // (D-090).
        let lines: Vec<(String, String, bool, usize, Option<rustbot_core::NodeId>)> = [false, true]
            .into_iter()
            .flat_map(|warning| {
                state
                    .project
                    .graphs
                    .iter()
                    .enumerate()
                    .flat_map(move |(ix, file)| {
                        let found = if warning {
                            state.registry.warnings(&file.graph)
                        } else {
                            state.registry.validate(&file.graph)
                        };
                        found.into_iter().map(move |problem| {
                            let kind = problem
                                .node
                                .as_ref()
                                .and_then(|node| file.graph.nodes.get(node))
                                .map(|node| node.kind.as_str());
                            let place = place(file, &problem, state);
                            let text = describe(&problem, kind);
                            (text, place, warning, ix, problem.node)
                        })
                    })
            })
            .collect();
        if lines.is_empty() {
            return super::placeholder(t("problems-empty"), cx).into_any_element();
        }
        let theme = cx.theme();
        let rows = lines.into_iter().enumerate();
        div()
            .id("problems")
            .size_full()
            .overflow_y_scroll()
            .p(px(4.))
            .children(rows.map(|(row, (text, place, warning, graph, node))| {
                let state = self.state.clone();
                let (icon, color) = if warning {
                    (IconName::TriangleAlert, theme.warning)
                } else {
                    (IconName::CircleX, theme.danger)
                };
                h_flex()
                    .id(("problem", row))
                    .test_support()
                    .items_start()
                    .gap(px(8.))
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(4.))
                    // Tab goes from row to row, and Enter opens one.
                    .tab_index(0)
                    .focus_visible(|line| line.bg(theme.list_active))
                    .hover(|line| line.bg(theme.list_hover))
                    .on_click(move |_, _, cx| {
                        let node = node.clone();
                        state.update(cx, |state, cx| state.show_node(graph, node, cx));
                    })
                    .child(Icon::new(icon).size(px(14.)).mt(px(3.)).text_color(color))
                    .child(div().flex_1().min_w_0().child(text))
                    .child(hint(place, cx).pt(px(1.)))
            }))
            .into_any_element()
    }
}

/// Where a problem is: its graph, as the project tree names it, and its node by its title
/// (D-222), not its ID.
fn place(file: &rustbot_core::GraphFile, problem: &Problem, state: &AppState) -> String {
    let graph = super::editor::graph_label(file);
    let node = problem.node.as_ref().map(|id| {
        file.graph.nodes.get(id).map_or_else(
            || id.to_string(),
            |node| super::editor::node_title(node, state.registry.get(&node.kind)),
        )
    });
    match node {
        // A command's own node is the graph.
        Some(node) if node != graph => format!("{graph} › {node}"),
        _ => graph,
    }
}

/// The problem in the app's language. Fields are named as their node of type `kind` shows
/// them (D-222).
#[allow(clippy::too_many_lines)] // one arm per problem
pub(crate) fn describe(problem: &Problem, kind: Option<&str>) -> String {
    let pin = |pin: &rustbot_core::PinRef| pin.to_string();
    let field = |prop: &String| kind.map_or_else(|| prop.clone(), |kind| field_name(kind, prop));
    match &problem.kind {
        ProblemKind::NoTrigger => t("problem-no-trigger"),
        ProblemKind::SeveralTriggers => t("problem-several-triggers"),
        // A node type of a plugin is `<plugin>.<name>` (D-194).
        ProblemKind::UnknownNodeType(kind) => match kind.split_once('.') {
            Some((plugin, _)) if plugin != "core" => t_with(
                "problem-plugin-missing",
                &[("type", kind), ("plugin", plugin)],
            ),
            _ => t_with("problem-unknown-node-type", &[("type", kind)]),
        },
        ProblemKind::UnknownPin(p) => t_with("problem-unknown-pin", &[("pin", &pin(p))]),
        ProblemKind::WrongDirection(p) => t_with("problem-wrong-direction", &[("pin", &pin(p))]),
        ProblemKind::KindMismatch { from, to } => t_with(
            "problem-kind-mismatch",
            &[("from", &pin(from)), ("to", &pin(to))],
        ),
        ProblemKind::SeveralSources(p) => t_with("problem-several-sources", &[("pin", &pin(p))]),
        ProblemKind::Loop => t("problem-loop"),
        ProblemKind::BadCommandName => t("problem-command-name"),
        ProblemKind::TooLong { prop, max } => t_with(
            "problem-too-long",
            &[("prop", &field(prop)), ("max", &max.to_string())],
        ),
        ProblemKind::BadUrl(prop) => t_with("problem-bad-url", &[("prop", &field(prop))]),
        ProblemKind::MissingProp(prop) => t_with("problem-missing-prop", &[("prop", &field(prop))]),
        ProblemKind::UnknownProp(prop) => t_with("problem-unknown-prop", &[("prop", &field(prop))]),
        ProblemKind::WrongPropType(prop) => {
            t_with("problem-wrong-prop-type", &[("prop", &field(prop))])
        }
        ProblemKind::BadTemplate { prop, error } => {
            let id = match error {
                TemplateError::Unclosed(_) => "problem-template-unclosed",
                TemplateError::Stray(_) => "problem-template-stray",
                TemplateError::Empty(_) => "problem-template-empty",
            };
            t_with(id, &[("prop", &field(prop))])
        }
        ProblemKind::UnknownVariable { prop, path } => t_with(
            "problem-unknown-variable",
            &[("prop", &field(prop)), ("path", path)],
        ),
        ProblemKind::WrongVariableType { prop, path } => t_with(
            "problem-variable-type",
            &[("prop", &field(prop)), ("path", path)],
        ),
        ProblemKind::NoReply => t("problem-no-reply"),
        ProblemKind::LateReply => t("problem-late-reply"),
        // "Reply" in an event: say what to use instead (D-094).
        ProblemKind::WrongTrigger { allowed } if allowed.iter().any(|a| a == "core.message") => {
            t("problem-reply-in-event")
        }
        ProblemKind::WrongTrigger { allowed } => {
            let names: Vec<String> = allowed
                .iter()
                .map(|a| super::editor::node_name(a))
                .collect();
            t_with("problem-wrong-trigger", &[("allowed", &names.join(", "))])
        }
        ProblemKind::PrivateOutsideCommand => t("problem-private-outside-command"),
        ProblemKind::EmptyMessage => t("problem-empty-message"),
        ProblemKind::BadColor(prop) => t_with("problem-bad-color", &[("prop", &field(prop))]),
        ProblemKind::AnyoneCanClick { permission } => t_with(
            "problem-anyone-can-click",
            &[(
                "permission",
                &crate::i18n::t_or(&format!("choice-permission-{permission}"), permission),
            )],
        ),
        ProblemKind::NoPermissionCheck { permission } => t_with(
            "problem-no-permission-check",
            &[(
                "permission",
                &crate::i18n::t_or(&format!("choice-permission-{permission}"), permission),
            )],
        ),
        ProblemKind::BadNumber { prop, max } => t_with(
            "problem-bad-number",
            &[("prop", &field(prop)), ("max", &max.to_string())],
        ),
        ProblemKind::BadComponent {
            prop,
            item,
            problem,
        } => {
            let id = match (prop.as_str(), problem) {
                (_, ComponentProblem::TooMany) => "problem-component-too-many",
                ("buttons", ComponentProblem::Label) => "problem-button-label",
                ("buttons", ComponentProblem::Url) => "problem-button-url",
                ("buttons", ComponentProblem::Id) => "problem-button-id",
                (_, ComponentProblem::Label) => "problem-menu-label",
                (_, _) => "problem-menu-id",
            };
            t_with(id, &[("item", &(item + 1).to_string())])
        }
        ProblemKind::OnlyAuthorWithoutUser => t("problem-only-author-without-user"),
        ProblemKind::NoEventMessage => t("problem-no-event-message"),
        ProblemKind::UnknownMemory(name) => t_with("problem-unknown-memory", &[("name", name)]),
        ProblemKind::BadForm { field, problem } => {
            let why = t(match problem {
                FormProblem::Title => "problem-form-title",
                FormProblem::Count => "problem-form-count",
                FormProblem::Name => "problem-form-name",
                FormProblem::Label => "problem-form-label",
                FormProblem::Placeholder => "problem-form-placeholder",
                FormProblem::Length => "problem-form-length",
            });
            match field {
                Some(field) => t_with(
                    "problem-form-field",
                    &[("field", &(field + 1).to_string()), ("why", &why)],
                ),
                None => why,
            }
        }
        ProblemKind::FormNotFirst => t("problem-form-not-first"),
        ProblemKind::ReplyAfterClosedForm => t("problem-reply-after-closed-form"),
        ProblemKind::MemoryNeedsServer => t("problem-memory-needs-server"),
        ProblemKind::MemoryNeedsUser => t("problem-memory-needs-user"),
        ProblemKind::NotANumber(prop) if prop == "variable" => t("problem-memory-not-number"),
        ProblemKind::NotANumber(prop) => t_with("problem-not-a-number", &[("prop", &field(prop))]),
        ProblemKind::RankingNotPerUser => t("problem-ranking-not-per-user"),
        ProblemKind::BadOption { option, problem } => {
            let id = match problem {
                OptionProblem::Name => "problem-option-name",
                OptionProblem::Duplicate => "problem-option-duplicate",
                OptionProblem::Description => "problem-option-description",
                OptionProblem::Type => "problem-option-type",
                OptionProblem::RequiredAfterOptional => "problem-option-order",
                OptionProblem::TooMany => "problem-option-too-many",
            };
            t_with(id, &[("option", &(option + 1).to_string())])
        }
        ProblemKind::BadCode { input, problem } => {
            let id = match problem {
                CodeProblem::Function => "problem-code-function",
                CodeProblem::Name => "problem-code-name",
                CodeProblem::Type => "problem-code-type",
                CodeProblem::Value => "problem-code-value",
            };
            let input = input.map_or_else(String::new, |input| (input + 1).to_string());
            t_with(id, &[("input", &input)])
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    use rustbot_core::NodeId;

    use super::Problems;
    use crate::state::AppState;

    /// Clicking a problem opens its graph, selects its node and asks the editor to show it
    /// (D-090).
    #[gpui_kit::test]
    fn clicking_a_problem_selects_its_node(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (_, cx) = cx.add_window_view(|_, cx| {
            let app = cx.new(|cx| AppState::new(project, cx));
            app.update(cx, |app, cx| {
                app.edit(false, cx, |file, _| {
                    let reply = file.graph.nodes.get_mut(&NodeId("n2".to_owned())).unwrap();
                    reply.props.insert("content".to_owned(), "".into());
                });
            });
            state = Some(app.clone());
            Problems::new(app, cx)
        });
        let state = state.unwrap();
        cx.update(|window, cx| window.click(("problem", 0_usize), cx));
        cx.read(|cx| {
            let state = state.read(cx);
            assert_eq!(state.selected_node, Some(NodeId("n2".to_owned())));
            assert_eq!((state.open_graph, state.reveal), (Some(0), 1));
        });
        // The same from the keyboard.
        state.update(cx, |state, _| state.selected_node = None);
        cx.update(|window, _| window.activate_window());
        cx.update(|window, cx| {
            window.focus_next(cx);
            window.render_frame(cx);
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        cx.read(|cx| {
            let state = state.read(cx);
            assert_eq!(state.selected_node, Some(NodeId("n2".to_owned())));
            assert_eq!(state.reveal, 2);
        });
    }
}
