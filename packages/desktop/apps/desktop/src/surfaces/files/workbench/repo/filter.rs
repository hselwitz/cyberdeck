//! A filtered presentation for the built-in review plugin. Keep the server's
//! checkout document intact so switching back needs no reload.
use super::{
    App, Origin, Page, Pick, Repository, Scope, Selection, SessionReview, WORK, edit,
    evidence, state,
};
use crate::review::{ChangeMode, DiffPayloads, Load, REVIEW, data};
use rune_kit::diff::{FileDiff, FileStatus, parse};
use std::{fmt::Write, sync::Arc};

impl Repository {
    pub(super) fn apply_matches(&mut self, matches: evidence::Matches) {
        let (mut files, available) = match matches {
            evidence::Matches::Available(files) => (files, true),
            evidence::Matches::Unavailable(files) => (files, false),
        };
        let (mut scope, checks) = match std::mem::take(&mut self.selection) {
            Selection::Ready { files, scope } => {
                let checks = (!files.is_empty()).then(|| evidence::Checks::capture(&files, &scope));
                (scope, checks)
            }
            Selection::Pending => {
                let saved = self.saved.remove(&(self.session.clone(), self.dir.clone()));
                // Every change shows until someone narrows the list to this session.
                let session_only =
                    !self.session.starts_with('/') && saved.as_ref().is_some_and(|s| s.session_only);
                let scope = if session_only {
                    Scope::Session(Box::default())
                } else {
                    Scope::All
                };
                (scope, saved.and_then(|s| s.checks))
            }
        };
        let mut changed = false;
        if !available {
            // A failed history read must not broaden a prepared commit.
            changed = matches!(scope, Scope::Session(_));
            scope = Scope::HistoryUnavailable;
        } else if matches!(scope, Scope::HistoryUnavailable) {
            scope = Scope::All;
        }
        if let Some(checks) = checks {
            changed |= checks.restore(&mut files, &scope);
        }
        // A direct file link must also work on the first open, before the
        // session match and the underlying checkout document have arrived.
        if let Some(path) = self.focus.take()
            && let Scope::Session(view) = &mut scope
        {
            if files
                .iter()
                .any(|p| p.file.path == path && p.origins.contains(&Origin::Session))
            {
                view.active_path = Some(path);
            } else {
                scope = Scope::All;
                changed = true;
            }
        }
        self.selection = Selection::Ready { files, scope };
        if changed {
            self.selection_changed();
        }
    }
}

// Panel visibility itself reads diff totals. Keep this lookup independent
// of the panel host so the tab title can be resolved during layout.
pub(crate) fn filtered<'a>(s: &'a App, sid: &str) -> Option<&'a SessionReview> {
    let repo = &s.kernel.slots.try_untracked(&WORK)?.repo;
    if repo.session != sid
        || !matches!(repo.page, Page::Review)
        || s.narrow()
        || s.kernel.slots.untracked(&REVIEW).sessions.get(sid)?.mode != ChangeMode::Git
    {
        return None;
    }
    match &repo.selection {
        Selection::Ready {
            scope: Scope::Session(sr),
            ..
        } => Some(sr),
        _ => None,
    }
}

pub(crate) fn filtered_mut<'a>(s: &'a mut App, sid: &str) -> Option<&'a mut SessionReview> {
    filtered(s, sid)?;
    match &mut edit(s).selection {
        Selection::Ready {
            scope: Scope::Session(sr),
            ..
        } => Some(sr),
        _ => None,
    }
}

/// Opens the review on what there is to read: this session's first text change, else the first in
/// the list. A file someone chose stays. A new folder this session wrote into is read, so its
/// files are listed with the rest of the session's.
fn lead(s: &mut App) -> bool {
    let repo = &s.kernel.slots.untracked(&WORK).repo;
    let Selection::Ready { files, scope: Scope::All } = &repo.selection else {
        return false;
    };
    let Some(sr) = s.kernel.slots.untracked(&REVIEW).sessions.get(&repo.session) else {
        return false;
    };
    let revision = sr.list_revision();
    if repo.led == Some(revision) || sr.mode != ChangeMode::Git || !sr.load.ready() {
        return false;
    }
    let sid = repo.session.clone();
    let unread: Vec<_> = sr
        .closed_folders()
        .into_iter()
        .filter(|dir| sr.is_folder_pending(dir))
        .filter(|dir| {
            files.iter().any(|pick| pick.origins.contains(&Origin::Session) && super::within(dir, &pick.file.path))
        })
        .map(str::to_owned)
        .collect();
    let order = super::session_groups(s, &sid).map_or_else(
        || opencode_code_view::data::review::sort_review_paths(&sr.listed),
        |(mut session, other)| {
            session.extend(other);
            session
        },
    );
    let readable = |path: &&String| {
        sr.diffs
            .file_index(path)
            .and_then(|at| sr.diffs.files().get(at))
            .is_some_and(|file| !file.binary)
    };
    let first = order.iter().find(readable).cloned();
    edit(s).led = Some(revision);
    if let Some(path) = first
        && let Some(sr) = s.kernel.slots.get_mut(&REVIEW).sessions.get_mut(&sid)
    {
        sr.suggest(&path, unread.is_empty());
    }
    for dir in unread {
        s.expand_review_dir(&sid, &dir, true);
    }
    crate::review::request_missing_file_texts(s, &sid);
    redraw(s);
    true
}

pub(super) fn set_scope(s: &mut App, session: bool) {
    let repo = edit(s);
    let Selection::Ready { scope, files } = &mut repo.selection else {
        return;
    };
    if matches!(scope, Scope::HistoryUnavailable) || matches!(scope, Scope::Session(_)) == session {
        return;
    }
    // Changing the filter never discards a check. Only visible selections
    // can be submitted, so a generated message must not outlive a change in
    // which checks are visible.
    let changed = files.iter().any(|pick| {
        pick.checked
            .iter()
            .zip(&pick.origins)
            .any(|(yes, origin)| *yes && *origin != Origin::Session)
    });
    let old = std::mem::replace(
        scope,
        if session {
            Scope::Session(Box::default())
        } else {
            Scope::All
        },
    );
    if changed {
        repo.selection_changed();
    }
    if let Scope::Session(view) = old
        && let Some(path) = &view.active_path
    {
        let sid = repo.session.clone();
        if let Some(sr) = s.kernel.slots.get_mut(&REVIEW).sessions.get_mut(&sid)
            && sr.diffs.file_index(path).is_some()
        {
            sr.show(path);
        }
    }
    sync(s);
}

// Plugin renders are memoized independently of the workbench chrome.
pub(in super::super) fn redraw(s: &mut App) {
    let sid = state(s).session.clone();
    if let Some(sr) = s.kernel.slots.get_mut(&REVIEW).sessions.get_mut(&sid) {
        sr.stamp += 1;
    }
    crate::plugin_host::bump_scope(crate::plugin_host::SurfaceScope::Panels);
}

pub(super) fn sync(s: &mut App) {
    redraw(s);
    let repo = state(s);
    let Selection::Ready {
        scope: Scope::Session(view),
        files,
        ..
    } = &repo.selection
    else {
        return;
    };
    let review = s.kernel.slots.get(&REVIEW);
    let Some(full) = review.sessions.get(&repo.session) else {
        return;
    };
    let mut next = SessionReview::default();
    next.diff_width = full.diff_width;
    next.stamp = full.stamp;
    next.load = Load::Ready {
        mode: ChangeMode::Git,
        revision: full.load.loaded_revision().map_or(0, |(_, rev)| rev),
    };
    next.payloads = DiffPayloads::Full;
    let diffs: Vec<_> = files
        .iter()
        .filter_map(|pick| session_file(pick, full))
        .collect();
    next.root_count = diffs.len();
    next.listed = diffs
        .iter()
        .map(|f| f.path().to_owned())
        .collect::<Vec<_>>()
        .into();
    next.meta = diffs
        .iter()
        .enumerate()
        .map(|(listed, f)| {
            Arc::new(data::ReviewFileMeta {
                path: f.path().to_owned(),
                status: f.status,
                listed,
                additions: f.additions() as u32,
                deletions: f.deletions() as u32,
            })
        })
        .collect::<Vec<_>>()
        .into();
    next.tree = data::build_change_tree(&next.meta, &data::collapsed_folders(&view.tree));
    next.diffs.carry_find_from(if view.load.ready() {
        &view.diffs
    } else {
        &full.diffs
    });
    next.diffs.set_wrap(full.diffs.wrap());
    next.diffs.set_mode(full.diffs.mode());
    next.diffs.set_expand_mode(review.expand_mode);
    next.diffs.set_files(diffs);
    let path = view
        .active_path
        .as_ref()
        .or(full.active_path.as_ref())
        .filter(|p| next.diffs.file_index(p).is_some())
        .or_else(|| next.listed.first())
        .cloned();
    if let Some(path) = path {
        next.show(&path);
    }
    if let Selection::Ready {
        scope: Scope::Session(sr),
        ..
    } = &mut edit(s).selection
    {
        **sr = next;
    }
    let sid = state(s).session.clone();
    crate::review::request_missing_file_texts(s, &sid);
}

fn session_file(pick: &Pick, full: &SessionReview) -> Option<FileDiff> {
    if !pick.origins.contains(&Origin::Session) {
        return None;
    }
    let file = &pick.file;
    if let Some(added) = &file.added
        && (added.opaque || added.size == 0)
    {
        let mut diff = FileDiff::from_texts_with_context(&file.path, "", "", 0);
        diff.status = FileStatus::Added;
        diff.old_path = None;
        diff.new_path = Some(file.path.clone());
        diff.binary = added.opaque;
        return Some(diff);
    }
    if let Some(i) = full.diffs.file_index(&file.path)
        && let Some(diff) = full.diffs.files().get(i)
        && pick.origins.iter().all(|o| *o == Origin::Session)
        && super::selection::blocks(&diff.patch()).is_ok_and(|parts| parts == file.parts)
    {
        return Some(diff.clone());
    }

    // A mixed file can contain unrelated edits inside a single Git hunk.
    // Keep original line coordinates on both sides for comments and undo.
    let mut patch = String::from("--- a/file\n+++ b/file\n");
    let index = full.diffs.file_index(&file.path);
    let context = |old: usize, new: usize| {
        use rune_kit::diff::Side;
        let i = index?;
        let text = full.diffs.side_line(i, Side::New, new as u32 + 1)?;
        (full.diffs.side_line(i, Side::Old, old as u32 + 1)? == text).then_some(text)
    };
    let mut end = 0;
    for (i, block) in file.parts.iter().enumerate() {
        if pick.origins[i] != Origin::Session {
            continue;
        }
        let old = block.old.lines().count();
        let new = block.new.lines().count();
        // Clip context at the neighboring edit even when Git grouped both
        // changes in one hunk. Never show the same context line twice.
        let lower = end.max(i.checked_sub(1).map_or(0, |j| file.parts[j].end()));
        let upper = file.parts.get(i + 1).map_or(usize::MAX, |next| next.start);
        let before: Vec<_> = (1..=3.min(block.start.saturating_sub(lower)).min(block.at))
            .map_while(|n| context(block.start - n, block.at - n))
            .collect();
        let after: Vec<_> = (0..3.min(upper.saturating_sub(block.end())))
            .map_while(|n| context(block.end() + n, block.at + new + n))
            .collect();
        end = block.end() + after.len();
        let extra = before.len() + after.len();
        let start = block.start - before.len() + usize::from(old + extra != 0);
        let at = block.at - before.len() + usize::from(new + extra != 0);
        let _ = writeln!(
            patch,
            "@@ -{start},{} +{at},{} @@",
            old + extra,
            new + extra
        );
        for line in before.into_iter().rev() {
            let _ = writeln!(patch, " {line}");
        }
        patch.push_str(&block.patch());
        for line in after {
            let _ = writeln!(patch, " {line}");
        }
    }
    let mut diff = parse(&patch).into_iter().next()?;
    diff.old_path = (file.before != "000000").then(|| file.path.clone());
    diff.new_path = (file.after != "000000").then(|| file.path.clone());
    diff.status = match file.label() {
        "A" => FileStatus::Added,
        "D" => FileStatus::Deleted,
        _ => FileStatus::Modified,
    };
    Some(diff)
}

// A filtered file's index can differ from its position in the checkout.
// Resolve it by path before asking the same file service used by Review.
pub(crate) fn request_text(s: &mut App, sid: &str, index: usize) {
    let Some(sr) = filtered(s, sid) else { return };
    let Some(file) = sr.diffs.files().get(index) else {
        return;
    };
    if file.status == FileStatus::Deleted || sr.diffs.can_expand(index) {
        return;
    }
    let path = file.path().to_owned();
    let dir = state(s).dir.clone();
    let id = sid.to_owned();
    s.job_after(std::time::Duration::ZERO, move |server| {
        let text = super::wait(async { Ok(data::fetch_live_file_text(server, &dir, &path).await) });
        Box::new(move |s, tx| {
            let Some(sr) = filtered_mut(s, &id) else {
                return;
            };
            if let Ok(Some(text)) = text {
                sr.diffs.attach_file_text(&path, &text);
            } else {
                sr.diffs.text_failed(&path);
            }
            sr.stamp += 1;
            tx.instant();
        })
    });
}

pub(super) fn poll(s: &mut App, tx: &mut rune::Tx) -> bool {
    if s.side_tab_visible(crate::review::REVIEW_KEY) && lead(s) {
        tx.instant();
        return true;
    }
    let Some(id) = s.workspace_id() else {
        return false;
    };
    let Some(sr) = filtered(s, id) else {
        return false;
    };
    if !sr.load.ready() {
        sync(s);
        return true;
    }
    let review = s.kernel.slots.untracked(&REVIEW);
    let full = &review.sessions[id];
    if !sr.diffs.has_pending_highlights()
        && sr.diff_width == full.diff_width
        && sr.diffs.wrap() == full.diffs.wrap()
    {
        return false;
    }
    let (width, wrap, mode) = (full.diff_width, full.diffs.wrap(), review.diff_mode);
    let id = id.to_owned();
    let Some(sr) = filtered_mut(s, &id) else {
        return false;
    };
    let changed = sr.diff_width != width || sr.diffs.wrap() != wrap;
    if changed {
        sr.diff_width = width;
        sr.diffs.set_mode(sr.effective_diff_mode(mode));
        sr.diffs.set_wrap(wrap);
    }
    if sr.diffs.poll_highlights() || changed {
        sr.stamp += 1;
        tx.instant();
        return true;
    }
    false
}
