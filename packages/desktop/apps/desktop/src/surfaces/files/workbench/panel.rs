use super::{
    App, Document, Edit, El, File, LABEL, META, Pal, TextEdit, Tx, View, Save, WORK, chip,
    col, doc, edited, editor, local, reload, row, text,
};
use crate::files::explorer;
use crate::files::viewer::{Shown, shown};
use opencode_feature_panels::PanelViewCtx;
use opencode_ui::focus::FocusExt;
use rune::el;

pub(crate) fn render(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>) -> Option<El> {
    if ctx.mobile || s.workspace_id() != Some(ctx.session_id) {
        return None;
    }
    if ctx.plugin == "review" {
        return Some(super::repo::panel(s, p, ctx, local(s)?));
    }
    if ctx.plugin != "file" || s.narrow() || !rune::Tracked::untracked(&s.plugins).is_builtin_plugin("file") {
        return None;
    }
    let document = |width| {
        let ctx = &PanelViewCtx { pane_size: (width, ctx.pane_size.1), ..*ctx };
        if let Some(path) = ctx.tab.file.as_deref()
            && super::owns(s, ctx.session_id, path)
            && local(s) == Some(ctx.directory)
        {
            return file_view(s, p, ctx, path, width);
        }
        crate::plugin_host::panels::render(s, p, ctx)
    };
    if ctx.pane != crate::panels::SessionPane::Side {
        return Some(document(ctx.pane_size.0));
    }
    Some(explorer::layout(s, p, ctx, document))
}

fn file_view(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>, path: &str, width: f32) -> El {
    let dir = ctx.directory;
    let file = File {
        dir: dir.to_owned(),
        path: path.to_owned(),
    };
    let state = s.kernel.slots.get(&WORK);
    let blank = Document::default();
    let d = state.documents.get(&file).unwrap_or(&blank);
    let edit = matches!(d.mode, View::Edit);
    let paused = d.edit.as_ref().is_some_and(|e| e.paused());
    let owner = crate::shell::activity::editing(s, dir, path);
    let preview_file = file.clone();
    let edit_file = file.clone();
    let sid = ctx.session_id.to_owned();
    let shown = shown(s, ctx.session_id, path);
    let diff_file = file.clone();
    let mut bar = row()
        .w_full()
        .h(34.0)
        .px(8.0)
        .center_y()
        .gap(3.0)
        .fill(p.layer1)
        .child(
            text(path.to_owned())
                .font(META)
                .color(p.muted)
                .help(path.to_owned())
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate_head(),
        )
        .children(super::marks::bar(s, p, ctx.session_id, &file, width))
        .children((shown == Shown::Preview).then(|| {
            chip(
                p,
                "deck-preview",
                "Preview",
                matches!(d.mode, View::Preview),
            )
            .role("tab")
            .checked(!edit)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                let d = doc(s, &preview_file);
                d.mode = View::Preview;
                if !paused {
                    d.error = None;
                }
                reload(s, &preview_file);
                tx.instant();
            })
        }))
        .children((edit || shown != Shown::Media).then(|| {
            let preview = shown == Shown::Preview;
            let label = if edit && !preview { "Done" } else { "Edit" };
            let chip = chip(p, "deck-edit", label, edit && preview)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if !edit {
                        editor::enter(s, &sid, edit_file.clone(), None, tx);
                    } else if !preview {
                        editor::finish(s, &sid, &edit_file, tx);
                    }
                });
            match (preview, edit) {
                (true, _) => chip.role("tab").checked(edit),
                (false, true) => chip.help("Stop editing (Esc)"),
                (false, false) => chip.help("Edit this file, or click in the code"),
            }
        }))
        .children((!opencode_kit::path::is_scratch(dir)).then(|| {
            chip(
                p,
                "deck-file-diff",
                if width >= 440.0 { "View diff" } else { "Diff" },
                false,
            )
            .help("Open this file in Changes")
            .on_press(move |s: &mut App, tx: &mut Tx| super::open(s, Some(&diff_file.path), tx))
        }));
    if edit && owner.is_none() && width >= 480.0 {
        bar = bar.child(
            text(if paused {
                "Autosave paused"
            } else {
                "Autosaved"
            })
            .font(META)
            .color(if paused { p.danger } else { p.muted }),
        );
    }
    let mut outer = col()
        .key(format!("deck-document-{dir}/{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(bar.child(crate::files::viewer::workbench_actions(
            s,
            p,
            ctx.session_id,
            path,
            edit,
            width < 420.0,
        )))
        .child(el().w_full().h(1.0).fill(p.border_muted));
    if let Some(owner) = owner {
        let label = super::editing_label(s, owner);
        let activity = crate::shell::activity::current(s, owner);
        let ink = activity.ink(p);
        let owner = owner.to_owned();
        let note = if edit { "Autosave paused" } else { "View session" };
        outer = outer.child(row().key("deck-agent-edit").w_full().h(29.0).center_y().px(10.0).gap(7.0)
            .fill(ink.alpha(0.07)).role("button").label(format!("{label} · {note}")).help("Open the agent session")
            .focus_inset(p).hover(p.hover).press(p.pressed)
            .children(activity.dot(p))
            .child(text(label).font(LABEL).color(ink).min_w(0.0).grow(1.0).shrink().truncate_fade())
            .child(text(note).font(LABEL).color(p.muted))
            .on_press(move |s: &mut App, tx: &mut Tx| s.open(&owner, tx)));
    }
    if let Some(error) = &d.error {
        outer = outer.child(
            text(error.clone())
                .font(LABEL)
                .color(p.warning)
                .w_full()
                .wrap()
                .padding(8.0),
        );
    }
    if paused {
        let copy = file.clone();
        let resume = file.clone();
        let discard = file.clone();
        let held = d.edit.as_ref().is_some_and(|e| e.save == Save::Held);
        let actions = if width < 370.0 && held && owner.is_none() { col() } else { row().center_y() };
        outer = outer.child(actions.w_full().px(8.0).gap(4.0)
            .child(chip(p, "deck-copy-buffer", "Copy my text", false)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Some(edit) = &doc(s, &copy).edit { tx.copy(edit.input.text.to_string()); }
                }))
            .children((owner.is_none() && held).then(|| {
                chip(p, "deck-resume", "Resume saving", false)
                    .help("Save only if the file still matches your last saved version")
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        if crate::shell::activity::editing(s, &resume.dir, &resume.path).is_some() { return; }
                        let d = doc(s, &resume);
                        let Some(edit) = &mut d.edit else { return };
                        if edit.save != Save::Held { return; }
                        if resume.read().as_ref().ok() != Some(&edit.expected) {
                            edit.save = Save::Conflict;
                            d.error = Some("File changed on disk. Your edits are still in this window.".into());
                            tx.instant();
                            return;
                        }
                        edit.save = Save::Ready;
                        d.error = None;
                        edited(s, &resume, tx);
                        tx.instant();
                    })
            }))
            .children(owner.is_none().then(|| {
                chip(p, "deck-reload", "Discard edits and reload", false)
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        if crate::shell::activity::editing(s, &discard.dir, &discard.path).is_some() { return; }
                        load_editor(s, &discard, true, tx);
                    })
            })));
    }
    let content = match (&d.mode, &d.edit) {
        (View::Edit, Some(edit)) => editor::view(s, p, ctx.session_id, file, edit, width),
        _ => crate::plugin_host::panels::render(s, p, ctx),
    };
    outer.child(content)
}

// Only an explicit discard can replace a paused buffer, and only after a successful read.
pub(super) fn load_editor(s: &mut App, file: &File, discard: bool, tx: &mut Tx) {
    if local(s) != Some(&file.dir) {
        return;
    }
    tx.instant();
    if !load(s, file, discard) {
        return;
    }
    doc(s, file).mode = View::Edit;
    s.promote_preview_tab(&crate::files::data::file_tab_key(&file.path));
    editor::focus(tx);
}

/// Reads `file` into its editor's text, unless that already holds it or edits are paused there.
pub(super) fn load(s: &mut App, file: &File, discard: bool) -> bool {
    let d = doc(s, file);
    if discard || !d.edit.as_ref().is_some_and(Edit::paused) {
        let disk = match file.read() {
            Ok(t) => t,
            Err(err) => {
                if let Some(edit) = &mut d.edit { edit.save = Save::Conflict; }
                d.error = Some(err.to_string());
                return false;
            }
        };
        if discard || d.edit.as_ref().is_none_or(|e| e.expected != disk) {
            let crlf = disk.contains("\r\n") && !disk.replace("\r\n", "").contains('\n');
            let mut input = TextEdit::new(if crlf {
                disk.replace("\r\n", "\n")
            } else {
                disk.clone()
            });
            input.set_caret(0);
            d.edit = Some(Edit {
                input,
                indent: editor::indent(&disk),
                expected: disk,
                last_session: None,
                crlf,
                save: Save::Ready,
                clicked: None,
            });
        }
        d.error = None;
    }
    true
}
