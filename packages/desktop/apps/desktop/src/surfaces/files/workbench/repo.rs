//! Git belongs to the local workbench. Draft and conversation panels share a
//! checkout, but never share their commit selection or generated message.
mod additions;
mod driver;
mod evidence;
mod filter;
mod live;
mod selection;
mod view;

use super::{App, El, Pal, TextEdit, Tx, WORK, local, refresh};
use crate::pickers::PickerHost;
use crate::review::SessionReview;
use driver::{Branch, Entry, Push, Status, fail};
use evidence::{Origin, Pick};
pub(crate) use filter::{filtered, filtered_mut, request_text};
use opencode_kit::{client::Server, model::ModelRef};
use rune::time::Instant;
use selection::Change;
use std::{collections::HashMap, io::Result, sync::Arc, time::Duration};

/// The least time between two status reads while the panel is closed. Nothing wakes the app for
/// one: it rides on a frame being drawn anyway, so an idle window reads nothing.
const GLANCE: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct Repository {
    session: String,
    dir: String,
    status: Option<Status>,
    phase: Phase,
    page: Page,
    selection: Selection,
    saved: HashMap<(String, String), SavedReview>,
    focus: Option<String>,
    /// The changed-file list ([`crate::review::SessionReview::list_revision`]) the review last
    /// opened on ([`filter::lead`]); none once the files are matched to the session anew.
    led: Option<u64>,
    query: TextEdit,
    message: TextEdit,
    source: Subject,
    error: Option<String>,
    notice: Option<additions::Notice>,
    image: Option<(String, Option<rune::Image>)>,
}

struct SavedReview {
    session_only: bool,
    checks: Option<evidence::Checks>,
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
    Checked(Instant, Option<u64>),
    /// Only the status was read, for the counts outside the closed panel. Opening it matches.
    Glanced(Instant),
    Refreshing(u64),
    Matching(u64),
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
    Outgoing(Arc<Push>, usize),
    Detail {
        entry: Entry,
        body: String,
        previous: Box<Page>,
    },
}

#[derive(Default)]
enum Selection {
    #[default]
    Pending,
    Ready {
        scope: Scope,
        files: Vec<Pick>,
    },
}

enum Scope {
    Session(Box<SessionReview>),
    All,
    HistoryUnavailable,
}

impl Scope {
    fn includes(&self, origin: Origin) -> bool {
        !matches!(self, Self::Session(_)) || origin == Origin::Session
    }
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
    Match,
    Generate(bool),
    Commit,
    File(additions::Operation),
}

enum Response {
    Status,
    Page(Page),
    Matched(evidence::Matches),
    Detail(Entry, String),
    Message(String, bool),
    Suggestion(String),
    Done(String),
    File(String, Option<additions::Notice>),
}

impl Repository {
    // Only carry choices between visits. The old diff, command state and
    // commit actions must not be usable before the new Git scan finishes.
    fn leave(&mut self) {
        let old = std::mem::take(self);
        self.saved = old.saved;
        if !old.session.starts_with('/')
            && let Selection::Ready { scope, files, .. } = old.selection
        {
            self.saved.insert(
                (old.session, old.dir),
                SavedReview {
                    session_only: matches!(scope, Scope::Session(_)),
                    checks: (!files.is_empty()).then(|| evidence::Checks::capture(&files, &scope)),
                },
            );
        }
    }

    fn selection_changed(&mut self) {
        if matches!(self.source, Subject::Generated) {
            self.message = TextEdit::new("");
            self.source = Subject::Manual;
        }
    }
    fn selected(&self) -> Vec<Change> {
        if let Selection::Ready { files, scope, .. } = &self.selection {
            return files
                .iter()
                .filter_map(|pick| pick.selected(scope))
                .collect();
        }
        Vec::new()
    }

    fn finish(&mut self, result: Result<Response>, revision: Option<u64>) -> bool {
        self.phase = Phase::Checked(Instant::now(), revision);
        match result {
            Ok(Response::Status) => {}
            Ok(Response::File(_, notice)) => {
                self.notice = notice;
                self.phase = Phase::Ready;
            }
            Ok(Response::Matched(matches)) => {
                if matches!(self.selection, Selection::Pending) {
                    self.error = None;
                }
                self.apply_matches(matches);
            }
            Ok(Response::Page(next)) => {
                self.query = TextEdit::new("");
                self.page = next;
            }
            Ok(Response::Detail(entry, body)) => {
                self.page = Page::Detail {
                    entry,
                    body,
                    previous: Box::new(std::mem::take(&mut self.page)),
                };
            }
            Ok(Response::Done(_)) => {
                self.page = Page::Review;
                self.selection = Selection::Pending;
                self.message = TextEdit::new("");
                self.source = Subject::Manual;
            }
            Ok(Response::Message(message, commit)) => {
                self.message = TextEdit::new(message);
                self.source = Subject::Generated;
                return commit;
            }
            Ok(Response::Suggestion(message)) => {
                self.message = TextEdit::new(message);
                self.source = Subject::Generated;
                self.error = Some(
                    opencode_i18n::t!("ui.git.error.modelUnavailableReviewThe").into(),
                );
            }
            Err(error) => self.error = Some(error.to_string()),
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

fn attach(s: &mut App) -> bool {
    let Some(dir) = local(s).filter(|dir| !opencode_kit::path::is_scratch(dir)) else {
        return false;
    };
    let Some(id) = s.workspace_id() else {
        return false;
    };
    let repo = &s.kernel.slots.untracked(&WORK).repo;
    if repo.session != id || repo.dir != dir {
        let (dir, session) = (dir.to_owned(), id.to_owned());
        let repo = edit(s);
        repo.leave();
        repo.dir = dir;
        repo.session = session;
    }
    true
}

pub(super) fn open(s: &mut App, path: Option<&str>) {
    if !attach(s) {
        return;
    }
    review(s);
    let repo = edit(s);
    repo.focus = path.map(str::to_owned);
    if let Some(path) = path
        && let Selection::Ready {
            scope: Scope::Session(sr),
            ..
        } = &mut repo.selection
    {
        if sr.diffs.file_index(path).is_some() {
            sr.show(path);
        } else {
            filter::set_scope(s, false);
        }
    }
}

pub(super) fn review(s: &mut App) {
    if !matches!(state(s).phase, Phase::Running(..)) {
        let repo = edit(s);
        repo.page = Page::Review;
        repo.error = None;
        repo.phase = Phase::Ready;
    }
}

pub(super) fn invalidate(s: &mut App) {
    if matches!(
        s.kernel.slots.untracked(&WORK).repo.phase,
        Phase::Checked(..)
    ) {
        edit(s).phase = Phase::Ready;
    }
}

/// `dir`'s commits ahead of and behind its upstream, from the Git panel's last status read of it.
pub(crate) fn tracking(s: &App, dir: &str) -> Option<(usize, usize)> {
    let repo = &s.kernel.slots.get(&WORK).repo;
    let status = repo.status.as_ref().filter(|_| repo.dir == dir)?;
    (!status.upstream.is_empty()).then_some((status.ahead, status.behind))
}

/// How many files differ in `dir`'s working tree, from the Git panel's last status read of it.
pub(crate) fn changed(s: &App, dir: &str) -> Option<usize> {
    let repo = &s.kernel.slots.get(&WORK).repo;
    repo.status.as_ref().filter(|_| repo.dir == dir).map(|status| status.changed)
}

/// How many files wait uncommitted in the checkout at `dir`, or None outside Git. Runs Git, so
/// call it off the UI thread.
pub(crate) fn count_changed(dir: &str) -> Option<usize> {
    let raw = driver::run(dir, &["status", "--porcelain", "-z", "--untracked-files=all", "--no-renames"]).ok()?;
    Some(raw.split('\0').filter(|line| !line.is_empty()).count())
}

pub(crate) fn open_branches(s: &mut App, tx: &mut Tx) {
    if !attach(s) {
        return;
    }
    let id = state(s).session.clone();
    s.open_review_for_session(
        &id,
        Some(crate::review::ChangeMode::Git),
        None,
        None,
        None,
        tx,
    );
    start(s, Action::Branches, tx);
    tx.instant();
}

// Follow the diff reader's debounced filesystem events, including edits that
// change the contents of a file without changing the Git status count.
fn revision(s: &App) -> Option<u64> {
    let pane = s.kernel.slots.untracked(&crate::review::REVIEW);
    let session = pane.sessions.get(s.workspace_id()?)?;
    session.load.loaded_revision().map(|(_, rev)| rev)
}

pub(super) fn poll(s: &mut App, tx: &mut Tx, completed: bool) -> bool {
    let updated = filter::poll(s, tx);
    poll_status(s, tx, completed) || updated
}

fn poll_status(s: &mut App, tx: &mut Tx, completed: bool) -> bool {
    let repo = &s.kernel.slots.untracked(&WORK).repo;
    if !repo.session.is_empty()
        && (s.workspace_id() != Some(&repo.session) || local(s) != Some(&repo.dir))
    {
        edit(s).leave();
    }
    if completed {
        if matches!(s.kernel.slots.untracked(&WORK).repo.phase, Phase::Glanced(_)) {
            edit(s).phase = Phase::Ready;
        }
        invalidate(s);
    }
    if s.narrow() || s.settings_open() {
        return false;
    }
    let shown = s.side_tab_visible(crate::review::REVIEW_KEY);
    let repo = &s.kernel.slots.untracked(&WORK).repo;
    if !matches!(repo.page, Page::Review) {
        return false;
    }
    let rematch = match repo.phase {
        Phase::Ready => shown,
        Phase::Glanced(_) if shown => true,
        Phase::Glanced(last) if last.elapsed() >= GLANCE => false,
        _ if !shown => return false,
        Phase::Checked(last, seen) => {
            let updated = revision(s) != seen;
            let interval = Duration::from_millis(if updated { 500 } else { 6000 });
            if let Some(delay) = interval.checked_sub(last.elapsed()) {
                tx.wake_after(delay);
                return false;
            }
            false
        }
        _ => return false,
    };
    if !attach(s) {
        return false;
    }
    start(
        s,
        if rematch && state(s).status.is_some() {
            Action::Match
        } else {
            Action::Status
        },
        tx,
    );
    true
}

fn start(s: &mut App, action: Action, tx: &mut Tx) {
    let repo = state(s);
    if matches!(repo.phase, Phase::Running(..))
        || local(s) != Some(&repo.dir)
        || s.workspace_id() != Some(&repo.session)
    {
        return;
    }
    let changes_checkout = matches!(
        action,
        Action::Switch(_)
            | Action::Pull
            | Action::Commit
            | Action::Generate(true)
            | Action::File(_)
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
                .any(|(f, d)| f.dir == repo.dir && d.edit.as_ref().is_some_and(|e| e.paused())))
    {
        edit(s).error = Some(
            opencode_i18n::t!("ui.git.error.waitForActiveSessions").into(),
        );
        tx.instant();
        return;
    }
    let label = match action {
        Action::Status => "",
        Action::Branches => opencode_i18n::t!("ui.git.busy.branches"),
        Action::Switch(_) => opencode_i18n::t!("ui.git.busy.switch"),
        Action::History(_) | Action::Show(_) => opencode_i18n::t!("ui.git.busy.history"),
        Action::Fetch => opencode_i18n::t!("ui.git.busy.fetch"),
        Action::Pull => opencode_i18n::t!("ui.git.busy.pull"),
        Action::Preview => opencode_i18n::t!("ui.git.busy.preview"),
        Action::Send(_) => opencode_i18n::t!("ui.git.busy.push"),
        Action::Match => "",
        Action::Generate(_) => opencode_i18n::t!("ui.git.busy.generate"),
        Action::Commit => opencode_i18n::t!("ui.git.busy.commit"),
        Action::File(_) => opencode_i18n::t!("ui.git.busy.file"),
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
    let matching = matches!(action, Action::Match);
    let staging = matches!(
        action,
        Action::File(additions::Operation::Stage(_) | additions::Operation::Unstage(_))
    );
    let revision = revision(s);
    let model = matches!(action, Action::Generate(_)).then(|| s.selection().model);
    let work = s.kernel.slots.get_mut(&WORK);
    work.request_id += 1;
    let serial = work.request_id;
    // An explicit command supersedes a silent status poll. Its old reply is ignored by serial.
    work.repo.phase = if matches!(action, Action::Status) {
        Phase::Refreshing(serial)
    } else if matching {
        Phase::Matching(serial)
    } else {
        work.repo.error = None;
        Phase::Running(serial, label)
    };
    s.job_after(Duration::ZERO, move |server| {
        // Branches may be opened before the Git panel mounts.
        let refresh_status = matches!(action, Action::Match | Action::Branches);
        let status = if refresh_status {
            Status::read(&dir)
        } else {
            status.ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.openAGitCheckout")))
        };
        let mut synced = None;
        let result = if matches!(action, Action::Status) {
            Ok(Response::Status)
        } else {
            status.and_then(|status| {
                let response = perform(
                    action, server, &session, &dir, &status, model.as_ref(), &selected, &message,
                );
                if refresh_status {
                    synced = Some(Some(status));
                }
                response
            })
        };
        if matches!(result, Ok(Response::Status) | Ok(Response::Done(_))) {
            synced = Some(Status::read(&dir).ok());
        }
        Box::new(move |s, tx| {
            if !matches!(state(s).phase, Phase::Running(id,_) | Phase::Refreshing(id) | Phase::Matching(id) if id == serial) {
                return;
            }
            if local(s) != Some(&dir) || s.workspace_id() != Some(&session) {
                edit(s).leave();
                return;
            }
            let changed = matches!(result, Ok(Response::Done(_)));
            let file_changed = matches!(result, Ok(Response::File(..)));
            if let Ok(Response::File(_, Some(additions::Notice::Restore(saved)))) = &result {
                let work = s.kernel.slots.get_mut(&WORK);
                work.documents.retain(|f, _| f.dir != dir || f.path != saved.file.path);
            }

            if let Ok(Response::Done(message) | Response::File(message,_)) = &result {
                crate::status_toast::succeed(s, message.clone(), "");
            }
            if let Err(error) = &result && state(s).status.is_none() && synced.is_none() {
                crate::status_toast::fail(s, opencode_i18n::t!("ui.git.reviewFailed"), error.to_string());
            }
            let status_changed = synced.as_ref().is_some_and(|next| *next != state(s).status);
            if status_changed {
                super::marks::outdate(s, &dir);
            }
            let shown = s.side_tab_visible(crate::review::REVIEW_KEY);
            let rescan = shown && status_changed && matches!(result, Ok(Response::Status));
            let repo = edit(s);
            if let Some(status) = synced {
                repo.status = status;
            }
            if matching && result.is_err() {
                repo.selection = Selection::Pending;
                repo.selection_changed();
            }
            let restore = if staging && matches!(repo.notice, Some(additions::Notice::Restore(_))) {
                repo.notice.take()
            } else {
                None
            };
            let glance = !shown && matches!(result, Ok(Response::Status));
            let commit = repo.finish(result, revision);
            if glance {
                repo.phase = Phase::Glanced(Instant::now());
            }
            if restore.is_some() {
                repo.notice = restore;
            }
            if commit {
                start(s, Action::Commit, tx);
            } else if matching {
                if status_changed {
                    refresh(s);
                }
                edit(s).led = None;
                filter::sync(s);
            } else if file_changed {
                s.refresh_workspace_tree(&session, true);
                refresh(s);
                start(s, Action::Match, tx);
            } else if rescan {
                refresh(s);
                if state(s).status.is_some() {
                    start(s, Action::Match, tx);
                }
            }
            if changed {
                let work = s.kernel.slots.get_mut(&WORK);
                work.documents
                    .retain(|f, d| f.dir != dir || d.edit.as_ref().is_some_and(|e| e.paused()));
                work.repo.phase = Phase::Ready;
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
        Action::File(op) => {
            let (label, notice) = op.perform(dir, status)?;
            Response::File(label, notice)
        }
        Action::Commit => Response::Done(selection::commit(dir, status, selected, message)?),
        Action::Match => {
            let changes = if status.changed == 0 {
                Vec::new()
            } else {
                selection::scan(dir, status)?
            };
            let matches = wait(evidence::collect(server, session, dir, changes))?;
            status.verify(dir)?;
            Response::Matched(matches)
        }
        Action::Generate(commit) => {
            if selected.is_empty() {
                return Err(fail(opencode_i18n::t!("ui.git.error.selectChangesFirst")));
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
                    fail(opencode_i18n::t!("ui.git.error.couldntGenerateAMessage"))
                })?;
                result["data"]["text"]
                    .as_str()
                    .map(|s| s.trim().trim_matches(['"', '\x60']).trim())
                    .filter(|s| !s.is_empty() && s.len() <= 200 && !s.contains(char::is_control))
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        fail(opencode_i18n::t!("ui.git.error.modelReturnedAnInvalid"))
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
    Err(fail(opencode_i18n::t!("ui.git.error.gitRequiresTheLocal")))
}

pub(super) use evidence::record;
pub(super) use live::{Block, Found, changes};
pub(crate) use view::preview;
pub(super) use view::{actions, added, block_checkbox, file_checkbox, panel};
pub(crate) use view::toggle_path;

/// With every change listed, the changed paths split into those this session
/// touched and the rest, each in the review's own order. None while the list
/// is narrowed to this session, outside Git mode, or when the session touched
/// nothing, so the folder tree shows instead.
pub(crate) fn session_groups(s: &App, sid: &str) -> Option<(Vec<String>, Vec<String>)> {
    let repo = &s.kernel.slots.try_untracked(&WORK)?.repo;
    let review = s.kernel.slots.untracked(&crate::review::REVIEW).sessions.get(sid)?;
    if repo.session != sid || s.narrow() || review.mode != crate::review::ChangeMode::Git {
        return None;
    }
    let Selection::Ready {
        scope: Scope::All,
        files,
    } = &repo.selection
    else {
        return None;
    };
    let ours = |path: &str| {
        files
            .iter()
            .any(|pick| pick.file.path == path && pick.origins.contains(&Origin::Session))
    };
    let (session, other): (Vec<_>, Vec<_>) =
        opencode_code_view::data::review::sort_review_paths(&review.listed)
            .into_iter()
            .partition(|path| ours(path));
    (!session.is_empty()).then_some((session, other))
}

/// How many changed files lie in folder `dir`.
pub(crate) fn changed_under(s: &App, dir: &str) -> usize {
    let Some(work) = s.kernel.slots.try_untracked(&WORK) else { return 0 };
    let Selection::Ready { files, .. } = &work.repo.selection else { return 0 };
    files.iter().filter(|pick| within(dir, &pick.file.path)).count()
}

fn within(dir: &str, path: &str) -> bool {
    path.strip_prefix(dir.trim_end_matches('/')).is_some_and(|rest| rest.starts_with('/'))
}

pub(crate) fn tree_checkbox(s: &App, p: &Pal, sid: &str, path: &str) -> Option<El> {
    if s.kernel.slots.try_untracked(&WORK)?.repo.session != sid
        || s.narrow()
        || s.kernel
            .slots
            .untracked(&crate::review::REVIEW)
            .sessions
            .get(sid)?
            .mode
            != crate::review::ChangeMode::Git
    {
        return None;
    }
    let Some(check) = file_checkbox(s, p, path, "deck-tree-check") else {
        return view::uncommittable(s, p, path);
    };
    // With every change listed, mark the files this session touched (the
    // grouped list says so in its headers instead).
    let check = if session_groups(s, sid).is_none()
        && let Selection::Ready {
        scope: Scope::All,
        files,
    } = &s.kernel.slots.untracked(&WORK).repo.selection
        && files
            .iter()
            .any(|pick| pick.file.path == path && pick.origins.contains(&Origin::Session))
    {
        rune::row()
            .center_y()
            .gap(2.0)
            .child(
                rune::el()
                    .size(6.0, 6.0)
                    .fill(p.accent)
                    .label(opencode_i18n::t!("ui.git.thisSession")),
            )
            .child(check)
    } else {
        check
    };
    Some(if let Some(file) = added(s, path) {
        rune::row()
            .center_y()
            .child(actions(p, file, true))
            .child(check)
    } else {
        check
    })
}
