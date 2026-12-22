//! How the editor's text reaches the disk while agents write there too. Each edit saves at once.
//! While an agent works on the file edits wait, and then the two are combined. Lines both
//! changed are the reader's to settle, in [`super::marks`].
use super::merge::{Merged, merge};
use super::{App, Document, Edit, File, Tx, WORK, around, doc, issue, local, marks, reload, repo};
use rune::TextEdit;
use std::{ops::Range, time::Duration};

pub(super) enum Save {
    /// Edits go to the disk as they are made.
    Ready,
    /// Edits wait for the file to be free, and then settle.
    Held(Writer),
    /// Lines changed here and on disk. Nothing is saved until each has its version.
    Overlap(Box<Overlap>),
    /// The file can't be read or written.
    Failed,
}

/// Who else changed the file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Writer {
    Agent,
    Other,
}

pub(super) struct Overlap {
    pub by: Writer,
    /// The text on disk, with the lines from before both changes at each spot.
    base: String,
    /// A mark for each spot: `old` is the disk's version and `new` the editor's.
    pub marks: marks::Marks,
    spots: Vec<Place>,
}

/// A spot's bytes in the editor's text and in [`Overlap::base`].
struct Place {
    here: Range<usize>,
    base: Range<usize>,
}

#[derive(Clone, Copy)]
pub(super) enum Pick {
    Mine,
    Theirs,
}

/// `text` with the editor's line endings, and whether the file's own are CRLF throughout.
pub(super) fn endings(text: &str) -> (String, bool) {
    let lf = text.replace("\r\n", "\n");
    let crlf = lf.len() != text.len() && text.matches('\n').count() == text.len() - lf.len();
    (if crlf { lf } else { text.to_owned() }, crlf)
}

impl Edit {
    pub(super) fn paused(&self) -> bool {
        !matches!(self.save, Save::Ready)
    }

    pub(super) fn overlap(&self) -> Option<&Overlap> {
        match &self.save {
            Save::Overlap(overlap) => Some(overlap),
            _ => None,
        }
    }

    /// The text as the file holds it.
    fn saved_text(&self) -> String {
        if self.crlf { self.input.text.replace('\n', "\r\n") } else { self.input.text.to_string() }
    }

    /// Combines the text with `disk`, as one step ⌘Z can undo, with the caret on the same text.
    /// `busy` while an agent is still at the file.
    fn settle(&mut self, disk: &str, by: Writer, busy: bool) {
        let (base, by) = match std::mem::replace(&mut self.save, Save::Held(by)) {
            Save::Overlap(was) => (was.base, if was.by == Writer::Agent { was.by } else { by }),
            _ => (endings(&self.expected).0, by),
        };
        let (theirs, crlf) = endings(disk);
        let Merged { edits, base, spots } = merge(&base, &self.input.text, &theirs);
        replace(&mut self.input, edits);
        self.crlf = crlf;
        disk.clone_into(&mut self.expected);
        if spots.is_empty() {
            if !busy || self.saved_text() == self.expected {
                self.save = Save::Ready;
            }
            return;
        }
        let text = &self.input.text;
        let blocks = spots
            .iter()
            .map(|spot| repo::Block {
                at: text[..spot.mine.start].matches('\n').count(),
                old: spot.theirs.clone(),
                new: text[spot.mine.clone()].to_owned(),
                agent: by == Writer::Agent,
                loose: false,
            })
            .collect();
        let spots = spots.into_iter().map(|spot| Place { here: spot.mine, base: spot.base }).collect();
        self.save = Save::Overlap(Box::new(Overlap { by, base, marks: marks::Marks::overlap(blocks), spots }));
    }

    /// Settles the spot marked by `block`, if it is still there.
    fn pick(&mut self, block: &repo::Block, pick: Pick) -> bool {
        let Save::Overlap(overlap) = &mut self.save else { return false };
        let Some(i) = overlap.marks.position(block).filter(|_| !self.input.is_composing()) else { return false };
        let by = overlap.by;
        let Place { here, base } = &overlap.spots[i];
        if let Pick::Theirs = pick {
            replace(&mut self.input, vec![(here.clone(), block.old.clone())]);
        }
        // With their lines taken as the old ones, at most the editor's text differs there.
        overlap.base.replace_range(base.clone(), &block.old);
        // The other spots move, even if the file can't be read now.
        self.settle(&self.expected.clone(), by, true);
        true
    }
}

/// Makes `edits` to `input` in one step, and leaves the selection on the text it was on.
fn replace(input: &mut TextEdit, edits: Vec<(Range<usize>, String)>) {
    let text = input.text.to_string();
    // Down to the characters that differ, so a caret elsewhere on a line stays put.
    let edits: Vec<_> = edits
        .into_iter()
        .map(|(at, new)| {
            let (head, tail) = around(&text[at.clone()], &new);
            (at.start + head..at.end - tail, new[head..new.len() - tail].to_owned())
        })
        .collect();
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else { return };
    let (start, end) = (first.0.start, last.0.end);
    let mut next = String::new();
    let mut done = start;
    for (at, new) in &edits {
        next.push_str(&text[done..at.start]);
        next.push_str(new);
        done = at.end;
    }
    let moved = |caret: usize| {
        let mut grown = 0;
        for (at, new) in &edits {
            if caret <= at.start {
                break;
            }
            if caret < at.end {
                return at.start.saturating_add_signed(grown) + new.floor_char_boundary(caret - at.start);
            }
            grown += new.len() as isize - at.len() as isize;
        }
        caret.saturating_add_signed(grown)
    };
    let (anchor, focus) = (moved(input.anchor), moved(input.focus));
    input.set_selection(start, end);
    input.insert(&next);
    input.set_selection(anchor, focus);
}

/// What the document says about its text, for the state its edits are in.
fn notice(edit: &Edit) -> Option<String> {
    match &edit.save {
        Save::Ready | Save::Failed => None,
        Save::Held(_) => Some("Your edits stay in this window until the agent finishes, then save together with its changes.".into()),
        Save::Overlap(overlap) => {
            let who = match overlap.by {
                Writer::Agent => "You and an agent both changed",
                Writer::Other => "The file on disk also changed",
            };
            let lines = match overlap.spots.len() {
                1 => "the same lines".to_owned(),
                n => format!("the same lines in {n} places"),
            };
            Some(format!("{who} {lines}. Pick a version to go on saving."))
        }
    }
}

fn busy(s: &App, file: &File) -> bool {
    crate::shell::activity::editing(s, &file.dir, &file.path).is_some()
}

/// The editor's text changed.
pub(super) fn edited(s: &mut App, file: &File, tx: &mut Tx) {
    if local(s) != Some(&file.dir) {
        return;
    }
    let session = s.active_session_id().map(str::to_owned);
    let busy = busy(s, file);
    let Document { edit: Some(edit), error, .. } = doc(s, file) else { return };
    edit.session = session;
    match edit.save {
        Save::Ready if busy => {
            edit.save = Save::Held(Writer::Agent);
            *error = notice(edit);
        }
        Save::Ready => write(s, file),
        // The new text may no longer be at odds with the disk.
        Save::Overlap(_) => settle(s, file, Writer::Other),
        Save::Held(_) | Save::Failed => return,
    }
    tx.instant();
}

/// Brings the file's text into the editor's, and saves the result once nothing is in the way.
pub(super) fn settle(s: &mut App, file: &File, by: Writer) {
    let busy = busy(s, file);
    let Some(Document { edit: Some(edit), error, .. }) = s.kernel.slots.get_mut(&WORK).documents.get_mut(file) else { return };
    let disk = match file.read() {
        Ok(disk) => disk,
        Err(why) => {
            // The spots stay, for when the file can be read again.
            if edit.overlap().is_none() {
                edit.save = Save::Failed;
            }
            *error = Some(why.to_string());
            return;
        }
    };
    if disk == edit.expected && !edit.paused() {
        return;
    }
    // Text on its way from an input method can't move. It settles when it lands.
    if edit.input.is_composing() {
        if edit.overlap().is_none() {
            edit.save = Save::Held(by);
        }
        return;
    }
    edit.settle(&disk, by, busy);
    *error = notice(edit);
    if !edit.paused() {
        write(s, file);
    }
}

/// Settles the edits that waited, once their files are free. Whether it did any.
pub(super) fn poll(s: &mut App) -> bool {
    let Some(dir) = local(s) else { return false };
    let waiting = |d: &Document| match &d.edit {
        Some(Edit { save: Save::Held(by), input, .. }) if !input.is_composing() => Some(*by),
        _ => None,
    };
    let documents = &s.kernel.slots.untracked(&WORK).documents;
    let ready: Vec<_> = documents
        .iter()
        .filter(|(file, _)| file.dir == dir)
        .filter_map(|(file, d)| Some((file.clone(), waiting(d)?)))
        .filter(|(file, _)| !busy(s, file))
        .collect();
    for (file, by) in &ready {
        settle(s, file, *by);
    }
    !ready.is_empty()
}

/// Settles one spot. Whether it was still there.
pub(super) fn pick(s: &mut App, file: &File, block: &repo::Block, pick: Pick) -> bool {
    let found = doc(s, file).edit.as_mut().is_some_and(|edit| edit.pick(block, pick));
    settle(s, file, Writer::Other);
    found
}

/// Tries again after a failure.
pub(super) fn retry(s: &mut App, file: &File) {
    if let Some(edit) = &mut doc(s, file).edit
        && matches!(edit.save, Save::Failed)
    {
        edit.save = Save::Held(Writer::Other);
    }
    settle(s, file, Writer::Other);
}

fn write(s: &mut App, file: &File) {
    let Document { edit: Some(edit), error, .. } = doc(s, file) else { return };
    let next = edit.saved_text();
    if next == edit.expected {
        return;
    }
    match file.replace(Some(&edit.expected), &next, false) {
        Ok(()) => {
            if let Some(id) = &edit.session {
                repo::record(id, file, &edit.expected, &next, edit.last_session.as_ref() == Some(id));
            }
            edit.last_session.clone_from(&edit.session);
            let old = std::mem::replace(&mut edit.expected, next.clone());
            *error = None;
            marks::typed(s, file, &old, &next);
            repo::invalidate(s);
        }
        // Another writer came first. The next poll takes its text in.
        Err(_) if file.read().is_ok_and(|disk| disk != edit.expected) => edit.save = Save::Held(Writer::Other),
        Err(why) => {
            edit.save = Save::Failed;
            *error = Some(why.to_string());
        }
    }
    let serial = issue(s, file);
    let file = file.clone();
    s.job_after(Duration::from_millis(350), move |_| {
        Box::new(move |s: &mut App, _| {
            let latest = s.kernel.slots.untracked(&WORK).documents.get(&file).is_some_and(|d| d.request == serial);
            if latest && local(s) == Some(&file.dir) {
                reload(s, &file);
            }
        })
    });
}
