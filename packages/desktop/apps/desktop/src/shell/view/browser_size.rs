//! The browser pane's view of the window's size, passed on only when it changes.
use crate::App;

/// Skips `DerefMut` on `Tracked<BrowserPane>` when the root window size is invalid or unchanged.
/// Keyed by `(Tracked::id, host_ptr)` so concurrent windows on the same thread and replaced panes never collide.
pub(super) fn observe(s: &mut App, w: f32, h: f32) -> bool {
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return false;
    }
    const CAP: usize = 32;
    /// `((Tracked::id, host_ptr), (width bits, height bits))`.
    type Seen = ((u64, usize), (u32, u32));
    thread_local! {
        static LAST: std::cell::RefCell<Vec<Seen>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = {
        let b = rune::Tracked::untracked(&s.workspace_panes.browser);
        (rune::Tracked::id(&s.workspace_panes.browser), std::ptr::from_ref(&b.host) as usize)
    };
    let bits = (w.to_bits(), h.to_bits());
    if LAST.with_borrow(|entries| entries.iter().any(|(k, v)| *k == key && *v == bits)) {
        return false;
    }
    let closed = s.workspace_panes.browser.host.observe_window_size(w, h);
    LAST.with_borrow_mut(|entries| {
        if let Some((_, v)) = entries.iter_mut().find(|(k, _)| *k == key) {
            *v = bits;
        } else {
            if entries.len() >= CAP {
                entries.remove(0);
            }
            entries.push((key, bits));
        }
    });
    closed
}
