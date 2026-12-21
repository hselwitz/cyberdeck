use super::super::{
    Selection,
    additions::{Added, Notice, Operation},
};
use super::{Action, App, El, LABEL, META, Pal, Tx, band, chip, command, edit, state};
use opencode_i18n::t;
use opencode_ui::focus::FocusExt;
use rune::{SurfaceFit, col, el, icon, row, spacer, text};
use rune_theme_opencode::icons;

pub(in super::super::super) fn added<'a>(s: &'a App, path: &str) -> Option<&'a Added> {
    let Selection::Ready { scope, files, .. } = &state(s).selection else {
        return None;
    };
    files
        .iter()
        .find(|pick| pick.file.path == path && pick.counts(scope).1 > 0)?
        .file
        .added
        .as_ref()
}

pub(in super::super::super) fn actions(p: &Pal, file: &Added, tree: bool) -> El {
    let staged = file.staged.is_some();
    let op = if staged {
        Operation::Unstage(file.clone())
    } else {
        Operation::Stage(file.clone())
    };
    let area = if tree { "tree" } else { "header" };
    let title = if staged {
        t!("ui.git.unstage")
    } else {
        t!("ui.git.stage")
    };
    let id = format!("deck-stage-{area}-{}", file.path);
    let stage = if tree {
        chip(p, &id, if staged { "−" } else { "+" }, staged)
    } else {
        chip(p, &id, title, staged)
    }
    .label(format!("{title} {}", file.path))
    .help(t!("ui.git.stageHelp", action = title, path = file.path))
    .on_press(move |s: &mut App, tx: &mut Tx| super::start(s, Action::File(op.clone()), tx));
    // Trashing a file is one press from losing it, so it stays off the
    // dense file list and lives in the file's own header, behind a confirm.
    if tree {
        return stage;
    }
    let file = file.clone();
    let trash = row()
        .key(format!("deck-trash-{area}-{}", file.path))
        .role("button")
        .label(t!("ui.git.trashLabel", path = file.path))
        .help(t!("ui.git.trashHelp"))
        .size(24.0, 24.0)
        .center()
        .radius(5.0)
        .focus_inset(p)
        .hover(p.hover)
        .child(icon(&icons::OUTLINE_TRASH, 15.0).color(p.icon_muted))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            edit(s).notice = Some(Notice::Confirm(file.clone()));
            tx.instant()
        });
    row().center_y().gap(2.0).child(stage).child(trash)
}

pub(super) fn notice(p: &Pal, notice: &Notice) -> El {
    let (title, cancel, confirm, op) = match notice {
        Notice::Confirm(file) => {
            let action = if file.staged.is_some() {
                t!("ui.git.unstageTrash")
            } else {
                t!("ui.git.trash")
            };
            (
                t!("ui.git.trashConfirm", action = action, path = file.path),
                t!("common.cancel"),
                t!("ui.git.trash"),
                Operation::Trash(file.clone()),
            )
        }
        Notice::Restore(saved) => (
            t!("ui.git.trashed", path = saved.file.path),
            t!("ui.git.done"),
            t!("ui.git.restore"),
            Operation::Restore(saved.clone()),
        ),
    };
    col()
        .w_full()
        .fill(p.layer1)
        .child(
            text(title)
                .font(LABEL)
                .color(p.text)
                .wrap()
                .px(10.0)
                .pt(8.0),
        )
        .child(
            band(p)
                .child(spacer())
                .child(chip(p, "deck-cancel-trash", cancel, false).on_press(
                    |s: &mut App, tx: &mut Tx| {
                        edit(s).notice = None;
                        tx.instant()
                    },
                ))
                .child(command(
                    p,
                    "deck-confirm-trash",
                    confirm,
                    true,
                    Action::File(op),
                )),
        )
}

pub(crate) fn preview(s: &App, p: &Pal, path: &str) -> Option<El> {
    let file = added(s, path)?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let picture = matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico" | "heic" | "tiff"
    );
    if !file.opaque && !picture && file.size > 0 {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let kind = if ext.is_empty() {
        opencode_i18n::t!("ui.git.fileKind").into()
    } else {
        ext.to_ascii_uppercase()
    };
    let size = match file.size {
        n if n >= 1048576 => format!("{:.1} MiB", n as f64 / 1048576.0),
        n if n >= 1024 => format!("{:.1} KiB", n as f64 / 1024.0),
        n => format!("{n} bytes"),
    };
    let open = path.to_owned();
    let header = band(p)
        .children(super::file_checkbox(s, p, path, "deck-check"))
        .child(
            text(name.to_string())
                .font(LABEL)
                .color(p.text)
                .min_w(0.0)
                .grow(1.0)
                .truncate_fade()
                .help(path.to_owned()),
        )
        .child(actions(p, file, false));
    // The plugin panel memoizes its render. Redraw it explicitly when the
    // selected bytes decode, even if the pointer hasn't moved since the click.
    let image = if !picture || file.size == 0 || file.size > 32 * 1024 * 1024 {
        None
    } else if let Some((digest, image)) = &state(s).image
        && *digest == file.sha256
    {
        image.as_ref()
    } else {
        let file = file.clone();
        let dir = state(s).dir.clone();
        s.later(Box::new(move |s, _| {
            if state(s).dir != dir || added(s, &file.path) != Some(&file) {
                return;
            }
            edit(s).image = Some((file.sha256.clone(), None));
            let cache = s.composer_ext.attach.store.image_cache();
            s.job_after(std::time::Duration::ZERO, move |_| {
                let image = file.image(&dir, &cache);
                Box::new(move |s, tx| {
                    if let Some((digest, slot)) = &mut edit(s).image
                        && *digest == file.sha256
                    {
                        *slot = image;
                        super::super::filter::redraw(s);
                        tx.instant();
                    }
                })
            });
        }));
        None
    };
    let content = if let Some(img) = image {
        el().w_full()
            .grow(1.0)
            .min_h(0.0)
            .pixels_fit(img.pixels(), SurfaceFit::Fit)
    } else {
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .gap(6.0)
            .child(
                text(if file.size == 0 {
                    opencode_i18n::t!("ui.git.emptyFile")
                } else {
                    opencode_i18n::t!("ui.git.newFile")
                })
                .font(LABEL)
                .color(p.text),
            )
            .child(
                text(format!("SHA-256 · {}", &file.sha256[..12]))
                    .font(META)
                    .color(p.muted)
                    .help(file.sha256.clone()),
            )
    };
    Some(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(header)
            .child(content)
            .child(
                band(p)
                    .child(text(format!("{kind} · {size}")).font(META).color(p.muted))
                    .child(spacer())
                    .child(chip(p, "deck-preview-added", opencode_i18n::t!("ui.git.preview"), false).on_press(
                        move |s: &mut App, tx: &mut Tx| {
                            s.open_workspace_file(&open, false, None, tx);
                        },
                    )),
            ),
    )
}
