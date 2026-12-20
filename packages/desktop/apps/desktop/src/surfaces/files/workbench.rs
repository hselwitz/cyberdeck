//! Native checkout tools. Preview and remote documents keep the existing file plugin.
mod changes;
mod disk;
mod git;
mod panel;
mod repo;
pub(crate) use changes::decorate;
pub(crate) use panel::render;

use crate::{App, palette::Pal};
use opencode_kernel::Slot;
use opencode_ui::focus::FocusExt;
use rune::{El, TextEdit, TextStyle, Tx, col, row, spacer, text};
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

pub(crate) static WORK: Slot<Work> = Slot::new();
const PREF: &str = "cyberdeck.review.after";
const STORE: &str = "opencode.global.dat";
const LABEL: TextStyle = TextStyle::new(12.0, 520.0).lh(16.0);
const META: TextStyle = TextStyle::new(11.0, 460.0).mono().lh(16.0);

#[derive(Clone, Hash, PartialEq, Eq)]
struct File {
    dir: String,
    path: String,
}

#[derive(Default)]
pub(crate) struct Work {
    repo: repo::Repository,
    automatic: BTreeSet<String>,
    running: Option<String>,
    operation: changes::Operation,
    inspection: changes::Inspection,
    documents: HashMap<File, Document>,
    request_id: u64,
}

#[derive(Default)]
struct Document {
    mode: View,
    edit: Option<Edit>,
    error: Option<String>,
    request: u64,
}

#[derive(Default)]
enum View {
    #[default]
    Preview,
    Edit,
}

struct Edit {
    input: TextEdit,
    expected: String,
    crlf: bool,
    paused: bool,
}

pub(crate) fn setup(s: &mut App) {
    if crate::attended() {
        s.kernel.slots.get_mut(&WORK).automatic = crate::storage::json(STORE, PREF)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
    }
}

pub(crate) fn local(s: &App) -> Option<&str> {
    if !cfg!(target_os = "macos")
        || !s.live()
        || !crate::servers::runtime::is_local_sidecar(crate::servers::runtime::active(s))
    {
        return None;
    }
    if let Some(id) = s.active_session_id() {
        let info = s.session_untracked(id)?;
        if info.workspace_id().is_some() || !s.session_server_is_local(Some(id)) {
            return None;
        }
    }
    s.workspace_directory(s.workspace_id()?)
        .filter(|d| d.starts_with('/') && *d != "/" && *d != s.home.as_str())
}

pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let active = s.active_session_id().filter(|id| s.busy(id));
    let state = s.kernel.slots.untracked(&WORK);
    if active == state.running.as_deref() {
        return repo::poll(s, tx, false);
    }
    let done = state.running.is_some() && state.running.as_deref() == s.active_session_id();
    let active = active.map(str::to_owned);
    s.kernel.slots.get_mut(&WORK).running = active;
    repo::poll(s, tx, done);
    if done && let Some(dir) = local(s) {
        let visible = s.active_file_tab().and_then(|(sid, path)| {
            let path = path.filter(|p| !super::data::is_outside(p))?;
            Some((
                sid,
                File {
                    dir: dir.to_owned(),
                    path,
                },
            ))
        });
        if s.kernel.slots.untracked(&WORK).automatic.contains(dir)
            && !s.narrow()
            && !s.settings_open()
        {
            open(s, None, tx);
        } else if s.is_review_active() {
            refresh(s);
        }
        // Watch notifications can miss an edit when an agent restores the indexed bytes.
        if let Some((sid, file)) = visible {
            super::split::read_file(s, &sid, &file.path, true);
            if let Some(d) = s.kernel.slots.get_mut(&WORK).documents.get_mut(&file) {
                match &d.mode {
                    View::Edit => {
                        if let Some(edit) = &mut d.edit
                            && !edit.paused
                            && file.read().as_ref().ok() != Some(&edit.expected)
                        {
                            edit.paused = true;
                            d.error = Some(
                                "File changed during the run. Reload to see the latest version."
                                    .into(),
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        tx.instant();
        return true;
    }
    false
}

pub(crate) fn open(s: &mut App, path: Option<&str>, tx: &mut Tx) {
    repo::review(s);
    if let Some(id) = s.workspace_id().map(str::to_owned) {
        s.open_review_for_session(
            &id,
            Some(crate::review::ChangeMode::Git),
            None,
            path,
            None,
            tx,
        );
        tx.instant();
    }
}

fn refresh(s: &mut App) {
    if let Some(id) = s.workspace_id().map(str::to_owned) {
        crate::review::refresh(s, &id);
    }
}

fn chip(p: &Pal, key: &str, label: &str, active: bool) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .h(26.0)
        .px(7.0)
        .center()
        .radius(5.0)
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .fill(if active {
            p.pressed
        } else {
            rune::Color::TRANSPARENT
        })
        .child(
            text(label.to_owned())
                .font(LABEL)
                .color(if active { p.accent } else { p.muted })
                .truncate_fade(),
        )
}

pub(crate) fn closed(s: &mut App, session: &str, tab: &str) {
    let Some(path) = super::data::file_tab_path(tab) else {
        return;
    };
    let Some(dir) = s.workspace_directory(session) else {
        return;
    };
    let file = File {
        dir: dir.to_owned(),
        path,
    };
    let docs = &mut s.kernel.slots.get_mut(&WORK).documents;
    if docs
        .get(&file)
        .is_some_and(|d| !d.edit.as_ref().is_some_and(|e| e.paused))
    {
        docs.remove(&file);
    }
}

pub(super) fn navigate(s: &mut App, tab: &str) {
    let Some(path) = tab
        .strip_prefix("file:")
        .and_then(super::data::file_tab_path)
    else {
        return;
    };
    let Some(dir) = local(s) else { return };
    let file = File {
        dir: dir.to_owned(),
        path,
    };
    if let Some(d) = s.kernel.slots.get_mut(&WORK).documents.get_mut(&file) {
        d.mode = View::Preview;
    }
}

fn issue(s: &mut App, file: &File) -> u64 {
    let state = s.kernel.slots.get_mut(&WORK);
    state.request_id += 1;
    state.documents.entry(file.clone()).or_default().request = state.request_id;
    state.request_id
}

fn doc<'a>(s: &'a mut App, file: &File) -> &'a mut Document {
    s.kernel
        .slots
        .get_mut(&WORK)
        .documents
        .entry(file.clone())
        .or_default()
}

fn edited(s: &mut App, file: &File, tx: &mut Tx) {
    if local(s) != Some(&file.dir) {
        return;
    }
    let session = s.active_session_id().map(str::to_owned);
    let d = doc(s, file);
    let Some(edit) = &mut d.edit else { return };
    if edit.paused {
        return;
    }
    let next = if edit.crlf {
        edit.input.text.replace('\n', "\r\n")
    } else {
        edit.input.text.to_string()
    };
    if next == edit.expected {
        return;
    }
    match file.replace(Some(&edit.expected), &next, false) {
        Ok(()) => {
            if let Some(session) = session {
                repo::record(&session, file, &edit.expected, &next);
            }
            edit.expected = next;
            d.error = None;
        }
        Err(e) => {
            edit.paused = true;
            d.error = Some(e.to_string());
        }
    }
    let serial = issue(s, file);
    let file = file.clone();
    s.job_after(Duration::from_millis(350), move |_| {
        Box::new(move |s: &mut App, _| {
            if local(s) != Some(&file.dir)
                || s.kernel
                    .slots
                    .untracked(&WORK)
                    .documents
                    .get(&file)
                    .is_none_or(|d| d.request != serial)
            {
                return;
            }
            reload(s, &file);
        })
    });
    tx.instant();
}

fn reload(s: &mut App, file: &File) {
    if let Some(id) = s.workspace_id().map(str::to_owned) {
        super::split::read_file(s, &id, &file.path, true);
    }
    if s.is_review_active() {
        refresh(s);
    }
}

/// Share the last reading position between the source viewer and the inline editor.
/// A search jump already has an explicit line target and takes precedence.
pub(super) fn scroll(viewport: El, key: String, dir: &str, path: &str, selected: bool) -> El {
    let store = format!("cyberdeck.position.{dir}/{path}");
    let load = store.clone();
    viewport
        .on_mount_any(move |tx| {
            if !selected
                && let Some(value) = crate::storage::json(STORE, &load)
                && let Ok([x, y]) = serde_json::from_value::<[f32; 2]>(value)
            {
                tx.scroll_to_instant(key.clone(), x, y);
            }
        })
        .chain_scroll_offset(move |at| {
            // Ignore the viewer's initial layout at zero and automated search jumps.
            if matches!(
                at.source,
                rune::ScrollSource::Direct | rune::ScrollSource::Momentum
            ) {
                crate::storage::set_json_owned(STORE, &store, serde_json::json!(at.offset));
            }
        })
}
