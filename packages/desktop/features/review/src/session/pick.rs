//! Which file the preview shows, and whether anyone chose it.

use super::{Load, SessionReview};

impl SessionReview {
    /// Shows `path` in the preview, alone (Desktop's `SessionReviewFilePreviewV2`), and selects it
    /// in the tree, trimming inactive attached full-file texts and chunks above the single-file
    /// active budget. Switching to a different file while a change list is loaded clears any
    /// older deferred focus target so an in-flight refresh does not snap back.
    pub fn show(&mut self, path: &str) {
        if self.active_path.as_deref() != Some(path) && !self.listed.is_empty() {
            self.clear_deferred_focus();
        }
        self.picked = true;
        self.show_inner(path);
    }

    /// Shows `path` again after a rebuild or a wider pane, which is nobody's choice.
    pub fn reshow(&mut self, path: &str) {
        self.show_inner(path);
    }

    /// Shows `path` unless a file was already chosen. A `settled` suggestion counts as the choice,
    /// so files an agent adds later don't move the one being read.
    pub fn suggest(&mut self, path: &str, settled: bool) {
        if self.picked || self.pending_focus.is_some() {
            return;
        }
        self.picked = settled;
        self.show_inner(path);
    }

    /// Moves whenever the list of changed files does.
    pub fn list_revision(&self) -> u64 {
        self.meta_rev
    }

    fn clear_deferred_focus(&mut self) {
        self.pending_focus = None;
        if let Load::Loading { focus } = &mut self.load { *focus = None; }
    }
}
