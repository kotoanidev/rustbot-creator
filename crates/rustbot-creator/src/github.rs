//! GitHub in the app (D-021, D-179–D-182): connecting with the device flow, the token in
//! the keyring, linking the project to a new or picked repository, and "Send".

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{App, AppContext as _, Entity, PromptLevel, Window};
use rustbot_github::{DeviceCode, Error, Github, Repository, Sent, SignIn};
use serde::{Deserialize, Serialize};

use crate::i18n::{t, t_with};
use crate::state::AppState;

/// GitHub as the open project sees it.
#[derive(Default)]
pub(crate) struct GitHub {
    token: Option<String>,
    /// The connected account's login.
    pub(crate) login: Option<String>,
    /// The code to type at GitHub while connecting.
    pub(crate) code: Option<DeviceCode>,
    /// The project's repository (D-182).
    pub(crate) link: Option<Link>,
    /// The user's repositories, listed for picking one.
    pub(crate) repositories: Vec<Repository>,
    /// A call to GitHub is under way.
    pub(crate) busy: bool,
    loaded: bool,
}

impl GitHub {
    pub(crate) fn connected(&self) -> bool {
        self.token.is_some()
    }
}

/// The project's repository and the commit sent to it last, kept in the project's data
/// folder (D-182). `sent` is `None` for a repository that was empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Link {
    pub(crate) repository: Repository,
    pub(crate) sent: Option<String>,
    /// Each send also deploys the bot to Cloudflare (D-183).
    #[serde(default)]
    pub(crate) cloudflare: bool,
}

fn link_path(state: &AppState) -> Option<PathBuf> {
    let toolchain = state.toolchain.as_ref()?;
    Some(toolchain.bot_dir(&state.project).join("github.json"))
}

fn read_link(path: &Path) -> Option<Link> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Keeps `link` in the state, and in the data folder when the app has one.
fn write_link(state: &mut AppState, link: Option<Link>) {
    let Some(path) = link_path(state) else {
        state.github.link = link;
        return;
    };
    let written = match &link {
        Some(link) => path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, serde_json::to_vec_pretty(link).unwrap_or_default())),
        None => match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    };
    if let Err(e) = written {
        state.log_error(t_with("github-failed", &[("error", &e.to_string())]));
    }
    state.github.link = link;
}

/// Reads the link, and the token from the keyring, the first time the bot settings show.
pub(crate) fn load(state: &Entity<AppState>, cx: &mut App) {
    let link = state.update(cx, |state, _| {
        if state.github.loaded {
            return None;
        }
        state.github.loaded = true;
        Some(link_path(state).and_then(|path| read_link(&path)))
    });
    let Some(link) = link else {
        return;
    };
    state.update(cx, |state, cx| {
        state.github.link = link;
        cx.notify();
    });
    let state = state.clone();
    cx.spawn(async move |cx| {
        // The keyring may be slow or ask to be unlocked.
        let token = cx
            .background_spawn(async { rustbot_secrets::github_token().ok().flatten() })
            .await;
        let Some(token) = token else {
            return;
        };
        let kept = token.clone();
        let login = cx
            .background_spawn(async move { Github::default().user(&kept) })
            .await;
        state.update(cx, |state, cx| {
            match login {
                Ok(login) => {
                    state.github.token = Some(token);
                    state.github.login = Some(login);
                }
                Err(Error::SignedOut) => forget(state),
                // Offline: still connected, by an unknown name for now.
                Err(_) => state.github.token = Some(token),
            }
            cx.notify();
        });
    })
    .detach();
}

/// The token stopped working, or the user disconnected.
fn forget(state: &mut AppState) {
    let _ = rustbot_secrets::delete_github_token();
    state.github.token = None;
    state.github.login = None;
    state.github.repositories.clear();
}

/// "Connect GitHub": the device flow (D-021). GitHub's page opens, and the code to type
/// shows in the app until the user has typed it.
pub(crate) fn connect(state: &Entity<AppState>, cx: &mut App) {
    if state.read(cx).github.busy {
        return;
    }
    state.update(cx, |state, cx| {
        state.github.busy = true;
        cx.notify();
    });
    let state = state.clone();
    cx.spawn(async move |cx| {
        let started = cx
            .background_spawn(async { Github::default().start_sign_in() })
            .await;
        let code = match started {
            Ok(code) => code,
            Err(e) => {
                state.update(cx, |state, cx| fail(state, &e, cx));
                return;
            }
        };
        let uri = code.verification_uri.clone();
        state.update(cx, |state, cx| {
            state.github.code = Some(code.clone());
            cx.open_url(&uri);
            cx.notify();
        });
        let mut interval = code.interval.max(1);
        let mut waited = 0;
        let outcome = loop {
            cx.background_executor()
                .timer(Duration::from_secs(interval))
                .await;
            waited += interval;
            if waited > code.expires_in {
                break Ok(SignIn::Expired);
            }
            let polled = code.clone();
            let answer = cx
                .background_spawn(async move { Github::default().poll_sign_in(&polled) })
                .await;
            match answer {
                Ok(SignIn::Waiting) => {}
                // The code still works once GitHub can be reached again.
                Err(error) if error.may_pass() => {}
                Ok(SignIn::SlowDown(seconds)) => interval = seconds,
                other => break other,
            }
        };
        let token = match outcome {
            Ok(SignIn::Token(token)) => token,
            Ok(SignIn::Denied) => {
                state.update(cx, |state, cx| end(state, Some(t("github-denied")), cx));
                return;
            }
            Ok(_) => {
                state.update(cx, |state, cx| end(state, Some(t("github-expired")), cx));
                return;
            }
            Err(e) => {
                state.update(cx, |state, cx| fail(state, &e, cx));
                return;
            }
        };
        let kept = token.clone();
        let stored = cx
            .background_spawn(async move {
                rustbot_secrets::set_github_token(&kept)
                    .map_err(|e| crate::ui::keyring_error(&e))?;
                Github::default().user(&kept).map_err(|e| e.to_string())
            })
            .await;
        state.update(cx, |state, cx| match stored {
            Ok(login) => {
                state.log(t_with("github-connected", &[("name", &login)]));
                state.github.token = Some(token);
                state.github.login = Some(login);
                end(state, None, cx);
            }
            Err(error) => {
                end(
                    state,
                    Some(t_with("github-failed", &[("error", &error)])),
                    cx,
                );
            }
        });
    })
    .detach();
}

/// The end of a call: no longer busy, and a failure logged.
fn end(state: &mut AppState, error: Option<String>, cx: &mut gpui_kit::Context<'_, AppState>) {
    state.github.busy = false;
    state.github.code = None;
    if let Some(error) = error {
        state.log_error(error);
    }
    cx.notify();
}

fn fail(state: &mut AppState, error: &Error, cx: &mut gpui_kit::Context<'_, AppState>) {
    let text = match error {
        Error::SignedOut => {
            forget(state);
            t("github-signed-out")
        }
        Error::Changed => t("github-changed"),
        Error::Missing => t("github-missing"),
        // A token from before D-187 cannot send the workflow.
        Error::Api { message, .. } if message.contains("workflow") => {
            forget(state);
            t("github-workflow-scope")
        }
        other => t_with("github-failed", &[("error", &other.to_string())]),
    };
    end(state, Some(text), cx);
}

/// "Disconnect": the token leaves the keyring. The project keeps its repository.
pub(crate) fn disconnect(state: &Entity<AppState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        forget(state);
        cx.notify();
    });
}

/// Runs `call` with the token on a background thread, then `done` with its answer.
fn call<T: Send + 'static>(
    state: &Entity<AppState>,
    cx: &mut App,
    call: impl FnOnce(&Github, &str) -> Result<T, Error> + Send + 'static,
    done: impl FnOnce(&mut AppState, T, &mut gpui_kit::Context<'_, AppState>) + 'static,
) {
    let token = {
        let github = &state.read(cx).github;
        if github.busy {
            return;
        }
        github.token.clone()
    };
    let Some(token) = token else {
        return;
    };
    state.update(cx, |state, cx| {
        state.github.busy = true;
        cx.notify();
    });
    let state = state.clone();
    cx.spawn(async move |cx| {
        let answer = cx
            .background_spawn(async move { call(&Github::default(), &token) })
            .await;
        state.update(cx, |state, cx| match answer {
            Ok(answer) => {
                done(state, answer, cx);
                end(state, None, cx);
            }
            Err(e) => fail(state, &e, cx),
        });
    })
    .detach();
}

/// Lists the user's repositories for picking one.
pub(crate) fn list(state: &Entity<AppState>, cx: &mut App) {
    call(state, cx, Github::repositories, |state, repositories, _| {
        state.github.repositories = repositories;
    });
}

/// Creates a repository named `name` and links the project to it (D-181).
pub(crate) fn create(state: &Entity<AppState>, name: String, private: bool, cx: &mut App) {
    if name.is_empty() {
        return;
    }
    call(
        state,
        cx,
        move |github, token| {
            let repository = github.create_repository(token, &name, private)?;
            // GitHub may make a new repository's first commit a moment after it answers,
            // and the link must start from that commit, or every send would be refused.
            let mut sent = github.head(token, &repository)?;
            for _ in 0..10 {
                if sent.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
                sent = github.head(token, &repository)?;
            }
            Ok(Link {
                repository,
                sent,
                cloudflare: false,
            })
        },
        |state, link, _| {
            state.log(t_with(
                "github-linked",
                &[("repository", &link.repository.full_name)],
            ));
            write_link(state, Some(link));
        },
    );
}

/// Links the project to `repository`. Its files are replaced at the next send, so a
/// repository with commits asks first.
pub(crate) fn pick(
    state: &Entity<AppState>,
    repository: Repository,
    window: &mut Window,
    cx: &mut App,
) {
    let picked = repository.clone();
    let token = state.read(cx).github.token.clone();
    let Some(token) = token else {
        return;
    };
    let state = state.clone();
    window
        .spawn(cx, async move |cx| {
            let head = cx
                .background_executor()
                .spawn(async move { Github::default().head(&token, &picked) })
                .await;
            let sent = match head {
                Ok(sent) => sent,
                Err(e) => {
                    let _ = cx.update(|_, cx| state.update(cx, |state, cx| fail(state, &e, cx)));
                    return;
                }
            };
            if sent.is_some() {
                let Ok(answer) = cx.update(|window, cx| {
                    let (yes, cancel) = (t("github-link"), t("cancel"));
                    window.prompt(
                        PromptLevel::Warning,
                        &t_with(
                            "github-replace-title",
                            &[("repository", &repository.full_name)],
                        ),
                        Some(&t("github-replace-detail")),
                        &[yes.as_str(), cancel.as_str()],
                        cx,
                    )
                }) else {
                    return;
                };
                if answer.await != Ok(0) {
                    return;
                }
            }
            let _ = cx.update(|_, cx| {
                state.update(cx, |state, cx| {
                    state.log(t_with(
                        "github-linked",
                        &[("repository", &repository.full_name)],
                    ));
                    state.github.repositories.clear();
                    write_link(
                        state,
                        Some(Link {
                            repository,
                            sent,
                            cloudflare: false,
                        }),
                    );
                    cx.notify();
                });
            });
        })
        .detach();
}

/// "Set up deploys": the Cloudflare account and token, and the bot token after the user
/// agrees, go into the repository's Actions secrets (D-184). Every send then deploys.
pub(crate) fn set_up_cloudflare(
    state: &Entity<AppState>,
    cloudflare_token: String,
    window: &mut Window,
    cx: &mut App,
) {
    let (Some(link), project) = ({
        let state = state.read(cx);
        (state.github.link.clone(), state.project.manifest.id)
    }) else {
        return;
    };
    if cloudflare_token.trim().is_empty() {
        state.update(cx, |state, cx| {
            state.log_error(t("cloudflare-token-missing"));
            cx.notify();
        });
        return;
    }
    let state = state.clone();
    window
        .spawn(cx, async move |cx| {
            let bot_token = cx
                .background_executor()
                .spawn(async move { rustbot_secrets::bot_token(project) })
                .await;
            let Ok(Some(bot_token)) = bot_token else {
                let _ = cx.update(|_, cx| {
                    state.update(cx, |state, cx| {
                        state.log_error(t("cloudflare-bot-token-missing"));
                        cx.notify();
                    });
                });
                return;
            };
            // The bot token leaves the PC only with consent (D-161, D-184).
            let Ok(answer) = cx.update(|window, cx| {
                let (yes, cancel) = (t("cloudflare-send-token"), t("cancel"));
                window.prompt(
                    gpui_kit::PromptLevel::Info,
                    &t("cloudflare-consent-title"),
                    Some(&t_with(
                        "cloudflare-consent-detail",
                        &[("repository", &link.repository.full_name)],
                    )),
                    &[yes.as_str(), cancel.as_str()],
                    cx,
                )
            }) else {
                return;
            };
            if answer.await != Ok(0) {
                return;
            }
            let repository = link.repository.clone();
            let cloudflare_token = cloudflare_token.trim().to_owned();
            // Cloudflare's answer is reported as Cloudflare's, never through GitHub's
            // errors, which could sign the user out of GitHub.
            let lookup = cloudflare_token.clone();
            let account = cx
                .background_executor()
                .spawn(async move { crate::cloudflare::account(&lookup) })
                .await;
            let account = match account {
                Ok(account) => account,
                Err(e) => {
                    let _ = cx.update(|_, cx| {
                        state.update(cx, |state, cx| {
                            state.log_error(t_with("cloudflare-failed", &[("error", &e)]));
                            cx.notify();
                        });
                    });
                    return;
                }
            };
            let _ = cx.update(|_, cx| {
                call(
                    &state,
                    cx,
                    move |github, token| {
                        for (name, value) in [
                            ("CLOUDFLARE_API_TOKEN", cloudflare_token.as_str()),
                            ("CLOUDFLARE_ACCOUNT_ID", account.as_str()),
                            ("DISCORD_TOKEN", bot_token.as_str()),
                        ] {
                            github.set_secret(token, &repository, name, value)?;
                        }
                        Ok(())
                    },
                    |state, (), _| {
                        let Some(mut link) = state.github.link.clone() else {
                            return;
                        };
                        link.cloudflare = true;
                        state.log(t("cloudflare-ready"));
                        write_link(state, Some(link));
                    },
                );
            });
        })
        .detach();
}

/// "Stop deploys": sends no longer carry the workflow. The bot on Cloudflare stays until
/// the user removes it there.
pub(crate) fn stop_cloudflare(state: &Entity<AppState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        if let Some(mut link) = state.github.link.clone() {
            link.cloudflare = false;
            state.log(t("cloudflare-stopped"));
            write_link(state, Some(link));
        }
        cx.notify();
    });
}

/// "Unlink": the project forgets its repository, which stays on GitHub as it is.
pub(crate) fn unlink(state: &Entity<AppState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        write_link(state, None);
        cx.notify();
    });
}

/// "Send": the project as one commit with `message` (D-181).
pub(crate) fn send(state: &Entity<AppState>, message: String, cx: &mut App) {
    state.update(cx, |state, cx| {
        cx.emit(crate::state::SaveCode);
        state.save_now();
    });
    // The code tabs save on `SaveCode` when this click's effects run, so `src/` is read
    // after them, not as it was before the user's last edits.
    let state = state.clone();
    cx.defer(move |cx| send_saved(&state, message, cx));
}

fn send_saved(state: &Entity<AppState>, message: String, cx: &mut App) {
    let (link, files) = {
        let state = state.read(cx);
        (state.github.link.clone(), files(state))
    };
    let Some(link) = link else {
        return;
    };
    let files = match files {
        Ok(files) => files,
        Err(error) => {
            state.update(cx, |state, cx| {
                state.log_error(error);
                cx.notify();
            });
            return;
        }
    };
    let message = if message.trim().is_empty() {
        t("github-message-default")
    } else {
        message
    };
    let repository = link.repository.clone();
    call(
        state,
        cx,
        move |github, token| {
            github.send(token, &repository, link.sent.as_deref(), &files, &message)
        },
        |state, sent, _| {
            let Some(mut link) = state.github.link.clone() else {
                return;
            };
            let name = link.repository.full_name.clone();
            match sent {
                Sent::Commit(commit) => {
                    state.log(t_with("github-sent", &[("repository", &name)]));
                    link.sent = Some(commit);
                    write_link(state, Some(link));
                }
                Sent::Unchanged(commit) => {
                    state.log(t_with("github-unchanged", &[("repository", &name)]));
                    link.sent = Some(commit);
                    write_link(state, Some(link));
                }
            }
        },
    );
}

/// What a send holds: the project's own parts only. `project.toml`, `.gitignore`, the
/// graphs, `generated/` as the graphs make it now with its `Cargo.lock`, and `src/`
/// without `.env` files, hidden folders or links. Paths use `/`.
fn files(state: &AppState) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let project = &state.project;
    let root = &project.root;
    let plain = |relative: &Path| -> Option<Vec<u8>> {
        let path = root.join(relative);
        let file = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
        file.then(|| fs::read(&path).ok()).flatten()
    };
    let mut files = BTreeMap::new();
    let mut add = |path: &Path, bytes: Vec<u8>| {
        let name = path
            .iter()
            .map(|part| part.to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        files.insert(name, bytes);
    };
    let manifest = plain(Path::new("project.toml"))
        .ok_or_else(|| t_with("github-failed", &[("error", "project.toml")]))?;
    add(Path::new("project.toml"), manifest);
    let gitignore = plain(Path::new(".gitignore")).unwrap_or_else(|| b"target/\n.env\n".to_vec());
    add(Path::new(".gitignore"), gitignore);
    // A link among the graphs refuses the send, as saving them does.
    let graphs = project
        .files_under(Path::new("graphs"), &[])
        .map_err(|e| t_with("github-failed", &[("error", &e.to_string())]))?;
    for graph in graphs {
        if let Some(bytes) = plain(&graph) {
            add(&graph, bytes);
        }
    }
    let output = rustbot_codegen::generate_with(project, &state.registry, &*state.plugins)
        .map_err(|_| t("github-graphs-invalid"))?;
    for (path, text) in output.files {
        add(&path, text.into_bytes());
    }
    let lock = Path::new("generated/Cargo.lock");
    let deploy = state
        .github
        .link
        .as_ref()
        .filter(|link| link.cloudflare)
        .map(|link| crate::cloudflare::deploy_files(project, &link.repository.default_branch));
    if let Some(bytes) = plain(lock) {
        add(lock, bytes);
    }
    for (path, bytes) in crate::export::user_code(&root.join("src")) {
        add(&path, bytes);
    }
    for (path, bytes) in deploy.into_iter().flatten() {
        add(&path, bytes);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};

    use crate::state::AppState;

    /// A send holds the project's own parts, and never a secret or a linked file.
    #[gpui_kit::test]
    fn a_send_holds_only_the_project_s_own_parts(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        let root = project.root.clone();
        std::fs::create_dir_all(root.join("src/.hidden")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
        std::fs::write(root.join("src/.env"), "TOKEN=x\n").unwrap();
        std::fs::write(root.join("src/.hidden/a.rs"), "").unwrap();
        std::fs::write(root.join(".env"), "TOKEN=x\n").unwrap();
        std::fs::write(root.join("notes.txt"), "mine\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hostname", root.join("src/host.rs")).unwrap();
        let state = cx.new(|cx| AppState::new(project, cx));
        let files = cx.read(|cx| super::files(state.read(cx))).unwrap();
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        for expected in [
            ".gitignore",
            "project.toml",
            "graphs/commands/ping.json",
            "generated/Cargo.toml",
            "generated/src/main.rs",
            "src/lib.rs",
        ] {
            assert!(names.contains(&expected), "{expected} in {names:?}");
        }
        for name in &names {
            assert!(
                !name.contains(".env") && !name.contains(".hidden") && !name.contains('\\'),
                "{name}"
            );
            assert!(!["notes.txt", "src/host.rs"].contains(name), "{name}");
        }
        assert!(!files.contains_key("Dockerfile"));
        // With Cloudflare deploys on, a send also carries what deploys it (D-185).
        cx.update(|cx| {
            state.update(cx, |state, _| {
                let mut link = link();
                link.cloudflare = true;
                state.github.link = Some(link);
            });
        });
        let files = cx.read(|cx| super::files(state.read(cx))).unwrap();
        for deploy in [
            ".github/workflows/cloudflare.yml",
            "Dockerfile",
            "wrangler.jsonc",
            "deploy/cloudflare/worker.js",
        ] {
            assert!(files.contains_key(deploy), "{deploy}");
        }
    }

    /// The section shows "Connect", then the repository choice, then the linked
    /// repository, whose "Unlink" forgets it.
    #[gpui_kit::test]
    fn the_section_follows_the_connection_and_the_link(cx: &mut TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;

        let dir = tempfile::tempdir().unwrap();
        let project = crate::workspace::new_project(&dir.path().join("bot")).unwrap();
        cx.update(gpui_kit::init);
        let mut state = None;
        let (_section, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| {
                let mut app = AppState::new(project, cx);
                app.toolchain = None;
                app
            });
            state = Some(app.clone());
            crate::panels::GitHubSection::new(app, window, cx)
        });
        let state = state.unwrap();
        cx.run_until_parked();
        assert!(!cx.read(|cx| state.read(cx).github.connected()));
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.github.token = Some("t1".to_owned());
                state.github.login = Some("ann".to_owned());
                cx.notify();
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                super::write_link(state, Some(link()));
                cx.notify();
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                let mut link = link();
                link.cloudflare = true;
                super::write_link(state, Some(link));
                cx.notify();
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("cloudflare-stop", cx);
        });
        let link = cx.read(|cx| state.read(cx).github.link.clone()).unwrap();
        assert!(!link.cloudflare);
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("github-unlink", cx);
        });
        assert_eq!(cx.read(|cx| state.read(cx).github.link.clone()), None);
    }

    fn link() -> super::Link {
        super::Link {
            repository: rustbot_github::Repository {
                full_name: "ann/bot".to_owned(),
                default_branch: "main".to_owned(),
                html_url: "https://github.com/ann/bot".to_owned(),
                private: true,
            },
            sent: Some("c1".to_owned()),
            cloudflare: false,
        }
    }

    #[test]
    fn a_link_is_kept_as_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("github.json");
        let link = link();
        std::fs::write(&path, serde_json::to_vec_pretty(&link).unwrap()).unwrap();
        assert_eq!(super::read_link(&path), Some(link));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(super::read_link(&path), None);
    }
}
