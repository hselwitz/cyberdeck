//! Local actions for the bundled Files Changed panel. Keep its tree, navigation,
//! line comments, syntax highlighting and unified/split rendering intact.
use super::{
    App, El, File, LABEL, PREF, Pal, STORE, Tx, WORK, chip, col, git, local, refresh, row, spacer,
    text,
};
use crate::code_view::DiffViewer;
use crate::review::{ChangeMode, SessionReview};
use opencode_feature_panels::PanelViewCtx;
use opencode_ui::focus::FocusExt;
use rune::{el, icon};
use rune_kit::diff::{DiffRowKind, FileDiff, FileStatus};
use std::{collections::HashMap, sync::Arc, time::Duration};

#[derive(Default)]
pub(super) enum Operation {
    #[default]
    Idle,
    Confirm(File, Arc<[git::Block]>),
    Applying(File),
    Failed(File, String),
    Restored(File, git::Replacement),
}

impl Operation {
    fn file(&self) -> Option<&File> {
        match self {
            Self::Idle => None,
            Self::Confirm(f, _) | Self::Applying(f) | Self::Failed(f, _) | Self::Restored(f, _) => {
                Some(f)
            }
        }
    }
}

fn eligible(diff: &FileDiff) -> bool {
    !diff.binary
        && matches!(diff.status, FileStatus::Modified | FileStatus::Deleted)
        && !diff.hunks.is_empty()
        && diff.hunks.iter().map(|h| h.lines.len()).sum::<usize>() <= 10000
}

// The native Git view compares HEAD with disk. Intersect its blocks with the
// index-to-disk diff so staged-only lines have no destructive affordance.
#[derive(Default)]
pub(super) enum Inspection {
    #[default]
    Idle,
    Reading(File, u64),
    Ready(File, u64, Arc<[git::Block]>),
}

impl Inspection {
    fn get(&self, file: &File, revision: u64) -> Option<&Arc<[git::Block]>> {
        match self {
            Self::Ready(f, rev, blocks) if file == f && revision == *rev => Some(blocks),
            _ => None,
        }
    }
}

fn inspect(s: &App, file: &File, revision: u64) {
    let file = file.clone();
    s.later(Box::new(move |s, _| {
        if local(s) != Some(&file.dir) {
            return;
        }
        let inspection = &mut s.kernel.slots.get_mut(&WORK).inspection;
        if matches!(inspection, Inspection::Reading(f, r) | Inspection::Ready(f, r, _)
            if f == &file && *r == revision)
        {
            return;
        }
        *inspection = Inspection::Reading(file.clone(), revision);
        s.job_after(Duration::ZERO, move |_| {
            let fresh = file.unstaged().unwrap_or_default();
            Box::new(move |s, tx| {
                let inspection = &mut s.kernel.slots.get_mut(&WORK).inspection;
                if !matches!(inspection, Inspection::Reading(f, r) if f == &file && *r == revision)
                {
                    return;
                }
                *inspection = Inspection::Ready(file, revision, fresh.into());
                if let Some(sid) = s.workspace_id().map(str::to_owned)
                    && let Some(sr) = s
                        .kernel
                        .slots
                        .get_mut(&crate::review::REVIEW)
                        .sessions
                        .get_mut(&sid)
                {
                    sr.stamp += 1;
                }
                tx.instant();
            })
        });
    }));
}

pub(crate) fn decorate(
    s: &App,
    viewer: DiffViewer<App>,
    p: &Pal,
    dir: &str,
    sr: &SessionReview,
) -> DiffViewer<App> {
    let Some((_, revision)) = sr.load.loaded_revision() else {
        return viewer;
    };
    let inspection = &s.kernel.slots.get(&WORK).inspection;
    let mut starts = HashMap::new();
    for (i, diff) in sr.diffs.files().iter().enumerate() {
        if sr.diffs.only().is_some_and(|f| f != i) || !eligible(diff) {
            continue;
        }
        let file = File {
            dir: dir.to_owned(),
            path: diff.path().to_owned(),
        };
        let fresh = inspection.get(&file, revision);
        if fresh.is_none()
            && (sr.diffs.only() == Some(i) || sr.active_path.as_deref() == Some(diff.path()))
        {
            inspect(s, &file, revision);
            continue;
        }
        let blocks: Arc<[_]> = git::blocks(diff).into();
        for (index, b) in blocks.iter().enumerate() {
            if fresh.is_some_and(|list| !b.present_in(list)) {
                continue;
            }
            let old = !b.old.is_empty();
            let n = if old { b.old.start } else { b.new.start };
            starts.insert(
                (i, old, n as u32 + 1),
                (file.clone(), blocks.clone(), index),
            );
        }
    }
    if starts.is_empty() {
        return viewer;
    }
    let p = *p;
    viewer.row_action(move |_, meta, line| {
        if meta.kind != DiffRowKind::Line {
            return line;
        }
        let hit = meta
            .old_line
            .and_then(|n| starts.get(&(meta.file, true, n)))
            .or_else(|| {
                meta.new_line
                    .and_then(|n| starts.get(&(meta.file, false, n)))
            });
        let mut gutter = el().w(22.0).min_w(22.0).fill(p.code_bg);
        if let Some((file, blocks, index)) = hit {
            let file = file.clone();
            let blocks = blocks.clone();
            let index = *index;
            gutter = gutter.child(
                row()
                    .key(format!("deck-undo-{}-{index}", meta.file))
                    .role("button")
                    .label(format!("Undo change {} in {}", index + 1, file.path))
                    .help("Undo this change in the working tree")
                    .size(20.0, 20.0)
                    .center()
                    .radius(4.0)
                    .focus_inset(&p)
                    .hover(p.hover)
                    .press(p.pressed)
                    .child(icon(&rune_theme_opencode::icons::OUTLINE_UNDO, 14.0).color(p.accent))
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        apply(s, file.clone(), blocks.clone(), Some(index), tx)
                    }),
            );
        }
        row()
            .w_full()
            .items_stretch()
            .child(gutter)
            .child(line.grow(1.0).min_w(0.0))
    })
}

fn apply(s: &mut App, file: File, shown: Arc<[git::Block]>, selected: Option<usize>, tx: &mut Tx) {
    if local(s) != Some(&file.dir)
        || matches!(
            s.kernel.slots.untracked(&WORK).operation,
            Operation::Applying(_)
        )
    {
        return;
    }
    s.kernel.slots.get_mut(&WORK).operation = Operation::Applying(file.clone());
    s.job_after(Duration::ZERO, move |_| {
        let result = file.undo(&shown, selected);
        Box::new(move |s, tx| {
            let state = s.kernel.slots.get_mut(&WORK);
            if !matches!(&state.operation,Operation::Applying(f) if f==&file) {
                return;
            }
            state.operation = Operation::Idle;
            if local(s) != Some(&file.dir) {
                return;
            }
            finish(s, file, result, true, tx);
        })
    });
    tx.instant();
}

fn finish(
    s: &mut App,
    file: File,
    result: std::io::Result<git::Replacement>,
    undo: bool,
    tx: &mut Tx,
) {
    let overlap = crate::shell::activity::editing(s, &file.dir, &file.path).is_some();
    let state = s.kernel.slots.get_mut(&WORK);
    let result = result.and_then(|edit| {
        if overlap {
            return Err(std::io::Error::other("An agent is editing this file. Retry when it finishes."));
        }
        if state
            .documents
            .get(&file)
            .and_then(|d| d.edit.as_ref())
            .is_some_and(|e| e.paused())
        {
            return Err(std::io::Error::other(
                "Resolve paused edits in this file first.",
            ));
        }
        file.replace(edit.prior.as_deref(), &edit.next, edit.executable)?;
        Ok(edit)
    });
    state.operation = match result {
        Ok(edit) => {
            state.documents.remove(&file);
            if undo {
                Operation::Restored(file.clone(), edit)
            } else {
                Operation::Idle
            }
        }
        Err(e) => Operation::Failed(file.clone(), e.to_string()),
    };
    if let Some(id) = s.workspace_id().map(str::to_owned) {
        super::super::split::read_file(s, &id, &file.path, true);
        s.refresh_workspace_tree(&id, true);
    }
    refresh(s);
    tx.instant();
}

fn dismiss(s: &mut App, tx: &mut Tx) {
    s.kernel.slots.get_mut(&WORK).operation = Operation::Idle;
    tx.instant();
}

pub(super) fn panel(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>, dir: &str) -> El {
    let content = crate::plugin_host::panels::render(s, p, ctx);
    let state = s.kernel.slots.get(&WORK);
    let auto = state.automatic.contains(dir);
    let current = s
        .kernel
        .slots
        .get(&crate::review::REVIEW)
        .sessions
        .get(ctx.session_id);
    let selected = current.and_then(|sr| {
        let index = sr
            .diffs
            .only()
            .or_else(|| sr.diffs.file_index(sr.active_path.as_deref()?))?;
        let diff = sr.diffs.files().get(index)?;
        Some((sr.mode, diff))
    });
    let mut bar = row()
        .key("deck-review-tools")
        .w_full()
        .h(34.0)
        .center_y()
        .gap(4.0)
        .px(6.0)
        .fill(p.layer1);
    let info = |message: String, ink| {
        text(message)
            .font(LABEL)
            .color(ink)
            .min_w(0.0)
            .grow(1.0)
            .truncate_fade()
    };
    let op = if state.operation.file().is_some_and(|f| f.dir == dir) {
        &state.operation
    } else {
        &Operation::Idle
    };
    bar = match op {
        Operation::Applying(_) => bar.child(info("Restoring…".into(), p.muted)),
        Operation::Confirm(file, blocks) => {
            let file = file.clone();
            let blocks = blocks.clone();
            bar.child(info(
                format!("Undo all unstaged edits in {}?", file.path),
                p.warning,
            ))
            .child(chip(p, "deck-cancel", "Cancel", false).on_press(dismiss))
            .child(chip(p, "deck-confirm", "Revert file", true).on_press(
                move |s: &mut App, tx: &mut Tx| apply(s, file.clone(), blocks.clone(), None, tx),
            ))
        }
        Operation::Failed(_, message) => bar
            .child(info(message.clone(), p.warning).help(message.clone()))
            .child(chip(p, "deck-dismiss", "Dismiss", false).on_press(dismiss)),
        Operation::Restored(file, edit) => {
            let file = file.clone();
            bar.child(info(format!("Undid change in {}", file.path), p.muted))
                .children(edit.prior.is_some().then(|| {
                    chip(p, "deck-redo", "Redo", true).on_press(move |s: &mut App, tx: &mut Tx| {
                        if local(s) != Some(&file.dir) {
                            return;
                        }
                        let state = s.kernel.slots.get_mut(&WORK);
                        let Operation::Restored(f, edit) = std::mem::take(&mut state.operation)
                        else {
                            return;
                        };
                        if let Some(next) = edit.prior {
                            finish(
                                s,
                                f,
                                Ok(git::Replacement {
                                    prior: Some(edit.next),
                                    next,
                                    executable: false,
                                }),
                                false,
                                tx,
                            );
                        }
                    })
                }))
                .child(chip(p, "deck-dismiss", "Done", false).on_press(dismiss))
        }
        Operation::Idle => {
            bar = bar
                .child(
                    chip(
                        p,
                        "deck-auto",
                        if auto {
                            "After agent runs"
                        } else {
                            "On demand"
                        },
                        auto,
                    )
                    .help("Toggle opening Files Changed after an agent run in this project")
                    .on_press(|s: &mut App, tx: &mut Tx| {
                        let Some(dir) = local(s).map(str::to_owned) else {
                            return;
                        };
                        let prefs = &mut s.kernel.slots.get_mut(&WORK).automatic;
                        if !prefs.remove(&dir) {
                            prefs.insert(dir);
                        }
                        crate::storage::set_json(STORE, PREF, &serde_json::json!(prefs));
                        tx.instant();
                    }),
                )
                .child(chip(p, "deck-git-refresh", "Refresh", false).on_press(
                    |s: &mut App, tx: &mut Tx| {
                        super::repo::refresh_changes(s, tx);
                        tx.instant()
                    },
                ))
                .child(spacer());
            if let Some((mode, diff)) = selected {
                let file = File {
                    dir: dir.to_owned(),
                    path: diff.path().to_owned(),
                };
                if diff.status != FileStatus::Deleted && !diff.binary {
                    let edit = file.clone();
                    bar = bar.child(
                        chip(p, "deck-edit-file", "Edit", false)
                            .help(edit.path.clone())
                            .on_press(move |s: &mut App, tx: &mut Tx| {
                                if local(s) == Some(&edit.dir) {
                                    s.open_workspace_file(&edit.path, false, None, tx);
                                    super::panel::begin(s, &edit, tx);
                                }
                            }),
                    );
                }
                if mode == ChangeMode::Git
                    && eligible(diff)
                    && let Some((_, rev)) = current.and_then(|sr| sr.load.loaded_revision())
                    && let Some(fresh) = state.inspection.get(&file, rev)
                    && !fresh.is_empty()
                    && {
                        let shown = git::blocks(diff);
                        fresh.iter().all(|item| item.present_in(&shown))
                    }
                {
                    let blocks = fresh.clone();
                    bar = bar.child(
                        chip(p, "deck-revert", "Revert file", false)
                            .help(file.path.clone())
                            .on_press(move |s: &mut App, tx: &mut Tx| {
                                s.kernel.slots.get_mut(&WORK).operation =
                                    Operation::Confirm(file.clone(), blocks.clone());
                                tx.instant();
                            }),
                    );
                }
            }
            bar
        }
    };
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .clip_soft(0.0)
                .child(content),
        )
        .child(bar)
}
