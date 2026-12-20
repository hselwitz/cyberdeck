//! Git belongs to the local workbench. Draft and conversation panels share a
//! checkout, but never share their commit selection or generated message.
mod driver;
mod evidence;
mod selection;
mod view;

use super::{App, El, Pal, TextEdit, Tx, WORK, local, refresh};
use crate::pickers::PickerHost;
use driver::{Branch, Entry, Push, Status, fail};
use evidence::{Origin, Pick};
use opencode_kit::{client::Server, model::ModelRef};
use rune::time::Instant;
use selection::Change;
use std::{io::Result, sync::Arc, time::Duration};

#[derive(Default)]
pub(super) struct Repository {
    session: String,
    dir: String,
    status: Option<Status>,
    phase: Phase,
    page: Page,
    query: TextEdit,
    message: TextEdit,
    source: Subject,
    notice: Option<Result<String>>,
    checked_at: Option<Instant>,
}

#[derive(Default)]
enum Subject {
    #[default]
    Manual,
    Generated,
}

#[derive(Default)]
enum Phase {
    #[default]
    Ready,
    Running(u64, &'static str),
}

#[derive(Default)]
enum Page {
    #[default]
    Review,
    Branches(Vec<Branch>),
    History {
        offset: usize,
        entries: Vec<Entry>,
    },
    Compose {
        scope: Scope,
        files: Vec<Pick>,
    },
    Outgoing(Arc<Push>, usize),
    Detail {
        entry: Entry,
        body: String,
        previous: Box<Page>,
    },
}
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Session,
    All,
}

#[derive(Clone)]
enum Action {
    Status,
    Branches,
    Switch(Branch),
    History(usize),
    Show(Entry),
    Fetch,
    Pull,
    Preview,
    Send(Arc<Push>),
    Compose,
    Generate(bool),
    Commit,
}

enum Response {
    Status,
    Page(Page),
    Detail(Entry, String),
    Message(String, bool),
    Suggestion(String),
    Done(String),
}

impl Repository {
    fn selection_changed(&mut self) {
        if matches!(self.source, Subject::Generated) {
            self.message = TextEdit::new("");
            self.source = Subject::Manual;
        }
    }
    fn selected(&self) -> Vec<Change> {
        if let Page::Compose { files, .. } = &self.page {
            return files.iter().filter_map(Pick::selected).collect();
        }
        Vec::new()
    }

    fn finish(&mut self, result: Result<Response>) -> bool {
        self.phase = Phase::Ready;
        self.checked_at = Some(Instant::now());
        match result {
            Ok(Response::Status) => {}
            Ok(Response::Page(next)) => {
                self.query = TextEdit::new("");
                if matches!(self.page, Page::Compose { .. }) && matches!(next, Page::Compose { .. })
                {
                    self.selection_changed();
                } else {
                    self.message = TextEdit::new("");
                    self.source = Subject::Manual;
                }
                self.page = next;
            }
            Ok(Response::Detail(entry, body)) => {
                self.page = Page::Detail {
                    entry,
                    body,
                    previous: Box::new(std::mem::take(&mut self.page)),
                };
            }
            Ok(Response::Done(text)) => {
                self.page = Page::Review;
                self.message = TextEdit::new("");
                self.notice = Some(Ok(text));
            }
            Ok(Response::Message(message, commit)) => {
                self.message = TextEdit::new(message);
                self.source = Subject::Generated;
                return commit;
            }
            Ok(Response::Suggestion(message)) => {
                self.message = TextEdit::new(message);
                self.source = Subject::Generated;
                self.notice = Some(Err(fail(
                    "Model unavailable. Review the local suggestion before committing.",
                )));
            }
            Err(error) => self.notice = Some(Err(error)),
        }
        false
    }
}

fn state(s: &App) -> &Repository {
    &s.kernel.slots.get(&WORK).repo
}
fn edit(s: &mut App) -> &mut Repository {
    &mut s.kernel.slots.get_mut(&WORK).repo
}

pub(super) fn review(s: &mut App) {
    if matches!(state(s).phase, Phase::Ready) {
        edit(s).page = Page::Review;
        edit(s).notice = None;
    }
}

pub(super) fn poll(s: &mut App, tx: &mut Tx, completed: bool) -> bool {
    let repo = &s.kernel.slots.untracked(&WORK).repo;
    let current = s.workspace_id().unwrap_or_default();
    if repo.session != current || (!repo.dir.is_empty() && local(s) != Some(repo.dir.as_str())) {
        if !repo.session.is_empty() {
            *edit(s) = Repository::default();
        }
    }
    if !s.side_open() || s.narrow() || s.settings_open() {
        return false;
    }
    let repo = &s.kernel.slots.untracked(&WORK).repo;
    if !matches!(repo.phase, Phase::Ready) {
        return false;
    }
    if !completed
        && repo
            .checked_at
            .is_some_and(|last| last.elapsed() < Duration::from_secs(6))
    {
        return false;
    }
    if !completed && !matches!(repo.page, Page::Review) {
        return false;
    }
    let Some(dir) = local(s).filter(|d| !opencode_kit::path::is_scratch(d)) else {
        return false;
    };
    if repo.session.is_empty() {
        let dir = dir.to_owned();
        let session = s.workspace_id().unwrap_or_default().to_owned();
        let repo = edit(s);
        repo.dir = dir;
        repo.session = session;
    }
    if completed {
        review(s)
    }
    start(s, Action::Status, tx);
    true
}

fn start(s: &mut App, action: Action, tx: &mut Tx) {
    let repo = state(s);
    if !matches!(repo.phase, Phase::Ready)
        || local(s) != Some(&repo.dir)
        || s.workspace_id() != Some(&repo.session)
    {
        return;
    }
    let changes_checkout = matches!(
        action,
        Action::Switch(_) | Action::Pull | Action::Commit | Action::Generate(true)
    );
    if changes_checkout
        && (s
            .sessions
            .iter()
            .any(|sess| sess.directory.as_str() == repo.dir && s.busy(&sess.id))
            || s.kernel
                .slots
                .untracked(&WORK)
                .documents
                .iter()
                .any(|(f, d)| f.dir == repo.dir && d.edit.as_ref().is_some_and(|e| e.paused)))
    {
        edit(s).notice = Some(Err(fail(
            "Wait for active sessions and resolve paused edits in this checkout first.",
        )));
        tx.instant();
        return;
    }
    let label = match action {
        Action::Status => "",
        Action::Branches => "Loading branches…",
        Action::Switch(_) => "Switching branch…",
        Action::History(_) | Action::Show(_) => "Reading history…",
        Action::Fetch => "Fetching…",
        Action::Pull => "Pulling…",
        Action::Preview => "Checking outgoing commits…",
        Action::Send(_) => "Pushing…",
        Action::Compose => "Matching session edits…",
        Action::Generate(_) => "Writing message…",
        Action::Commit => "Committing…",
    };
    let dir = repo.dir.clone();
    let session = repo.session.clone();
    let status = repo.status.clone();
    let selected = if matches!(action, Action::Generate(_) | Action::Commit) {
        repo.selected()
    } else {
        vec![]
    };
    let message = repo.message.text.trim().to_owned();
    let model = matches!(action, Action::Generate(_)).then(|| s.selection().model);
    let work = s.kernel.slots.get_mut(&WORK);
    work.request_id += 1;
    let serial = work.request_id;
    work.repo.phase = Phase::Running(serial, label);
    if !label.is_empty() {
        work.repo.notice = None
    }
    s.job_after(Duration::ZERO, move |server| {
        let result = if matches!(action, Action::Status) {
            Ok(Response::Status)
        } else if let Some(status) = status.as_ref() {
            perform(
                action,
                server,
                &session,
                &dir,
                status,
                model.as_ref(),
                &selected,
                &message,
            )
        } else {
            Err(fail("Open a Git checkout first."))
        };
        let changed = matches!(result, Ok(Response::Done(_)));
        let synced = if matches!(result, Ok(Response::Status) | Ok(Response::Done(_))) {
            Some(Status::read(&dir).ok())
        } else {
            None
        };
        Box::new(move |s, tx| {
            if !matches!(state(s).phase,Phase::Running(id,_) if id==serial) {
                return;
            }
            if local(s) != Some(&dir) || s.workspace_id() != Some(&session) {
                *edit(s) = Repository::default();
                return;
            }
            let repo = edit(s);
            if let Some(status) = synced {
                repo.status = status
            }
            if repo.finish(result) {
                start(s, Action::Commit, tx);
            }
            if changed {
                let work = s.kernel.slots.get_mut(&WORK);
                work.documents
                    .retain(|f, d| f.dir != dir || d.edit.as_ref().is_some_and(|e| e.paused));
                work.inspection = super::changes::Inspection::Idle;
                work.operation = super::changes::Operation::Idle;
                s.refresh_workspace_tree(&session, true);
                refresh(s);
                if let Some(branch) = state(s).status.as_ref().map(|st| st.branch.clone()) {
                    let server = crate::servers::runtime::active(s).clone();
                    let detached = branch.is_empty();
                    let branch = (!detached).then_some(branch);
                    s.sidebar_inbox
                        .branches
                        .updated_vcs(&server, &dir, branch.clone(), detached);
                    crate::view::location_card::branch_updated(s, &server, &dir, branch.clone());
                    s.note_review_branch_updated(&dir, branch);
                }
            }
            tx.instant();
        })
    });
    tx.instant();
}

fn perform(
    action: Action,
    server: &Server,
    session: &str,
    dir: &str,
    status: &Status,
    model: Option<&ModelRef>,
    selected: &[Change],
    message: &str,
) -> Result<Response> {
    Ok(match action {
        Action::Status => Response::Status,
        Action::Branches => Response::Page(Page::Branches(driver::branches(dir)?)),
        Action::Switch(branch) => Response::Done(status.switch(dir, &branch)?),
        Action::History(offset) => Response::Page(Page::History {
            offset,
            entries: driver::log(dir, &status.head, offset)?,
        }),
        Action::Show(entry) => {
            let body = driver::show(dir, &entry.id)?;
            Response::Detail(entry, body)
        }
        Action::Fetch => Response::Done(status.fetch(dir)?),
        Action::Pull => Response::Done(status.pull(dir)?),
        Action::Preview => Response::Page(Page::Outgoing(Arc::new(Push::preview(dir, status)?), 0)),
        Action::Send(preview) => Response::Done(preview.send(dir, status)?),
        Action::Commit => Response::Done(selection::commit(dir, status, selected, message)?),
        Action::Compose => {
            status.verify(dir)?;
            let changes = selection::scan(dir, status)?;
            let files = wait(evidence::collect(server, session, dir, changes))?;
            Response::Page(Page::Compose {
                scope: if session.starts_with('/') {
                    Scope::All
                } else {
                    Scope::Session
                },
                files,
            })
        }
        Action::Generate(commit) => {
            if selected.is_empty() {
                return Err(fail("Select changes first."));
            }
            let mut request = serde_json::json!({"prompt":selection::prompt(selected)});
            if let Some(model) = model.filter(|m| !m.id.is_empty() && !m.provider.is_empty()) {
                request["model"] = serde_json::json!({"id":model.id,"providerID":model.provider});
            }
            let subject = wait(async {
                // Base-location providers activate asynchronously. A first model-not-found
                // response precedes any generation. Never retry a provider failure or timeout.
                let generate = || {
                    server.write(
                        "POST",
                        "/api/experimental/generate/text",
                        Some(request.clone()),
                    )
                };
                let mut response = generate().await;
                for delay in [250, 750, 1500] {
                    if !matches!(&response, Err(error) if error.status()==Some(404)) {
                        break;
                    }
                    opencode_kit::async_task::sleep_async(Duration::from_millis(delay)).await;
                    response = generate().await;
                }
                let result = response.map_err(|_| {
                    fail("Couldn’t generate a message. Check the model or enter your own.")
                })?;
                result["data"]["text"]
                    .as_str()
                    .map(|s| s.trim().trim_matches(['"', '\x60']).trim())
                    .filter(|s| !s.is_empty() && s.len() <= 200 && !s.contains(char::is_control))
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        fail("Model returned an invalid subject. Enter a message or retry.")
                    })
            });
            match subject {
                Ok(subject) => Response::Message(subject, commit),
                Err(_) => Response::Suggestion(selection::suggest(selected)),
            }
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn wait<T>(task: impl Future<Output = Result<T>>) -> Result<T> {
    opencode_kit::async_task::block_on_fast(task)
}
#[cfg(target_arch = "wasm32")]
fn wait<T>(_: impl Future<Output = Result<T>>) -> Result<T> {
    Err(fail("Git requires the local Mac app."))
}

pub(super) use evidence::record;
pub(super) use view::{compact, panel};
