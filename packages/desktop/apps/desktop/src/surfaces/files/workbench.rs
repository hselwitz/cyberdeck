//! Native checkout tools. Preview and remote documents keep the existing file plugin.
mod changes;
mod disk;
mod editor;
mod git;
pub(crate) mod marks;
mod panel;
mod repo;
pub(crate) use changes::decorate;
pub(crate) use editor::pressed;
pub(crate) use marks::{change_pressed, line_change};
pub(crate) use panel::render;
pub(crate) use repo::{
    changed, changed_under, count_changed, filtered, filtered_mut, open_branches, preview, request_text, session_groups, toggle_path,
    tracking, tree_checkbox,
};

use crate::{App, palette::Pal};
use opencode_kernel::Slot;
use opencode_ui::focus::FocusExt;
use rune::{El, TextEdit, TextStyle, Tx, col, row, spacer, text};
use std::collections::HashMap;
use std::time::Duration;

pub(crate) static WORK: Slot<Work> = Slot::new();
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
    running: Option<String>,
    operation: changes::Operation,
    inspection: changes::Inspection,
    documents: HashMap<File, Document>,
    marks: HashMap<File, marks::Marks>,
    peek: marks::Peek,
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
    indent: rune_kit::code_editor::IndentStyle,
    expected: String,
    last_session: Option<String>,
    crlf: bool,
    save: Save,
    /// When a click in the viewer opened the editor, until its next press: a second click
    /// close behind it makes a double-click, which the two views would otherwise split.
    clicked: Option<rune::time::Instant>,
}

#[derive(Clone, Copy, PartialEq)]
enum Save {
    Ready,
    Held,
    Conflict,
}

impl Edit {
    fn paused(&self) -> bool {
        self.save != Save::Ready
    }

    /// The text as the file holds it.
    fn saved_text(&self) -> String {
        if self.crlf { self.input.text.replace('\n', "\r\n") } else { self.input.text.to_string() }
    }

    /// Takes in what an agent wrote, as one step ⌘Z can undo, with the caret on the same text.
    /// Not over typing that isn't saved: that is for you to settle.
    fn follow(&mut self, disk: &str) -> bool {
        if self.paused() || self.input.is_composing() || self.saved_text() != self.expected {
            return false;
        }
        let crlf = disk.contains("\r\n") && !disk.replace("\r\n", "").contains('\n');
        let next = if crlf { disk.replace("\r\n", "\n") } else { disk.to_owned() };
        let old = self.input.text.to_string();
        let (head, tail) = around(&old, &next);
        let (end, new_end) = (old.len() - tail, next.len() - tail);
        let moved = |at: usize| match at {
            at if at <= head => at,
            at if at >= end => at - end + new_end,
            at => next.floor_char_boundary(at.min(new_end)),
        };
        let (anchor, focus) = (moved(self.input.anchor), moved(self.input.focus));
        self.input.set_selection(head, end);
        self.input.insert(&next[head..new_end]);
        self.input.set_selection(anchor, focus);
        self.crlf = crlf;
        self.expected = disk.to_owned();
        true
    }
}

/// How many bytes `old` and `new` share at each end, in whole characters.
fn around(old: &str, new: &str) -> (usize, usize) {
    const BLOCK: usize = 4096;
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut head = BLOCK * a.chunks_exact(BLOCK).zip(b.chunks_exact(BLOCK)).take_while(|(a, b)| a == b).count();
    head += a[head..].iter().zip(&b[head..]).take_while(|(a, b)| a == b).count();
    head = old.floor_char_boundary(head);
    let (a, b) = (&a[head..], &b[head..]);
    let mut tail = BLOCK * a.rchunks_exact(BLOCK).zip(b.rchunks_exact(BLOCK)).take_while(|(a, b)| a == b).count();
    tail += a[..a.len() - tail].iter().rev().zip(b[..b.len() - tail].iter().rev()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(old.len() - tail) {
        tail -= 1;
    }
    (head, tail)
}

pub(super) fn editing_label(s: &App, owner: &str) -> String {
    let title = s.session_untracked(owner).map(|i| crate::tabs::tab_title(&i.title)).unwrap_or_else(|| "Agent".into());
    if s.marks(owner).attention { format!("Edit pending · {title}") } else { format!("Agent editing · {title}") }
}

/// A different session in the same checkout may have written this document.
/// Keep the editor buffer intact even when its tab is currently hidden.
pub(crate) fn agent_changed(s: &mut App, dir: &str, paths: &[Box<str>]) {
    marks::written(s, dir, paths);
    let state = s.kernel.slots.get_mut(&WORK);
    for (file, d) in &mut state.documents {
        if file.dir != dir || !paths.iter().any(|path| path.as_ref() == file.path) {
            continue;
        }
        let Some(edit) = &mut d.edit else { continue };
        let disk = file.read().ok();
        if disk.as_ref() != Some(&edit.expected) && !disk.is_some_and(|disk| edit.follow(&disk)) {
            edit.save = Save::Conflict;
            d.error = Some("An agent changed the file on disk. Copy your text before reloading or quitting.".into());
        }
    }
    if local(s) == Some(dir) {
        repo::invalidate(s);
        if let Some((sid, Some(path))) = s.active_file_tab()
            && paths.iter().any(|p| p.as_ref() == path) {
            super::split::read_file(s, &sid, &path, true);
        }
    }
}

pub(crate) fn owns(s: &App, sid: &str, path: &str) -> bool {
    !s.narrow() && s.workspace_id() == Some(sid) && local(s).is_some() && !super::data::is_outside(path)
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

pub(crate) fn session_checkout(s: &App, info: &opencode_kit::model::SessionInfo) -> bool {
    let Some(dir) = local(s).filter(|dir| !opencode_kit::path::is_scratch(dir)) else {
        return false;
    };
    let server = crate::servers::runtime::active(s);
    s.project_for_session(info).is_some_and(|project| opencode_kit::model::project_git(&project.id))
        || s.sidebar_inbox.branches.get(server, dir).is_some()
        || s.sidebar_inbox.branches.is_detached(server, dir)
}

pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let marked = marks::poll(s, tx);
    poll_run(s, tx) || marked
}

fn poll_run(s: &mut App, tx: &mut Tx) -> bool {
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
        if s.is_review_active() {
            refresh(s);
        }
        // Watch notifications can miss an edit when an agent restores the indexed bytes.
        if let Some((sid, file)) = visible {
            super::split::read_file(s, &sid, &file.path, true);
            if let Some(d) = s.kernel.slots.get_mut(&WORK).documents.get_mut(&file) {
                match &d.mode {
                    View::Edit => {
                        let disk = file.read().ok();
                        if let Some(edit) = &mut d.edit
                            && !edit.paused()
                            && disk.as_ref() != Some(&edit.expected)
                            && !disk.is_some_and(|disk| edit.follow(&disk))
                        {
                            edit.save = Save::Conflict;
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
    repo::open(s, path);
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
            p.layer2
        } else {
            rune::Color::TRANSPARENT
        })
        .child(
            text(label.to_owned())
                .font(LABEL)
                .color(if active { p.text } else { p.muted })
                .truncate_fade(),
        )
}

fn primary(p: &Pal, key: &str, label: &str) -> El {
    row().key(key).role("button").label(label).h(28.0).px(11.0).center()
        .radius(6.0).focus_inset(p).fill(p.q.submit)
        .hover(session_view::palette::over(p.q.submit, p.q.submit_text, 0.08))
        .press(session_view::palette::over(p.q.submit, p.q.submit_text, 0.16))
        .child(text(label.to_owned()).font(LABEL).color(p.q.submit_text).truncate_fade())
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
    marks::closed(s, &file);
    let docs = &mut s.kernel.slots.get_mut(&WORK).documents;
    if docs
        .get(&file)
        .is_some_and(|d| !d.edit.as_ref().is_some_and(|e| e.paused()))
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
    if let Some(d) = s.kernel.slots.get_mut(&WORK).documents.get_mut(&file)
        && !d.edit.as_ref().is_some_and(Edit::paused)
    {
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
    let overlap = crate::shell::activity::editing(s, &file.dir, &file.path).is_some();
    let d = doc(s, file);
    let Some(edit) = &mut d.edit else { return };
    if overlap && edit.save == Save::Ready {
        edit.save = Save::Held;
        d.error = Some("Unsaved edits are held in this window. Copy your text before quitting.".into());
        tx.instant();
    }
    if edit.paused() {
        return;
    }
    let next = edit.saved_text();
    if next == edit.expected {
        return;
    }
    match file.replace(Some(&edit.expected), &next, false) {
        Ok(()) => {
            if let Some(id) = &session {
                let coalesce = edit.last_session.as_ref() == Some(id);
                repo::record(id, file, &edit.expected, &next, coalesce);
            }
            edit.last_session = session;
            let old = std::mem::replace(&mut edit.expected, next.clone());
            d.error = None;
            marks::typed(s, file, &old, &next);
            repo::invalidate(s);
        }
        Err(e) => {
            edit.save = Save::Conflict;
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

fn position(dir: &str, path: &str) -> String { format!("cyberdeck.position.{dir}/{path}") }

/// Share the last reading position between the source viewer and the inline editor.
/// A search jump already has an explicit line target and takes precedence.
pub(super) fn scroll(viewport: El, key: String, dir: &str, path: &str, selected: bool) -> El {
    let store = position(dir, path);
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
