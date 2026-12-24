//! ⌘[ and ⌘] go back and forward through where you've been: Desktop's titlebar history
//! (`shell/titlebar/history.ts`). Every move to another page is an entry (Home, a session, a
//! subagent, a new draft, Settings); a new move drops what was ahead. Back and forward open the
//! entry at once, with no animation. Closing a tab or deleting a session drops its entries.
//! Unlike Desktop's, Home is an entry, and so is each file or tab the user brings to the front of
//! the side region: Back retraces those before it leaves the session. One that comes to the front
//! on its own, or that an agent opens, updates the entry it's on. Closing the region goes back to
//! the page under it, so Back never opens it again.
//! Settings is one entry whose page follows the page shown (Desktop navigates between its pages
//! with `replace`), so going back into Settings reopens the page it was left on.

use crate::pickers::PickerHost as _;
use rune::{KeyEvent, MenuItem, Tx};

use crate::keymap::Bind;
use crate::panels::SessionPane;
use crate::settings::pages::Page;
use crate::{App, Route};

const MAX: usize = 100;

/// What the side region beside a page shows: nothing, or the tab in front (none while its strip
/// is empty).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Side {
    #[default]
    Shut,
    Open(Option<String>),
}

/// One entry: the page, the Settings page over it, if any, and the side region beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub route: Route,
    pub settings: Option<Page>,
    pub side: Side,
}

impl Place {
    /// The same page, whichever Settings page or side tab it shows.
    fn same_page(&self, other: &Place) -> bool {
        self.settings.is_some() && other.settings.is_some() || (self.route == other.route && self.settings == other.settings)
    }

    /// The same entry, whichever Settings page it shows.
    fn same(&self, other: &Place) -> bool {
        self.same_page(other) && (self.settings.is_some() || self.side == other.side)
    }

    fn is_home(&self) -> bool {
        self.route == Route::Home && self.settings.is_none()
    }
}

#[derive(Default)]
pub struct History {
    stack: Vec<Place>,
    cursor: Cursor,
}

/// `shell/titlebar/history-machine.ts` at e85035a36c. While traversing, repeated
/// Back/Forward steps from the target; a failed navigation stays at the source.
enum Cursor { Idle(usize), Traversing { source: usize, target: usize } }

impl Default for Cursor { fn default() -> Self { Self::Idle(0) } }

enum Event {
    /// The app is here.
    Location(Place),
    /// The user moved the side region, and the app is here now.
    Side(Place),
    Back(Option<Place>),
    Forward,
}

impl History {
    /// Approximate heap bytes owned by the navigation history stack, deduplicating shared
    /// `ServerKey` strings against `seen_bytes`.
    #[cfg(feature = "perf-monitor")]
    pub(crate) fn estimated_bytes(&self, seen_bytes: &mut std::collections::HashSet<usize>) -> usize {
        let mut total = self.stack.capacity().saturating_mul(size_of::<Place>());
        for place in &self.stack {
            if let Side::Open(Some(key)) = &place.side {
                total = total.saturating_add(key.capacity());
            }
            match &place.route {
                Route::Session { id, server } => {
                    total = total.saturating_add(id.capacity());
                    if !server.0.is_empty()
                        && seen_bytes.insert(std::sync::Arc::as_ptr(&server.0).cast::<()>().addr())
                    {
                        total = total.saturating_add(server.0.len());
                    }
                }
                Route::Draft(id) => total = total.saturating_add(id.capacity()),
                Route::Home | Route::Automations => {}
            }
        }
        total
    }

    pub fn places(&self) -> Vec<Place> {
        self.stack.clone()
    }

    pub fn index(&self) -> usize {
        match self.cursor { Cursor::Idle(i) => i, Cursor::Traversing { target, .. } => target }
    }

    /// How many pages in the current entry is: side tabs on one page don't count.
    pub fn page_index(&self) -> usize {
        self.stack.iter().zip(self.stack.iter().skip(1)).take(self.index()).filter(|(a, b)| !a.same_page(b)).count()
    }

    /// Whether `observe` would leave the history as it is: the app is where the current entry says.
    fn holds(&self, now: &Place) -> bool {
        matches!(self.cursor, Cursor::Idle(i) if self.stack.get(i) == Some(now))
    }

    /// The entry Back (or Forward) would open.
    fn next(&self, forward: bool) -> Option<&Place> {
        self.stack.get(if forward { self.index() + 1 } else { self.index().checked_sub(1)? })
    }

    /// Drops the entry Back (or Forward) would open.
    fn drop_next(&mut self, forward: bool) {
        let Cursor::Idle(i) = self.cursor else { return };
        if forward {
            self.stack.remove(i + 1);
            return;
        }
        self.stack.remove(i - 1);
        self.cursor = Cursor::Idle(i - 1);
    }

    /// Whether a `Route::Home` that is only the empty window, with Settings closed, must still be
    /// observed (leaving a Settings entry or settling a traversal to Home or away from Settings).
    fn tracks_home(&self) -> bool {
        if self.stack.get(self.index()).is_some_and(|p| p.settings.is_some()) {
            return true;
        }
        matches!(
            self.cursor,
            Cursor::Traversing { source, target }
                if self.stack.get(target).is_some_and(Place::is_home)
                    || self.stack.get(source).is_some_and(|p| p.settings.is_some())
        )
    }

    /// Where the app is now. On the page of the current entry only the user's own move of the
    /// side region (`moved`) is a new one.
    fn observe(&mut self, now: Place, moved: bool) {
        // Back and Forward move the side region themselves: that settles on their target.
        let moved = moved && matches!(self.cursor, Cursor::Idle(_));
        if let Cursor::Traversing { source, target } = self.cursor {
            let resolved = if self.stack.get(target).is_some_and(|p| p.same_page(&now)) { target } else { source };
            self.cursor = Cursor::Idle(resolved.min(self.stack.len().saturating_sub(1)));
        }
        if self.stack.is_empty() {
            self.stack.push(now);
            self.cursor = Cursor::Idle(0);
            return;
        }
        let index = self.index().min(self.stack.len() - 1);
        let current = &self.stack[index];
        if current.same(&now) || (current.same_page(&now) && !moved) {
            self.stack[index] = now;
            return;
        }
        if current.same_page(&now) && now.side == Side::Shut {
            return self.shut_side(index, now);
        }
        // Closing Settings over Home goes back to the Home under it.
        let closed = now.is_home() && current.settings.is_some() && current.route == Route::Home;
        self.stack.truncate(if closed { index } else { index + 1 });
        if !self.stack.last().is_some_and(|p| p.same(&now)) {
            self.stack.push(now);
        }
        if self.stack.len() > MAX {
            self.stack.remove(0);
        }
        self.cursor = Cursor::Idle(self.stack.len() - 1);
    }

    /// The region closed on `now`: the tabs opened in it up to `index` go, leaving the page.
    fn shut_side(&mut self, index: usize, now: Place) {
        let start = self.stack[..=index]
            .iter()
            .rposition(|p| !p.same_page(&now) || p.side == Side::Shut)
            .map_or(0, |i| i + 1);
        self.stack.drain(start..=index);
        self.cursor = match start.checked_sub(1) {
            Some(under) if self.stack[under].same(&now) => Cursor::Idle(under),
            _ => {
                self.stack.insert(start, now);
                Cursor::Idle(start)
            }
        };
    }

    fn step(&mut self, event: Event) -> Option<Place> {
        let mut source = match self.cursor { Cursor::Idle(i) | Cursor::Traversing { source: i, .. } => i };
        let target = match event {
            Event::Location(now) => { self.observe(now, false); return None; }
            Event::Side(now) => { self.observe(now, true); return None; }
            Event::Forward => self.index() + 1,
            Event::Back(None) => self.index().checked_sub(1)?,
            Event::Back(Some(to)) if self.stack.is_empty() => {
                self.stack.push(to);
                self.cursor = Cursor::Traversing { source: 0, target: 0 };
                return self.stack.first().cloned();
            }
            Event::Back(Some(to)) => match self.index().checked_sub(1) {
                Some(i) => { self.stack[i] = to; i }
                None => { self.stack.insert(0, to); source += 1; 0 }
            },
        };
        let to = self.stack.get(target)?.clone();
        self.cursor = Cursor::Traversing { source, target };
        Some(to)
    }

    /// Drops the entries `gone` picks, and the repeats that leaves side by side.
    pub fn forget(&mut self, gone: impl Fn(&Place) -> bool) {
        let mut kept: Vec<Place> = Vec::new();
        let mut index = 0;
        for (i, place) in std::mem::take(&mut self.stack).into_iter().enumerate() {
            if gone(&place) {
                continue;
            }
            if !kept.last().is_some_and(|k| k.same(&place)) {
                kept.push(place);
            }
            if i <= self.index() {
                index = kept.len() - 1;
            }
        }
        self.stack = kept;
        self.cursor = Cursor::Idle(index);
    }
}

/// `forward` for ⌘], `false` for ⌘[. Desktop reads `{` and `}` as the brackets, and a layout
/// that types no ASCII there falls back to the physical key via `Bind::matches_tx`
/// (`packages/app/src/shell/commands/keymap.ts`, `opencode#66179`).
pub fn bracket(ev: &KeyEvent, tx: &Tx) -> Option<bool> {
    // Desktop's mod+[ has no Shift, and ⇧⌘[ is the side panel's previous tab: the keybind's
    // match lets Shift through on punctuation, so Back must say no to it itself.
    if ev.mods.shift {
        return None;
    }
    [(Bind::GoBack, false), (Bind::GoForward, true)]
        .into_iter()
        .find(|(b, _)| b.matches_tx(ev, tx))
        .map(|(_, forward)| forward)
}

impl App {
    /// Notes where the app is, so a move made since the last look joins the history.
    pub fn sync_history(&mut self) {
        self.note_place(Event::Location);
    }

    /// The user moved the side region (`PanelsHost::on_side_moved`).
    pub(crate) fn note_side_moved(&mut self) {
        self.note_place(Event::Side);
    }

    fn note_place(&mut self, event: fn(Place) -> Event) {
        // An empty window is `Route::Home` too, until the landing picks a tab: not a place to go
        // back to.
        if *self.route == Route::Home && !*self.gestures.home_open && !self.settings_open() && !self.nav.tracks_home() {
            return;
        }
        // Every poll comes here: the history is written only when the app moved.
        let now = self.place();
        if !self.nav.holds(&now) && (self.opening.is_none() || matches!(self.nav.cursor, Cursor::Idle(_))) {
            self.nav.step(event(now));
        }
    }

    fn place(&self) -> Place {
        let settings = self.settings_open().then(|| self.kernel.slots.get(&crate::settings::SETTINGS_PAGES).page.clone());
        let side = if settings.is_none() && self.side_open() { Side::Open(self.side_front()) } else { Side::Shut };
        Place { route: (*self.route).clone(), settings, side }
    }

    /// The tab in front of the open side region: the one last picked there, else the one it draws.
    fn side_front(&self) -> Option<String> {
        let tabs = &self.session_side(self.panel_session_id()?)?.tab_state.tabs;
        tabs.active
            .iter()
            .filter(|key| crate::panels::tabs::session_tab_pane(tabs, key) != SessionPane::Bottom)
            .chain(tabs.selected.get(&SessionPane::Side))
            .find(|key| tabs.all.contains(key))
            .cloned()
            .or_else(|| self.pane_shown_tab(SessionPane::Side))
    }

    fn in_side_strip(&self, key: &str) -> bool {
        self.panel_session_id()
            .and_then(|sid| self.session_side(sid))
            .is_some_and(|side| side.tab_state.tabs.all.iter().any(|k| k == key))
    }

    /// Whether opening `to` from here would change nothing: it only moves the side region, to
    /// what it shows already or to a tab that is gone. A file can always be opened again.
    fn dead_end(&self, to: &Place) -> bool {
        let now = self.place();
        if to.settings.is_some() || !to.same_page(&now) || !matches!(self.nav.cursor, Cursor::Idle(_)) {
            return false;
        }
        to.side == now.side
            || match &to.side {
                Side::Shut => false,
                Side::Open(_) if self.narrow() => true,
                Side::Open(None) => now.side != Side::Shut,
                Side::Open(Some(key)) => !key.starts_with("file:") && !self.in_side_strip(key),
            }
    }

    /// Puts the side region back as an entry had it.
    fn show_side(&mut self, side: &Side, tx: &mut Tx) {
        if self.narrow() || self.place().side == *side {
            return;
        }
        let Side::Open(Some(key)) = side else {
            if self.side_open() != matches!(side, Side::Open(_)) {
                self.toggle_side_region(tx);
            }
            return;
        };
        let Some(sid) = self.workspace_id().map(str::to_owned) else { return };
        if self.in_side_strip(key) {
            self.show_pane_tab(tx, |s| s.show_side_tab(&sid, key, None));
            return;
        }
        // A preview another file took the place of.
        if key.starts_with("file:") {
            self.show_pane_tab(tx, |s| s.open_side_tab_for_session(&sid, key, Some(SessionPane::Side), true, false));
        }
    }

    /// Opens the entry before (or after) this one. False when there's nowhere to go.
    pub fn navigate(&mut self, forward: bool, tx: &mut Tx) -> bool {
        self.sync_history();
        while self.nav.next(forward).is_some_and(|to| self.dead_end(to)) {
            self.nav.drop_next(forward);
        }
        let dest = if !forward && self.settings_open() {
            (self.nav.index() == 0 && *self.route == Route::Home)
                .then_some(Place { route: Route::Home, settings: None, side: Side::Shut })
        } else {
            None
        };
        let empty_window = dest.is_some();
        let Some(to) = self.nav.step(if forward { Event::Forward } else { Event::Back(dest) }) else { return false };
        tx.instant();
        self.cancel_open(tx);
        self.close_picker(false);
        match to.route {
            Route::Session { id, server } => {
                crate::servers::runtime::switch(self, &server);
                self.open(&id, tx);
            }
            Route::Home if !empty_window => {
                self.open_home(tx);
                crate::surfaces::split::on_navigation(self);
            }
            route => { *self.route = route; crate::surfaces::split::on_navigation(self); }
        }
        match (to.settings, self.settings_open()) {
            (Some(page), _) => {
                tx.scroll_to_instant("settings", 0.0, 0.0);
                self.open_settings_at(page);
            }
            (None, true) => {
                self.close_settings();
                self.show_side(&to.side, tx);
            }
            (None, false) => self.show_side(&to.side, tx),
        }
        session_view::jump::settle(self, tx);
        true
    }

    /// A tab is closed or sessions are deleted: their pages on the active server leave the history.
    pub fn forget_history(&mut self, gone: impl Fn(&App, &str) -> bool) {
        self.sync_history();
        let active = crate::servers::runtime::active(self).clone();
        let ids: Vec<String> = self
            .nav
            .stack
            .iter()
            .filter_map(|p| match &p.route {
                Route::Session { id, server } if *server == active && gone(self, id) => Some(id.clone()),
                _ => None,
            })
            .collect();
        self.nav.forget(|p| matches!(&p.route, Route::Session { id, server } if *server == active && ids.contains(id)));
    }
}

impl App {
    /// Side tab `key` of session `sid` is closing: Back doesn't open it again.
    pub(crate) fn forget_side_tab(&mut self, sid: &str, key: &str) {
        let active = crate::servers::runtime::active(self);
        let strip = self.panel_root(sid);
        let routes: Vec<Route> = self
            .nav
            .stack
            .iter()
            .filter(|p| matches!(&p.side, Side::Open(Some(k)) if k == key))
            .filter(|p| match &p.route {
                Route::Session { id, server } => server == active && self.panel_root(id) == strip,
                route => *route == *self.route && self.panel_session_id() == Some(strip),
            })
            .map(|p| p.route.clone())
            .collect();
        if !routes.is_empty() {
            self.nav.forget(|p| matches!(&p.side, Side::Open(Some(k)) if k == key) && routes.contains(&p.route));
        }
    }
}

/// The Go menu's Back and Forward (`keys_first`, so focused fields, modals and `on_key` see
/// ⌘[ and ⌘] before the menu item).
pub fn menu_items() -> Vec<MenuItem<App>> {
    use crate::menubar::keyed;
    vec![
        keyed(MenuItem::new(opencode_i18n::t!("desktop.menu.back"), |s: &mut App, tx: &mut Tx| {
            s.navigate(false, tx);
        }).id("Go/Back").menu("Go"), Bind::GoBack)
        .keys_first(),
        keyed(MenuItem::new(opencode_i18n::t!("desktop.menu.forward"), |s: &mut App, tx: &mut Tx| {
            s.navigate(true, tx);
        }).id("Go/Forward").menu("Go"), Bind::GoForward)
        .keys_first(),
    ]
}
