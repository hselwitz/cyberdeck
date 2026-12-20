use super::{
    App, Document, Edit, El, File, LABEL, META, Pal, TextEdit, TextStyle, Tx, View, WORK, chip,
    col, doc, edited, local, reload, row, spacer, text,
};
use opencode_feature_panels::PanelViewCtx;
use rune::el;

pub(crate) fn render(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>) -> Option<El> {
    let dir = local(s)?;
    if ctx.plugin == "review" && !ctx.mobile && s.workspace_id() == Some(ctx.session_id) {
        return Some(super::repo::panel(s, p, ctx, dir));
    }
    if ctx.directory != dir || ctx.mobile || ctx.plugin != "file" {
        return None;
    }
    let path = ctx.tab.file.as_ref()?;
    if crate::files::data::is_outside(path) {
        return None;
    }
    let file = File {
        dir: dir.to_owned(),
        path: path.clone(),
    };
    let state = s.kernel.slots.get(&WORK);
    let blank = Document::default();
    let d = state.documents.get(&file).unwrap_or(&blank);
    let edit = matches!(d.mode, View::Edit);
    let paused = d.edit.as_ref().is_some_and(|e| e.paused);
    let preview_file = file.clone();
    let edit_file = file.clone();
    let diff_file = file.clone();
    let mut bar = row()
        .w_full()
        .h(36.0)
        .px(8.0)
        .center_y()
        .gap(3.0)
        .fill(p.layer1)
        .child(
            chip(
                p,
                "deck-preview",
                "Preview",
                matches!(d.mode, View::Preview),
            )
            .on_press(move |s: &mut App, tx: &mut Tx| {
                let d = doc(s, &preview_file);
                d.mode = View::Preview;
                if !paused {
                    d.error = None;
                }
                reload(s, &preview_file);
                tx.instant();
            }),
        )
        .child(
            chip(p, "deck-edit", "Edit", edit)
                .on_press(move |s: &mut App, tx: &mut Tx| begin(s, &edit_file, tx)),
        )
        .children((!opencode_kit::path::is_scratch(dir)).then(|| {
            chip(p, "deck-file-diff", "Diff", false)
                .help("Open this file in Files Changed")
                .on_press(move |s: &mut App, tx: &mut Tx| super::open(s, Some(&diff_file.path), tx))
        }))
        .child(spacer());
    if edit {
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
        .children(super::repo::compact(s, p, ctx))
        .child(bar)
        .child(el().w_full().h(1.0).fill(p.border_muted));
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
        let key = file.clone();
        outer = outer.child(
            row()
                .w_full()
                .px(8.0)
                .center_y()
                .child(
                    text("Copy edits before reloading.")
                        .font(LABEL)
                        .color(p.warning)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(
                    chip(p, "deck-reload", "Discard edits and reload", false).on_press(
                        move |s: &mut App, tx: &mut Tx| {
                            doc(s, &key).edit = None;
                            begin(s, &key, tx);
                        },
                    ),
                ),
        );
    }
    let content = match &d.mode {
        View::Preview => crate::plugin_host::panels::render(s, p, ctx),
        View::Edit => editor(p, file, d.edit.as_ref()?),
    };
    Some(outer.child(content))
}

pub(super) fn begin(s: &mut App, file: &File, tx: &mut Tx) {
    if local(s) != Some(&file.dir) {
        return;
    }
    let d = doc(s, file);
    if !d.edit.as_ref().is_some_and(|e| e.paused) {
        let disk = match file.read() {
            Ok(t) => t,
            Err(err) => {
                d.error = Some(err.to_string());
                tx.instant();
                return;
            }
        };
        if d.edit.as_ref().is_none_or(|e| e.expected != disk) {
            let crlf = disk.contains("\r\n") && !disk.replace("\r\n", "").contains('\n');
            d.edit = Some(Edit {
                input: TextEdit::new(if crlf {
                    disk.replace("\r\n", "\n")
                } else {
                    disk.clone()
                }),
                expected: disk,
                crlf,
                paused: false,
            });
        }
        d.error = None;
    }
    d.mode = View::Edit;
    tx.focus_when_shown("deck-editor", false);
    tx.instant();
}

fn editor(p: &Pal, file: File, edit: &Edit) -> El {
    let key = file.clone();
    let pos = file.clone();
    let font = TextStyle::new(13.0, 440.0).mono().lh(20.0);
    let lines = edit.input.text.bytes().filter(|b| *b == b'\n').count() + 1;
    let nums = (1..=lines)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let input = session_view::style::field(&edit.input, font)
        .key("deck-editor")
        .label(format!("Edit {}", file.path))
        .spellcheck(false)
        .selection_style(p.field_selection)
        .color(p.text)
        .line_home_end(true)
        .return_inserts_newline(true)
        .nowrap()
        .dir(rune::Direction::Ltr)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(move |s: &mut App| &mut doc(s, &key).edit.as_mut().unwrap().input)
        .on_input_change(move |s: &mut App, tx: &mut Tx| edited(s, &file, tx));
    let scroll_key = format!("deck-edit-scroll-{}/{}", pos.dir, pos.path);
    let area = col()
        .key(scroll_key.clone())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll_xy()
        .child(
            row()
                .w_full()
                .gap(12.0)
                .padding(12.0)
                .child(text(nums).font(font).color(p.faint).a11y_hidden())
                .child(el().w(1.0).fill(p.border_muted))
                .child(input),
        );
    super::scroll(area, scroll_key, &pos.dir, &pos.path, false)
}
