//! A change's old lines, opened from its mark, and Undo for that change alone. Where the same lines
//! changed on disk too, both versions, to pick one.
use super::super::save::{self, Pick, Save};
use super::super::{App, Edit, LABEL, META, View, WORK, chip, doc, edited, editor, panel, primary, repo};
use super::{Depth, Event, File, of};
use crate::overlays::layer;
use crate::palette::Elevate as _;
use opencode_kernel::AppOverlays;
use opencode_code_view::{CodeLook, LINE_H};
use rune::{Align, Cx, El, Side, Tx, col, el, row, spacer, text};

pub(crate) const OVERLAY: &str = "overlay.files.change";
/// The most old lines it draws. Longer ones are for the diff.
const LINES: usize = 200;

#[derive(Default)]
pub(in super::super) enum Peek {
    #[default]
    Closed,
    Change(Box<Open>),
    /// Undone while reading, where no keys bring it back.
    Undone(Box<Open>),
    /// Lines changed both here and on disk.
    Overlap(Box<Open>),
}

pub(in super::super) struct Open {
    session: String,
    file: File,
    block: repo::Block,
    /// The marked line's margin, in the window.
    rect: [f32; 4],
}

impl Peek {
    fn open(&self) -> Option<&Open> {
        match self {
            Self::Closed => None,
            Self::Change(open) | Self::Undone(open) | Self::Overlap(open) => Some(open),
        }
    }
}

fn set(s: &mut App, peek: Peek, tx: &mut Tx) {
    let was = s.kernel.slots.untracked(&WORK).peek.open().is_some();
    let open = peek.open().is_some();
    s.kernel.slots.get_mut(&WORK).peek = peek;
    match (was, open) {
        (false, true) => {
            let restore = tx.focused().map(str::to_owned);
            s.on_overlay_opened(OVERLAY, restore);
        }
        (true, false) => s.on_overlay_closed(OVERLAY),
        _ => {}
    }
    tx.instant();
}

/// Opens the change marked on `line`, from 0, beside `rect`.
pub(in super::super) fn open(s: &mut App, sid: &str, file: File, line: usize, rect: [f32; 4], tx: &mut Tx) {
    // The last line stands for lines gone from the end.
    let Some(block) = of(s, &file.dir, &file.path).and_then(|m| m.at(line, line + 1)).cloned() else { return };
    let overlap = super::overlaps(s, &file);
    let open = Box::new(Open { session: sid.to_owned(), file, block, rect });
    set(s, if overlap { Peek::Overlap(open) } else { Peek::Change(open) }, tx);
}

/// Closes it, and says whether it was open.
pub(in super::super) fn close(s: &mut App, tx: &mut Tx) -> bool {
    let open = s.kernel.slots.untracked(&WORK).peek.open().is_some();
    if open {
        set(s, Peek::Closed, tx);
    }
    open
}

/// Closes it when another file comes to the front.
pub(super) fn left(s: &mut App, front: Option<&File>) -> bool {
    let gone = s.kernel.slots.untracked(&WORK).peek.open().is_some_and(|open| Some(&open.file) != front);
    if gone {
        s.kernel.slots.get_mut(&WORK).peek = Peek::Closed;
        s.on_overlay_closed(OVERLAY);
    }
    gone
}

/// The bytes of whole lines `want` from line `at` of `text`, if they are what's there.
fn find(text: &str, at: usize, want: &str) -> Option<std::ops::Range<usize>> {
    let start = match at {
        0 => 0,
        n => text.match_indices('\n').nth(n - 1).map_or(text.len(), |(i, _)| i + 1),
    };
    let end = start + want.len();
    (text.get(start..end)? == want && (want.is_empty() || want.ends_with('\n') || end == text.len())).then_some(start..end)
}

fn lf(edit: &Edit, text: &str) -> String {
    if edit.crlf { text.replace("\r\n", "\n") } else { text.to_owned() }
}

/// Puts the old lines back through the document's own text, so it saves, records and undoes as
/// typing does. The checks are for what an agent or the editor did since the mark was read.
fn undo(s: &mut App, tx: &mut Tx) {
    let Peek::Change(open) = std::mem::take(&mut s.kernel.slots.get_mut(&WORK).peek) else { return };
    s.on_overlay_closed(OVERLAY);
    tx.instant();
    let file = open.file.clone();
    let reading = !matches!(doc(s, &file).mode, View::Edit);
    if let Err(why) = put_back(s, &open, tx) {
        return crate::status_toast::fail(s, "Couldn't undo this change", why);
    }
    if reading {
        editor::show(s, &open.session, &file);
        return set(s, Peek::Undone(open), tx);
    }
    editor::focus(tx);
}

fn put_back(s: &mut App, open: &Open, tx: &mut Tx) -> Result<(), String> {
    let file = &open.file;
    if crate::shell::activity::editing(s, &file.dir, &file.path).is_some() {
        return Err("An agent is editing this file. Retry when it finishes.".into());
    }
    if doc(s, file).edit.as_ref().is_some_and(Edit::paused) {
        return Err("Resolve paused edits in this file first.".into());
    }
    if !panel::load(s, file, false) {
        return Err(doc(s, file).error.take().unwrap_or_else(|| "The file couldn't be read.".into()));
    }
    let moved = "The file changed since. Its marks are being read again.";
    let edit = doc(s, file).edit.as_mut().ok_or(moved)?;
    let (old, new) = (lf(edit, &open.block.old), lf(edit, &open.block.new));
    let Some(range) = find(&edit.input.text, open.block.at, &new) else {
        if let Some(marks) = s.kernel.slots.get_mut(&WORK).marks.get_mut(file) {
            marks.scan.step(Event::Changed(Depth::Text));
        }
        return Err(moved.into());
    };
    let start = range.start;
    edit.input.set_selection(range.start, range.end);
    edit.input.insert(&old);
    edit.input.set_caret(start);
    edited(s, file, tx);
    saved(s, file)
}

fn pick(s: &mut App, pick: Pick, tx: &mut Tx) {
    let Peek::Overlap(open) = std::mem::take(&mut s.kernel.slots.get_mut(&WORK).peek) else { return };
    s.on_overlay_closed(OVERLAY);
    if !save::pick(s, &open.file, &open.block, pick) {
        crate::status_toast::fail(s, "Couldn't use that version", "These lines changed since. Open their mark again.");
    }
    editor::focus(tx);
    tx.instant();
}

/// Why the last edit didn't reach the disk, if it didn't.
fn saved(s: &mut App, file: &File) -> Result<(), String> {
    let d = doc(s, file);
    // Held text saves by itself in a moment.
    if d.edit.as_ref().is_some_and(|e| matches!(e.save, Save::Failed | Save::Overlap(_))) {
        return Err(d.error.clone().unwrap_or_default());
    }
    Ok(())
}

fn redo(s: &mut App, tx: &mut Tx) {
    let Peek::Undone(open) = std::mem::take(&mut s.kernel.slots.get_mut(&WORK).peek) else { return };
    s.on_overlay_closed(OVERLAY);
    tx.instant();
    let back = Open { block: repo::Block { old: open.block.new.clone(), new: open.block.old.clone(), ..open.block.clone() }, ..*open };
    match put_back(s, &back, tx) {
        Ok(()) => editor::show(s, &back.session, &back.file),
        Err(why) => crate::status_toast::fail(s, "Couldn't put the change back", why),
    }
}

pub(crate) fn view(s: &App, cx: &mut Cx<App>) -> Vec<El> {
    let peek = &s.kernel.slots.get(&WORK).peek;
    let Some(open) = peek.open() else { return vec![] };
    let p = &crate::palette::pal(s.dark(cx));
    let look = CodeLook::new(p);
    let block = &open.block;
    let window = rune::memo::layout_with("window", |r| (r[2], r[3])).unwrap_or((1280.0, 800.0));
    let width = (window.0 - open.rect[0] - 24.0).clamp(260.0, 620.0);
    let (out, new) = (block.old.lines().count(), block.new.lines().count());
    let head = |title: &str| row().w_full().h(36.0).pl(12.0).pr(4.0).gap(8.0).center_y().child(text(title.to_owned()).font(LABEL).color(p.text));
    let card = match peek {
        Peek::Undone(_) => head("Change undone").child(spacer()).child(chip(p, "deck-change-redo", "Put it back", false).on_press(redo)),
        Peek::Overlap(_) => {
            let (who, take) = if block.agent { ("Agent's version", "Use agent's") } else { ("Version on disk", "Use this") };
            let max = (window.1 * 0.25).clamp(60.0, 220.0);
            let part = |key: &str, title: &str, button: El, text: &str, fill, none: &str| {
                col().w_full().child(head(title).child(spacer()).child(button.h(26.0))).child(lines(p, &look, key, text, fill, none, max))
            };
            col()
                .w_full()
                .child(el().absolute(0.0, 0.0).w(3.0).h_full().fill(p.warning))
                .child(part("deck-overlap-mine", "Your version", primary(p, "deck-keep-mine", "Keep mine").on_press(|s: &mut App, tx: &mut Tx| pick(s, Pick::Mine, tx)), &block.new, look.bg, "You took these lines out."))
                .child(el().w_full().h(1.0).fill(p.border_muted))
                .child(part("deck-overlap-theirs", who, primary(p, "deck-use-theirs", take).on_press(|s: &mut App, tx: &mut Tx| pick(s, Pick::Theirs, tx)), &block.old, look.bg, "These lines were taken out."))
        }
        _ => {
            let title = if block.agent { "Agent's change" } else { "Change" };
            let ink = if block.agent { look.agent_changed } else { look.changed };
            let mut bar = head(title);
            if out > 0 {
                bar = bar.child(text(format!("−{out}")).font(META).color(p.diff_del));
            }
            if new > 0 {
                bar = bar.child(text(format!("+{new}")).font(META).color(p.diff_add));
            }
            let action = if block.loose {
                primary(p, "deck-change-undo", "Undo").h(26.0).on_press(undo)
            } else {
                text("Staged").font(LABEL).color(p.muted).pr(8.0).help("Unstage it to undo it here")
            };
            col()
                .w_full()
                .child(el().absolute(0.0, 0.0).w(3.0).h_full().fill(ink))
                .child(bar.child(spacer()).child(action))
                .child(el().w_full().h(1.0).fill(p.border_muted))
                .child(lines(p, &look, "deck-change-lines", &block.old, look.del.line, "Nothing was here before.", (window.1 * 0.4).clamp(80.0, 320.0)))
        }
    };
    let card = card
        .key("deck-change")
        .role("dialog")
        .label_static("What changed here")
        .anchored_rect(open.rect, Side::Bottom, Align::Start, 3.0)
        .w(width)
        .radius(8.0)
        .clip_rounded(8.0)
        .fill(p.layer1)
        .border(1.0, p.border)
        .elevate(p.floating)
        .on_press(|_: &mut App| {});
    let dismiss = el()
        .key("deck-change-dismiss")
        .a11y_hidden()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .preserve_focus_on_press(true)
        .on_press(|s: &mut App, tx: &mut Tx| {
            close(s, tx);
        });
    vec![dismiss, card]
}

/// One version's lines, or `none` in their place.
fn lines(p: &super::Pal, look: &CodeLook, key: &str, code: &str, fill: rune::Color, none: &str, max: f32) -> El {
    let out = code.lines().count();
    if out == 0 {
        return text(none.to_owned()).font(LABEL).color(p.muted).padding(12.0);
    }
    let mut shown = code.lines().take(LINES).collect::<Vec<_>>().join("\n").replace('\t', "  ");
    if shown.is_empty() {
        shown.push(' ');
    }
    let lines = text(shown).font(look.mono.lh(LINE_H)).color(look.plain).w_full().wrap_anywhere();
    let viewport = col().w_full().max_h(max).fill(look.bg);
    let body = col()
        .w_full()
        .py(6.0)
        .px(12.0)
        .fill(fill)
        .child(lines)
        .children((out > LINES).then(|| text(format!("{} more lines in View diff", out - LINES)).font(META).color(p.muted).pt(6.0)));
    session_view::scroller::scroller(key).build::<App>(p, viewport, body)
}

/// Registers the popover.
pub(crate) fn overlay() -> opencode_kernel::OverlayRegistration<App> {
    opencode_kernel::OverlayRegistration::<App>::new(OVERLAY)
        .with_render(layer::SURFACE_POPOVER, view)
        .above("overlay.home_projects")
        .with_dismiss(|s, tx| {
            close(s, tx);
        })
}
