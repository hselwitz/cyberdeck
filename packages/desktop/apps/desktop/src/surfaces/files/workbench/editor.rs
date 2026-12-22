//! The workbench's code editor: Rune's own [`CodeEditor`] over the document's text, drawn with the
//! source viewer's font, colours and wrapping so a file stays put when a click turns reading into
//! editing. The viewer keeps find, line comments and the largest files; this takes the keys.
use super::{App, Edit, El, File, Pal, STORE, Save, Tx, View, doc, edited, local, owns, position, reload};
use crate::files::FILES;
use crate::keymap::Bind;
use opencode_code_view::{CodeLook, LINE_H, TAB};
use rune::{InputPress, Key, KeyEvent, col};
use rune_kit::code_editor::{GutterEvent, GutterPhase};
use rune_kit::{CodeEditor, CodeLayoutOptions, CodeLayoutSnapshot, IndentStyle, SourceAnchor};
use std::{cell::Cell, rc::Rc};

/// The field inside the editor that takes the keys. [`CodeEditor`] names it itself.
const FIELD: &str = "input";
const EDITOR: &str = "deck-editor";
/// Room under the last line, as the source viewer leaves.
const TAIL: f32 = 160.0;
/// The lines read to learn how a file indents.
const SAMPLE: usize = 400;

/// Where a press on the source viewer landed: a 1-based line, and the byte in that line as the
/// viewer draws it (its tabs spread to spaces), or its end.
struct Place {
    line: u32,
    shown: Option<usize>,
}

pub(super) fn view(s: &App, p: &Pal, sid: &str, file: File, edit: &Edit, width: f32) -> El {
    let look = CodeLook::new(p);
    let mut kit = (*crate::palette::kit(p)).clone();
    kit.c.text_base = look.plain;
    // The viewer's line numbers sit on the code's own ground, with no rule beside them.
    kit.c.layer_01 = look.bg;
    kit.c.border_muted = look.bg;
    let wrap = wraps(s, sid, &file.path);
    let number_w = number_w(&look, &edit.input.text);
    let scroll_key = editor_scroll(&file);
    let (field, keys, clicks, pos) = (file.clone(), file.clone(), file.clone(), file.clone());
    let fills = super::marks::fills(s, p, &file, super::marks::count(&edit.input.text));
    let marked = file.clone();
    let sid = sid.to_owned();
    let owner = sid.clone();
    let editor = CodeEditor::new(&edit.input)
        .key(EDITOR)
        .label(format!("Edit {}", file.path))
        .language_opt(opencode_code_view::lang_for_path(&file.path).map(str::to_owned))
        .syntax_theme(look.syntax)
        .style(look.mono)
        .gutter_width(number_w)
        .padding(look.adv, 0.0)
        .wrap_anywhere(wrap)
        // The numbers follow wrapped lines only when told the width the text has.
        .wrap_width(wrap.then_some(width - number_w - 2.0 * look.adv))
        .indent(edit.indent)
        .auto_close_pairs(true)
        .selection_style(p.field_selection)
        .plain()
        .gutter_line_fills(fills)
        // The press selects the line as ever, and its mark opens as it's let go.
        .on_gutter_press(move |s: &mut App, press: GutterEvent, tx: &mut Tx| {
            let held = press.mods.shift || press.mods.cmd || press.mods.alt;
            if press.phase == GutterPhase::Up && press.line == press.anchor_line && press.clicks == 1 && !held {
                peek(s, &owner, &marked, press.line, tx);
            }
            false
        })
        .on_edit_opt(move |s: &mut App| doc(s, &field).edit.as_mut().map(|e| &mut e.input))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| key(s, &sid, &keys, ev, tx))
        .on_input_press(move |s: &mut App, press: &InputPress, tx: &mut Tx| second_click(s, &clicks, press, tx))
        .on_change(move |s: &mut App, tx: &mut Tx| edited(s, &file, tx))
        .build(&kit);
    let area = col()
        .key(scroll_key.clone())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(look.bg)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(editor)
        .child(col().w_full().h(TAIL).shrink_by(0.0));
    super::scroll(area, scroll_key, &pos.dir, &pos.path, false)
}

fn number_w(look: &CodeLook, text: &str) -> f32 {
    look.number_w((text.bytes().filter(|b| *b == b'\n').count() + 1).ilog10() + 1)
}

fn wraps(s: &App, sid: &str, path: &str) -> bool {
    s.kernel.slots.get(&FILES).sessions.get(sid).and_then(|ws| ws.docs.get(path)).is_none_or(|d| d.wrap())
}

/// The rows of `text` as the editor lays them out in a view `width` wide.
fn rows(s: &App, sid: &str, path: &str, text: &str, width: f32) -> CodeLayoutSnapshot {
    // Only its font is read, which light and dark share.
    let look = CodeLook::new(&crate::palette::pal(true));
    let mut opts = CodeLayoutOptions::new(look.mono);
    opts.wrap_anywhere = wraps(s, sid, path);
    opts.wrap_width = opts.wrap_anywhere.then_some(width - number_w(&look, text) - 2.0 * look.adv);
    CodeLayoutSnapshot::build(text, &[], opts)
}

fn editor_scroll(file: &File) -> String { format!("deck-edit-scroll-{}/{}", file.dir, file.path) }
pub(super) fn source_scroll(sid: &str, path: &str) -> String { format!("file-code-{sid}-{path}-scroll") }

/// Escape leaves the editor, and Find opens in the viewer, which searches the same text.
fn key(s: &mut App, sid: &str, file: &File, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // An open change goes at the first key, and Escape does no more than that.
    if super::marks::close(s, tx) && ev.key == Key::Escape {
        return true;
    }
    let Some(edit) = &doc(s, file).edit else { return false };
    if edit.input.is_composing() {
        return false;
    }
    if Bind::Find.matches_tx(ev, tx) {
        let query = Some(edit.input.selected()).filter(|q| !q.is_empty() && !q.contains('\n')).map(str::to_owned);
        finish(s, sid, file, tx);
        if let Some(d) = source(s, sid, &file.path) {
            if let Some(query) = query {
                d.find_input = rune::TextEdit::new(query);
            }
            d.handle_key(&source_scroll(sid, &file.path), ev, tx, &opencode_feature_files::host::FilesKeyMatch);
        }
        return true;
    }
    // Several carets fold to one first.
    if ev.key == Key::Escape && edit.input.carets().len() < 2 {
        finish(s, sid, file, tx);
        return true;
    }
    super::marks::key(s, ev, tx)
}

/// The second click of a double-click that began in the source viewer selects the word.
fn second_click(s: &mut App, file: &File, press: &InputPress, tx: &mut Tx) -> bool {
    let Some(edit) = &mut doc(s, file).edit else { return false };
    let Some(first) = edit.clicked.take() else { return false };
    let mods = press.mods();
    let near = press.glyph_offset().is_some_and(|at| at.abs_diff(edit.input.focus) <= 1);
    if !near || mods.shift || mods.cmd || mods.alt || first.elapsed().as_secs_f64() > tx.double_click_interval() {
        return false;
    }
    let word = word(&edit.input.text, edit.input.focus);
    edit.input.set_selection(word.start, word.end);
    true
}

/// The run of letters, digits and underscores around byte `at`.
fn word(text: &str, at: usize) -> std::ops::Range<usize> {
    let part = |c: &char| c.is_alphanumeric() || *c == '_';
    let before: usize = text[..at].chars().rev().take_while(part).map(char::len_utf8).sum();
    let after: usize = text[at..].chars().take_while(part).map(char::len_utf8).sum();
    at - before..at + after
}

pub(super) fn source<'a>(s: &'a mut App, sid: &str, path: &str) -> Option<&'a mut opencode_code_view::CodeDocState> {
    s.kernel.slots.get_mut(&FILES).sessions.get_mut(sid)?.docs.get_mut(path)
}

/// A click on line `line` of the source viewer puts the caret there, unless an agent is writing
/// the file or the click extends a selection.
pub(crate) fn pressed(s: &mut App, sid: &str, path: &str, line: u32, tx: &mut Tx) {
    let mods = tx.mods();
    if mods.shift || mods.cmd || mods.alt || !owns(s, sid, path) {
        return;
    }
    let Some(dir) = local(s).map(str::to_owned) else { return };
    if crate::shell::activity::editing(s, &dir, path).is_none() {
        enter(s, sid, File { dir, path: path.to_owned() }, Some(line), tx);
    }
}

/// Opens the editor where the source viewer stands: the caret under the press on `line`, or
/// without one at the first line in view. That line keeps its place on screen. The two views'
/// own offsets don't agree, since the viewer only measures the wrapped lines it has drawn.
pub(super) fn enter(_: &mut App, sid: &str, file: File, line: Option<u32>, tx: &mut Tx) {
    let press = tx.press_point().filter(|_| line.is_some());
    let sid = sid.to_owned();
    let viewer = source_scroll(&sid, &file.path);
    tx.read_presented(viewer.clone(), move |s: &mut App, frame, tx| {
        // A rendered preview has no lines: the caret goes where it was left.
        let Some((frame, _)) = frame else { return super::panel::load_editor(s, &file, false, tx) };
        // Without a press, the top row from its code side, clear of the line numbers.
        let [x, y] = press.map_or([frame[0] + frame[2] - 16.0, frame[1] + 1.0], |p| [p.window_x, p.window_y]);
        tx.text_at_in(viewer, x, y, true, move |s: &mut App, hit, tx| {
            super::panel::load_editor(s, &file, false, tx);
            // A selected line would send the viewer back to it instead of to where you were.
            if let Some(d) = source(s, &sid, &file.path) {
                d.set_selection(None);
            }
            let d = doc(s, &file);
            let (View::Edit, Some(edit)) = (&d.mode, &mut d.edit) else { return };
            let on = hit.as_ref().and_then(|h| h.key()?.strip_prefix("source:0:file:")?.parse().ok());
            let Some(target) = line.or(on) else { return };
            let shown = match line {
                Some(_) => hit.as_ref().filter(|_| on == line).map(|h| h.offset()),
                None => Some(0),
            };
            edit.input.set_caret(byte(&edit.input.text, &Place { line: target, shown }));
            edit.clicked = line.map(|_| rune::time::Instant::now());
            let (Some(hit), Some(on)) = (hit, on) else { return };
            let text = edit.input.text.to_string();
            let row = SourceAnchor::new(on as usize - 1, 0, 0, hit.rect()[1] - frame[1]);
            let y = rows(s, &sid, &file.path, &text, frame[2]).scroll_y_for_anchor(row);
            keep_position(&file, y);
        });
    });
}

/// Back to the source viewer at the same place, showing what was typed.
pub(super) fn finish(s: &mut App, sid: &str, file: &File, tx: &mut Tx) {
    let frame = Rc::new(Cell::new(0.0));
    let seen = frame.clone();
    let (at, owner) = (file.clone(), sid.to_owned());
    tx.read_presented(editor_scroll(file), move |_: &mut App, at, _| seen.set(at.map_or(0.0, |(rect, _)| rect[2])));
    tx.read_scroll_offset(editor_scroll(file), move |s: &mut App, pos, _| {
        let Some(pos) = pos else { return };
        let Some(text) = doc(s, &at).edit.as_ref().map(|e| e.input.text.to_string()) else { return };
        let row = rows(s, &owner, &at.path, &text, frame.get()).anchor_at_scroll_y(pos.offset[1]);
        // The viewer counts each line it hasn't drawn as one row.
        keep_position(&at, row.line as f32 * LINE_H - row.pixel_offset);
    });
    let d = doc(s, file);
    d.mode = View::Preview;
    show(s, sid, file);
    reload(s, file);
    tx.instant();
}

/// Shows the saved text in the source viewer, which reads the file through the service, a moment
/// later than this.
pub(super) fn show(s: &mut App, sid: &str, file: &File) {
    let saved = doc(s, file).edit.as_ref().filter(|e| e.save == Save::Ready).map(|e| e.input.text.to_string());
    if let Some(text) = saved
        && let Some(d) = source(s, sid, &file.path)
        && !(d.line_count() == text.split('\n').count() && text.split('\n').zip(1..).all(|(row, n)| d.line(n) == Some(row)))
    {
        d.set_text(&text);
    }
}

/// Puts the caret at the start of line `line`, from 0, and that line `above` points down the view.
pub(super) fn reveal(s: &mut App, sid: &str, file: &File, line: usize, above: f32, tx: &mut Tx) {
    let Some(edit) = &mut doc(s, file).edit else { return };
    edit.input.set_caret(edit.input.line_range(line).start);
    let (at, sid) = (file.clone(), sid.to_owned());
    tx.read_presented(editor_scroll(file), move |s: &mut App, frame, tx| {
        let Some((frame, _)) = frame else { return };
        let Some(text) = doc(s, &at).edit.as_ref().map(|e| e.input.text.to_string()) else { return };
        let y = rows(s, &sid, &at.path, &text, frame[2]).scroll_y_for_anchor(SourceAnchor::new(line, 0, 0, above));
        tx.scroll_to_y(editor_scroll(&at), y);
        tx.instant();
    });
    focus(tx);
    tx.instant();
}

/// Opens the change marked on line `line`, from 0, under that line.
fn peek(s: &mut App, sid: &str, file: &File, line: usize, tx: &mut Tx) {
    if !super::marks::marked(s, file, line) {
        return;
    }
    let (at, sid) = (file.clone(), sid.to_owned());
    tx.read_presented(editor_scroll(file), move |_: &mut App, frame, tx| {
        let Some((frame, _)) = frame else { return };
        tx.read_scroll_offset(editor_scroll(&at), move |s: &mut App, pos, tx| {
            let Some(text) = doc(s, &at).edit.as_ref().map(|e| e.input.text.to_string()) else { return };
            let top = rows(s, &sid, &at.path, &text, frame[2]).scroll_y_for_anchor(SourceAnchor::new(line, 0, 0, 0.0));
            let y = frame[1] + top - pos.map_or(0.0, |p| p.offset[1]);
            // The press selected the line, which the next key would replace.
            if let Some(edit) = &mut doc(s, &at).edit {
                edit.input.set_caret(edit.input.line_range(line).start);
            }
            super::marks::open(s, &sid, at, line, [frame[0], y, 14.0, LINE_H], tx);
        });
    });
}

fn keep_position(file: &File, y: f32) {
    crate::storage::set_json_owned(STORE, &position(&file.dir, &file.path), serde_json::json!([0.0, y]));
}

/// The byte of `text` at `place`.
fn byte(text: &str, place: &Place) -> usize {
    let start = match place.line {
        0 | 1 => 0,
        n => text.match_indices('\n').nth(n as usize - 2).map_or(text.len(), |(i, _)| i + 1),
    };
    let row = text[start..].split('\n').next().unwrap_or_default();
    let Some(target) = place.shown else { return start + row.len() };
    let (mut shown, mut column) = (0, 0);
    for (i, ch) in row.char_indices() {
        if shown >= target {
            return start + i;
        }
        let tab = TAB as usize - column % TAB as usize;
        let (bytes, columns) = if ch == '\t' { (tab, tab) } else { (ch.len_utf8(), 1) };
        shown += bytes;
        column += columns;
    }
    start + row.len()
}

pub(super) fn focus(tx: &mut Tx) {
    tx.focus_when_shown_in(EDITOR, FIELD, false);
}

/// How `text` indents: tabs if its first indented line uses one, otherwise its narrowest step.
pub(super) fn indent(text: &str) -> IndentStyle {
    let mut step = None;
    for line in text.lines().take(SAMPLE) {
        if line.starts_with('\t') {
            return IndentStyle::Tabs;
        }
        let spaces = line.len() - line.trim_start_matches(' ').len();
        // One space is a doc comment's ` *`, and a blank line says nothing.
        if spaces > 1 && spaces < line.len() {
            step = Some(step.map_or(spaces, |s: usize| s.min(spaces)));
        }
    }
    IndentStyle::Spaces(step.unwrap_or(4).min(8))
}
