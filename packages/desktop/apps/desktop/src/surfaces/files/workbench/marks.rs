//! What changed in the open file since the last commit: a mark beside each line, in the source
//! viewer and the editor, and the way from one change to the next. [`peek`] opens a mark.
mod peek;
pub(crate) use peek::overlay;
pub(super) use peek::{Peek, close, open};

use super::{App, El, File, META, Pal, Tx, View, WORK, chip, doc, editor, local, owns, repo};
use opencode_code_view::LINE_H;
use opencode_code_view::notes::{ChangeKind, LineChange};
use rune::{Keybind, icon, row, text};
use rune_theme_opencode::icons as ic;
use std::{collections::HashSet, time::Duration};

pub(crate) const NEXT: &str = "files.change.next";
pub(crate) const NEXT_KEY: &str = "mod+alt+down";
pub(crate) const PREVIOUS: &str = "files.change.previous";
pub(crate) const PREVIOUS_KEY: &str = "mod+alt+up";
/// Files whose marks are kept while their tabs are hidden.
const KEEP: usize = 24;
/// A scan waits this long for typing to pause.
const PAUSE: Duration = Duration::from_millis(120);
const LAYOUT: Duration = Duration::from_millis(60);
/// The rows a jump leaves above the change, as [`opencode_code_view::CodeDocState::scroll_to_line`] does.
const LEAD: f32 = 3.0;

#[derive(Default)]
pub(super) struct Marks {
    scan: Scan,
    /// The session whose history said which blocks are its agent's.
    session: String,
    /// The viewer's text when it was last scanned.
    seen: u64,
    blocks: Vec<repo::Block>,
    agents: HashSet<u64>,
    /// The first line of the change last jumped to.
    current: Option<usize>,
}

/// How much a scan has to read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Depth {
    /// The file and the commit.
    Text,
    /// Those, and the session's history for what its agent wrote.
    History,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scan {
    Stale(Depth),
    Running(Depth),
    /// Something changed under a scan, whose answer is dropped.
    Overtaken(Depth),
    Fresh,
}

impl Default for Scan {
    fn default() -> Self {
        Self::Stale(Depth::History)
    }
}

enum Event {
    Changed(Depth),
    Start,
    Finished,
}

impl Scan {
    /// Whether a finished scan's answer still holds.
    fn step(&mut self, event: Event) -> bool {
        let (next, holds) = match (*self, event) {
            (Self::Fresh, Event::Changed(d)) => (Self::Stale(d), false),
            (Self::Stale(was), Event::Changed(d)) => (Self::Stale(was.max(d)), false),
            (Self::Running(was) | Self::Overtaken(was), Event::Changed(d)) => (Self::Overtaken(was.max(d)), false),
            (Self::Stale(d), Event::Start) => (Self::Running(d), false),
            (Self::Overtaken(d), Event::Finished) => (Self::Stale(d), false),
            (Self::Running(_), Event::Finished) => (Self::Fresh, true),
            (same, _) => (same, false),
        };
        *self = next;
        holds
    }
}

impl Marks {
    /// The marks of lines changed both here and on disk.
    pub(super) fn overlap(blocks: Vec<repo::Block>) -> Self {
        Self { scan: Scan::Fresh, blocks, ..Self::default() }
    }

    pub(super) fn position(&self, block: &repo::Block) -> Option<usize> {
        self.blocks.iter().position(|b| (b.at, &b.old, &b.new) == (block.at, &block.old, &block.new))
    }

    /// The block whose mark is on line `line`, from 0, of a file with `lines` lines.
    fn at(&self, line: usize, lines: usize) -> Option<&repo::Block> {
        let next = self.blocks.partition_point(|b| b.at <= line);
        let gone = |b: &&repo::Block| b.new.is_empty() && b.at.min(lines.saturating_sub(1)) == line;
        let before = next.checked_sub(1).map(|i| &self.blocks[i]);
        before.filter(|b| line < b.at + b.new.lines().count()).or(before.filter(gone)).or(self.blocks.get(next).filter(gone))
    }
}

/// How many lines the editor numbers in `text`.
pub(super) fn count(text: &str) -> usize {
    text.matches('\n').count() + 1
}

fn of<'a>(s: &'a App, dir: &str, path: &str) -> Option<&'a Marks> {
    let work = s.kernel.slots.get(&WORK);
    // Paused edits don't stand on the file the marks were read from.
    if let Some((_, d)) = work.documents.iter().find(|(f, _)| f.path == path && f.dir == dir)
        && let Some(edit) = d.edit.as_ref().filter(|e| e.paused())
    {
        return edit.overlap().filter(|_| matches!(d.mode, View::Edit)).map(|o| &o.marks);
    }
    work.marks.iter().find(|(f, _)| f.path == path && f.dir == dir).map(|(_, m)| m)
}

/// Whether line `line`, from 0, has a mark in the editor.
pub(super) fn marked(s: &mut App, file: &File, line: usize) -> bool {
    let lines = doc(s, file).edit.as_ref().map_or(0, |e| count(&e.input.text));
    of(s, &file.dir, &file.path).is_some_and(|m| m.at(line, lines).is_some())
}

fn change(s: &mut App, each: impl Fn(&File) -> Option<Depth>) {
    for (file, marks) in &mut s.kernel.slots.get_mut(&WORK).marks {
        if let Some(depth) = each(file) {
            marks.scan.step(Event::Changed(depth));
        }
    }
}

/// The commit, the index or files under `dir` changed.
pub(super) fn outdate(s: &mut App, dir: &str) {
    change(s, |f| (f.dir == dir).then_some(Depth::Text));
}

/// An agent wrote `paths`.
pub(super) fn written(s: &mut App, dir: &str, paths: &[Box<str>]) {
    change(s, |f| (f.dir == dir && paths.iter().any(|p| p.as_ref() == f.path)).then_some(Depth::History));
}

/// The editor saved `new` over `old`. The marks below move with their lines until the next scan.
pub(super) fn typed(s: &mut App, file: &File, old: &str, new: &str) {
    let Some(marks) = s.kernel.slots.get_mut(&WORK).marks.get_mut(file) else { return };
    let (head, tail) = super::around(old, new);
    let first = count(&old[..head]) - 1;
    let last = first + count(&old[head..old.len() - tail]) - 1;
    let grown = count(new) as isize - count(old) as isize;
    for block in marks.blocks.iter_mut().filter(|b| b.at > first && b.at >= last) {
        block.at = block.at.saturating_add_signed(grown);
    }
    marks.scan.step(Event::Changed(Depth::Text));
}

pub(super) fn closed(s: &mut App, file: &File) {
    s.kernel.slots.get_mut(&WORK).marks.remove(file);
}

/// The file in front, whose marks show.
fn front(s: &App) -> Option<(String, File)> {
    let (sid, path) = s.active_file_tab()?;
    let path = path.filter(|p| owns(s, &sid, p))?;
    Some((sid, File { dir: local(s)?.to_owned(), path }))
}

fn editing(s: &App, file: &File) -> bool {
    s.kernel.slots.untracked(&WORK).documents.get(file).is_some_and(|d| matches!(d.mode, View::Edit) && d.edit.is_some())
}

/// Reads the marks of the file in front again when something changed them.
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let front = front(s);
    let left = peek::left(s, front.as_ref().map(|(_, file)| file));
    let Some((sid, file)) = front else { return left };
    let seen = s.kernel.slots.untracked(&super::super::FILES).sessions.get(&sid).and_then(|w| w.docs.get(&file.path)).map_or(0, |d| d.keys_rev);
    let state = s.kernel.slots.untracked(&WORK).marks.get(&file);
    // The viewer reads the file again after each save, which the editor already counted.
    let moved = state.is_some_and(|m| m.seen != seen) && !editing(s, &file);
    let elsewhere = state.is_none_or(|m| m.session != sid);
    if !moved && !elsewhere && !state.is_some_and(|m| matches!(m.scan, Scan::Stale(_))) {
        return left;
    }
    let work = s.kernel.slots.get_mut(&WORK);
    if work.marks.len() >= KEEP && !work.marks.contains_key(&file) {
        work.marks.clear();
    }
    let marks = work.marks.entry(file.clone()).or_default();
    marks.seen = seen;
    if moved {
        marks.scan.step(Event::Changed(Depth::Text));
    }
    if elsewhere {
        marks.session = sid.clone();
        marks.scan.step(Event::Changed(Depth::History));
    }
    marks.scan.step(Event::Start);
    let Scan::Running(depth) = marks.scan else { return left };
    let agents = (depth == Depth::Text).then(|| marks.agents.clone());
    let delay = if depth == Depth::Text { PAUSE } else { Duration::ZERO };
    s.job_after(delay, move |server| {
        let found = repo::changes(server, &sid, &file.dir, &file.path, agents);
        Box::new(move |s: &mut App, tx| {
            let Some(marks) = s.kernel.slots.get_mut(&WORK).marks.get_mut(&file) else { return };
            if marks.scan.step(Event::Finished) {
                // Without a commit to compare with, or a checkout at all, there is nothing to mark.
                let found = found.unwrap_or(repo::Found { blocks: vec![], agents: HashSet::new() });
                marks.blocks = found.blocks;
                marks.agents = found.agents;
            }
            tx.instant();
        })
    });
    tx.instant();
    true
}

/// The mark on line `line`, from 1, of the source viewer.
pub(crate) fn line_change(s: &App, sid: &str, path: &str, line: u32) -> Option<LineChange> {
    if s.workspace_id() != Some(sid) {
        return None;
    }
    let marks = of(s, local(s)?, path)?;
    if marks.blocks.is_empty() {
        return None;
    }
    let lines = s.kernel.slots.get(&super::super::FILES).sessions.get(sid)?.docs.get(path)?.line_count();
    let block = marks.at(line as usize - 1, lines)?;
    Some(LineChange {
        kind: if block.new.is_empty() { ChangeKind::Removed } else { ChangeKind::Written },
        agent: block.agent,
        current: marks.current == Some(block.at),
    })
}

/// A press on that mark.
pub(crate) fn change_pressed(s: &mut App, sid: &str, path: &str, line: u32, tx: &mut Tx) {
    let Some(at) = tx.press_point() else { return };
    let Some(dir) = local(s).map(str::to_owned) else { return };
    let rect = [at.window_x - at.x, at.window_y - at.y, 14.0, LINE_H];
    peek::open(s, sid, File { dir, path: path.to_owned() }, line as usize - 1, rect, tx);
}

/// The editor's marks, by their first and last line from 0, and whether only gone lines are there.
pub(super) fn fills(s: &App, p: &Pal, file: &File, lines: usize) -> Vec<rune_kit::code_editor::GutterLineFill> {
    use rune_kit::code_editor::GutterLineFill;
    let look = opencode_code_view::CodeLook::new(p);
    let blocks = of(s, &file.dir, &file.path).map_or(&[][..], |m| &m.blocks);
    let overlap = overlaps(s, file);
    blocks
        .iter()
        .map(|b| {
            let color = match b.agent {
                _ if overlap => p.warning,
                true => look.agent_changed,
                false => look.changed,
            };
            match b.new.lines().count() {
                0 => GutterLineFill::line(b.at.min(lines - 1)).dot(color),
                n => GutterLineFill::new(b.at, b.at + n - 1).left_bar(3.0, color),
            }
        })
        .collect()
}

/// Whether `file` waits for a version to be picked.
fn overlaps(s: &App, file: &File) -> bool {
    s.kernel.slots.get(&WORK).documents.get(file).and_then(|d| d.edit.as_ref()).is_some_and(|e| e.overlap().is_some())
}

/// Shows the next lines to settle in the editor, with both versions open.
pub(super) fn settle_next(s: &mut App, sid: &str, file: &File, tx: &mut Tx) {
    let d = doc(s, file);
    d.mode = View::Edit;
    let Some(edit) = &d.edit else { return };
    let line = edit.input.line_of_byte(edit.input.focus);
    let Some(at) = after(s, file, line, true) else { return };
    let last = doc(s, file).edit.as_ref().map_or(0, |e| count(&e.input.text) - 1);
    let (sid, file) = (sid.to_owned(), file.clone());
    tx.instant();
    // The editor lays out before it can scroll, and scrolls before the lines have a place.
    s.job_after(LAYOUT, move |_| {
        Box::new(move |s: &mut App, tx| {
            editor::reveal(s, &sid, &file, at.min(last), LEAD * LINE_H, tx);
            s.job_after(LAYOUT, move |_| Box::new(move |s: &mut App, tx| editor::peek(s, &sid, &file, at.min(last), tx)));
        })
    });
}

/// Whether [`jump`] has somewhere to go.
pub(crate) fn can_jump(s: &App) -> bool {
    front(s).is_some_and(|(sid, file)| {
        of(s, &file.dir, &file.path).is_some_and(|m| !m.blocks.is_empty()) && lined(s, &sid, &file)
    })
}

/// Whether `file` shows its lines, rather than a rendering of them.
fn lined(s: &App, sid: &str, file: &File) -> bool {
    use crate::files::viewer::{Shown, shown};
    editing(s, file) || shown(s, sid, &file.path) == Shown::Source
}

pub(crate) fn next(s: &mut App, tx: &mut Tx) { jump(s, true, tx) }
pub(crate) fn previous(s: &mut App, tx: &mut Tx) { jump(s, false, tx) }

/// The jumps' keys while the editor has the keyboard: a text field takes ⌥⌘ and an arrow to go to
/// the ends of the text before any command sees them.
pub(super) fn key(s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let pressed = |id: &str, default: &str| {
        crate::keymap::overrides::command(id).map_or_else(|| Keybind::new(default).matches_tx(ev, tx), |bound| bound.matches_tx(ev, tx))
    };
    let down = pressed(NEXT, NEXT_KEY);
    let hit = (down || pressed(PREVIOUS, PREVIOUS_KEY)) && can_jump(s);
    if hit {
        jump(s, down, tx);
    }
    hit
}

/// To the change after the caret, or in the viewer after the one last jumped to while it is still
/// in view, and otherwise after the place a jump would have landed. Past the last, the first.
fn jump(s: &mut App, down: bool, tx: &mut Tx) {
    let Some((sid, file)) = front(s) else { return };
    close(s, tx);
    if editing(s, &file) {
        let Some(edit) = &doc(s, &file).edit else { return };
        let line = edit.input.line_of_byte(edit.input.focus);
        let Some(at) = after(s, &file, line, down) else { return };
        return editor::reveal(s, &sid, &file, at, LEAD * LINE_H, tx);
    }
    let viewer = editor::source_scroll(&sid, &file.path);
    let current = of(s, &file.dir, &file.path).and_then(|m| m.current);
    tx.read_presented(viewer.clone(), move |_: &mut App, frame, tx| {
        let Some((frame, _)) = frame else { return };
        let land = move |s: &mut App, line: usize, tx: &mut Tx| {
            let Some(at) = after(s, &file, line, down) else { return };
            if let Some(marks) = s.kernel.slots.get_mut(&WORK).marks.get_mut(&file) {
                marks.current = Some(at);
            }
            if let Some(d) = editor::source(s, &sid, &file.path) {
                d.scroll_to_line(&editor::source_scroll(&sid, &file.path), at as u32 + 1, false, tx);
            }
            tx.instant();
        };
        let row = current.map_or(0, |at| at + 1);
        tx.read_presented(format!("source:0:file:{row}"), move |s: &mut App, at, tx| {
            if let Some(current) = current
                && at.is_some_and(|(r, _)| r[1] + r[3] > frame[1] && r[1] < frame[1] + frame[3])
            {
                return land(s, current, tx);
            }
            let y = frame[1] + (LEAD + 0.5) * LINE_H;
            tx.text_at_in(viewer, frame[0] + frame[2] - 16.0, y, true, move |s: &mut App, hit, tx| {
                let line = hit.and_then(|h| h.key()?.strip_prefix("source:0:file:")?.parse::<usize>().ok());
                land(s, line.map_or(0, |n| n - 1), tx);
            });
        });
    });
}

/// The first line of the change after or before the one `line` is in.
fn after(s: &App, file: &File, line: usize, down: bool) -> Option<usize> {
    let blocks = &of(s, &file.dir, &file.path)?.blocks;
    let found = if down {
        blocks.iter().find(|b| b.at > line).or(blocks.first())
    } else {
        blocks.iter().rfind(|b| b.at < line).or(blocks.last())
    };
    found.map(|b| b.at)
}

/// The toolbar's count of changes and the buttons between them.
pub(super) fn bar(s: &App, p: &Pal, sid: &str, file: &File, width: f32) -> Option<El> {
    let count = of(s, &file.dir, &file.path)?.blocks.len();
    if count == 0 || !lined(s, sid, file) {
        return None;
    }
    let button = |key: &str, label: &str, turn: f32, go: fn(&mut App, &mut Tx)| {
        chip(p, key, "", false).label(label.to_owned()).w(24.0).px(0.0).help(label.to_owned()).child(icon(&ic::CHEVRON_DOWN, 14.0).rotate(turn).color(p.icon_muted)).on_press(go)
    };
    let what = if overlaps(s, file) { "overlap" } else { "change" };
    let label = if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") };
    Some(
        row()
            .key("deck-changes")
            .center_y()
            .children((width >= 560.0).then(|| text(label).font(META).color(p.faint).mr(2.0)))
            .child(button("deck-change-previous", "Previous change (⌥⌘↑)", std::f32::consts::PI, previous))
            .child(button("deck-change-next", "Next change (⌥⌘↓)", 0.0, next)),
    )
}
