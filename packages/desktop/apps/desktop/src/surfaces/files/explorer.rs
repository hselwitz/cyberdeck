//! Cyberdeck's project navigation. The native tree and the workbench share SessionFiles.
use crate::{App, palette::Pal, panels::SessionPane, plugin_host::native::sidebar};
use opencode_feature_panels::PanelViewCtx;
use rune_theme_opencode::icons as ic;
use opencode_feature_files::FilesHost;
use opencode_kernel::Slot;
use opencode_ui::focus::FocusExt;
use opencode_ui::panel_chrome;
use rune::{El, TextEdit, TextStyle, Tx, Waker, col, icon, row, text};

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};

pub(crate) static EXPLORER: Slot<Explorer> = Slot::new();
const MIN_DOCUMENT: f32 = 400.0;
const SPLIT: f32 = sidebar::MIN_W + MIN_DOCUMENT;
const LABEL: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0);
const META: TextStyle = TextStyle::new(11.0, 450.0).lh(16.0).mono();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    Files,
    Search,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Navigator {
    #[default]
    Hidden,
    Temporary(Page),
    Pinned(Page),
    // A pinned navigator gives way to the document in a compact pane.
    Docked(Page),
    // Keep the row under the pointer for a second click, even as the preview tab opens.
    Picking { until: f64, full: bool, pinned: bool },
}

enum Event {
    Restore(bool),
    Show(Page, f32),
    TogglePin,
    Preview { until: f64, full: bool },
    Pick,
    Hide,
}

impl Navigator {
    fn page(self, width: f32) -> Option<Page> {
        match self {
            Self::Hidden => None,
            Self::Picking { .. } => Some(Page::Files),
            Self::Docked(_) if width < SPLIT => None,
            Self::Docked(page) | Self::Temporary(page) | Self::Pinned(page) => Some(page),
        }
    }

    fn pinned(self) -> bool {
        matches!(self, Self::Pinned(_) | Self::Docked(_) | Self::Picking { pinned: true, .. })
    }

    fn full_width(self, width: f32) -> bool {
        width < SPLIT || matches!(self, Self::Picking { full: true, .. })
    }

    fn step(&mut self, event: Event) {
        *self = match (event, *self) {
            (Event::Restore(true), _) => Self::Docked(Page::Files),
            (Event::Restore(false) | Event::Hide, _) => Self::Hidden,
            (Event::Show(page, width), state) if state.pinned() => {
                if width < SPLIT { Self::Pinned(page) } else { Self::Docked(page) }
            }
            (Event::Show(page, _), _) => Self::Temporary(page),
            (Event::TogglePin, Self::Picking { pinned: true, .. }) => Self::Temporary(Page::Files),
            (Event::TogglePin, Self::Picking { .. }) => Self::Docked(Page::Files),
            (Event::TogglePin, Self::Temporary(page)) => Self::Docked(page),
            (Event::TogglePin, Self::Docked(page) | Self::Pinned(page)) => Self::Temporary(page),
            (Event::TogglePin, Self::Hidden) => Self::Pinned(Page::Files),
            (Event::Preview { until, full }, nav) => Self::Picking { until, full, pinned: nav.pinned() },
            (Event::Pick, Self::Picking { pinned: true, .. }) => Self::Docked(Page::Files),
            (Event::Pick, Self::Pinned(page) | Self::Docked(page)) => Self::Docked(page),
            (Event::Pick, _) => Self::Hidden,
        };
    }
}

#[derive(Default)]
pub(crate) struct Explorer {
    nav: Navigator,
    return_focus: Option<String>,
    session: Option<String>,
    directory: Option<String>,
    submitted: String,
    query: TextEdit,
    results: Results,
    scroll: Rc<Cell<f32>>,
    wake: Option<Waker>,
}

struct Hit {
    path: String,
    line: u32,
    before: String,
    matched: String,
    after: String,
}

#[derive(Default)]
enum Results {
    #[default]
    Idle,
    Pending(Receiver<std::io::Result<Vec<Hit>>>),
    Ready(Vec<Hit>),
    Failed,
}

pub(crate) fn setup(s: &mut App, wake: Waker) {
    s.kernel.slots.get_mut(&EXPLORER).wake = Some(wake);
}

pub(crate) fn available(s: &App) -> bool {
    !s.narrow() && !s.settings_open() && !s.home_shown() && s.workspace_id().is_some()
}

pub(crate) fn can_search(s: &App) -> bool {
    available(s) && super::workbench::local(s).is_some()
}

fn sync_workspace(s: &mut App) -> bool {
    let session = s.workspace_id();
    let directory = session.and_then(|id| s.workspace_directory(id));
    let state = s.kernel.slots.untracked(&EXPLORER);
    if state.session.as_deref() == session && state.directory.as_deref() == directory {
        return false;
    }
    // A conversation can change without leaving the checkout, including on first send.
    let same_checkout = directory.is_some() && state.directory.as_deref() == directory;
    let keep_search = same_checkout && super::workbench::local(s).is_some();
    let pinned = match directory {
        Some(_) if same_checkout => state.nav.pinned(),
        Some(dir) if crate::attended() => crate::storage::json("opencode.global.dat", &format!("cyberdeck.navigator.{dir}"))
            .is_some_and(|v| v == true),
        _ => false,
    };
    let session = session.map(str::to_owned);
    let directory = directory.map(str::to_owned);
    let state = s.kernel.slots.get_mut(&EXPLORER);
    state.session = session;
    state.directory = directory;
    state.return_focus = None;
    if keep_search {
        state.query.focused = false;
        state.nav.step(Event::Pick);
    } else {
        state.submitted.clear();
        state.query = TextEdit::new("");
        state.results = Results::Idle;
        state.nav.step(Event::Restore(pinned));
    }
    if !s.narrow() && !s.files().filter.text.is_empty() {
        s.files_mut().filter = TextEdit::new("");
    }
    true
}

pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if sync_workspace(s) {
        return true;
    }
    let state = s.kernel.slots.untracked(&EXPLORER);
    if let Navigator::Picking { until, .. } = state.nav {
        if tx.clock() >= until {
            s.kernel.slots.get_mut(&EXPLORER).nav.step(Event::Pick);
            tx.instant();
            return true;
        }
        tx.wake_at(until);
    }
    if !matches!(state.results, Results::Idle) && state.query.text.trim() != state.submitted {
        s.kernel.slots.get_mut(&EXPLORER).results = Results::Idle;
        return true;
    }
    if let Results::Pending(rx) = &state.results {
        let next = match rx.try_recv() {
            Ok(Ok(hits)) => Results::Ready(hits),
            Err(mpsc::TryRecvError::Empty) => return false,
            _ => Results::Failed,
        };
        s.kernel.slots.get_mut(&EXPLORER).results = next;
        return true;
    }
    false
}

fn page(s: &App, width: f32, launcher: bool) -> Option<Page> {
    let nav = s.kernel.slots.get(&EXPLORER).nav;
    nav.page(width).or(launcher.then_some(Page::Files))
}

pub(crate) fn visible(s: &App) -> Option<Page> {
    if !available(s) || !s.side_open() {
        return None;
    }
    let sid = s.panel_session_id()?;
    let tabs = &s.session_side(sid)?.tab_state.tabs;
    let key = crate::panels::tabs::session_pane_tab(tabs, SessionPane::Side)?;
    if !key.starts_with("file:") || s.shown_new_tab(sid, SessionPane::Side, Some(key)).is_some() {
        return None;
    }
    page(s, sidebar::current_panel_width(s), key == super::data::OPEN_TAB_KEY)
}

fn remember_pin(s: &App) {
    let state = s.kernel.slots.untracked(&EXPLORER);
    if crate::attended() && let Some(dir) = &state.directory {
        crate::storage::set_json_owned("opencode.global.dat", &format!("cyberdeck.navigator.{dir}"), serde_json::json!(state.nav.pinned()));
    }
}

pub(crate) fn open_files(s: &mut App, tx: &mut Tx) {
    if visible(s) == Some(Page::Files) {
        return dismiss(s, tx);
    }
    show_files(s, tx);
}

pub(crate) fn show_files(s: &mut App, tx: &mut Tx) {
    open(s, Page::Files, tx);
}

pub(crate) fn open_search(s: &mut App, tx: &mut Tx) {
    if visible(s) == Some(Page::Search) {
        return dismiss(s, tx);
    }
    open(s, Page::Search, tx);
}

fn open(s: &mut App, next: Page, tx: &mut Tx) {
    let Some(sid) = s.workspace_id().map(str::to_owned) else { return };
    sync_workspace(s);
    let previous = visible(s);
    let width = sidebar::current_panel_width(s);
    let state = s.kernel.slots.get_mut(&EXPLORER);
    if previous.is_none() {
        state.return_focus = tx.focused().map(str::to_owned);
    }
    state.nav.step(Event::Show(next, width));

    // Reuse an existing document without promoting or replacing its preview slot.
    let key = s.pane_shown_tab(SessionPane::Side).filter(|key| key.starts_with("file:"))
        .or_else(|| {
            let tabs = &s.session_side(s.panel_root(&sid))?.tab_state.tabs;
            tabs.all.iter().rev().find(|key| key.starts_with("file:")
                && crate::panels::tabs::session_tab_pane(tabs, key) == SessionPane::Side).cloned()
        })
        .unwrap_or_else(|| super::data::OPEN_TAB_KEY.to_owned());
    if !s.side_open() || !s.side_tab_visible(&key) || s.new_tab_covers_active() {
        s.show_pane_tab(tx, |s| s.show_side_tab(&sid, &key, Some(SessionPane::Side)));
    }
    if next == Page::Files {
        super::on_tree_shown(s, &sid);
        if s.active_session_id().is_some() {
            s.ensure_session_review(&sid);
        }
    }
    s.composer.focused = false;
    s.kernel.slots.get_mut(&crate::panels::SIDE).focus.focus();
    tx.focus_when_shown(if next == Page::Search { "deck-query" } else { "files-filter" }, false);
    tx.instant();
}

pub(crate) fn dismiss(s: &mut App, tx: &mut Tx) {
    let launcher = s.side_tab_visible(super::data::OPEN_TAB_KEY);
    let pinned = s.kernel.slots.untracked(&EXPLORER).nav.pinned();
    let compact = sidebar::current_panel_width(s) < SPLIT;
    let state = s.kernel.slots.get_mut(&EXPLORER);
    state.nav.step(if compact { Event::Pick } else { Event::Hide });
    let focus = state.return_focus.take();
    if pinned && !compact {
        remember_pin(s);
    }
    s.files_mut().filter.focused = false;
    if launcher {
        s.close_side_tab(super::data::OPEN_TAB_KEY, tx);
    }
    if let Some(key) = focus {
        tx.focus_when_shown(key, false);
    } else {
        tx.blur();
    }
    tx.instant();
}

// Leave the navigator in an empty workbench, without covering review or other open tabs.
pub(crate) fn after_close(s: &mut App, session: &str, pane: SessionPane) {
    if pane != SessionPane::Side || s.workspace_id() != Some(session) || s.narrow() || !s.side_stored_open() {
        return;
    }
    let Some(state) = s.session_side(s.panel_root(session)) else { return };
    let tabs = &state.tab_state.tabs;
    if tabs.all.iter().any(|k| crate::panels::tabs::session_tab_pane(tabs, k) != SessionPane::Bottom) {
        return;
    }
    browse(s, session);
    s.show_side_tab(session, super::data::OPEN_TAB_KEY, Some(SessionPane::Side));
}

pub(crate) fn browse(s: &mut App, sid: &str) {
    if s.narrow() || s.workspace_id() != Some(sid) { return; }
    sync_workspace(s);
    let width = sidebar::current_panel_width(s);
    s.kernel.slots.get_mut(&EXPLORER).nav.step(Event::Show(Page::Files, width));
}

pub(super) fn picked(s: &mut App, sid: &str, preview: bool, tx: &mut Tx) {
    if s.narrow() || s.workspace_id() != Some(sid) { return; }
    sync_workspace(s);
    let nav = s.kernel.slots.untracked(&EXPLORER).nav;
    let event = if preview && tx.press_point().is_some() && !tx.touch_tap() && tx.press_clicks() == 1 {
        let full = s.side_tab_visible(super::data::OPEN_TAB_KEY);
        if full || !nav.pinned() || sidebar::current_panel_width(s) < SPLIT {
            Event::Preview { until: tx.clock() + tx.double_click_interval(), full }
        } else {
            Event::Pick
        }
    } else {
        Event::Pick
    };
    let state = s.kernel.slots.get_mut(&EXPLORER);
    state.nav.step(event);
    state.return_focus = None;
    s.files_mut().filter.focused = false;
}

pub(super) fn temporary(s: &App) -> bool {
    s.is_side_focused() && visible(s).is_some()
        && (!s.kernel.slots.untracked(&EXPLORER).nav.pinned() || sidebar::current_panel_width(s) < SPLIT)
}

/// Whether the document has a trailing navigator, or None when it is covered.
pub(super) fn beside_document(s: &App, width: f32) -> Option<bool> {
    let nav = s.kernel.slots.untracked(&EXPLORER).nav;
    let shown = nav.page(width).is_some();
    (!shown || !nav.full_width(width)).then_some(shown)
}

pub(crate) fn field_key(s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != rune::Key::Escape || ev.mods != rune::Mods::default() || visible(s).is_none() {
        return false;
    }
    if s.kernel.slots.untracked(&EXPLORER).nav.pinned() && sidebar::current_panel_width(s) >= SPLIT {
        tx.blur();
    } else {
        dismiss(s, tx);
    }
    true
}

pub(super) fn layout(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>, document: impl FnOnce(f32) -> El) -> El {
    let width = ctx.pane_size.0;
    let launcher = ctx.tab.file.is_none();
    if ctx.visible {
        rune::Tracked::untracked(&s.plugins).last_sidebar_panel_w.set(width);
    }
    let Some(page) = page(s, width, launcher) else { return document(width) };
    let single = launcher || s.kernel.slots.get(&EXPLORER).nav.full_width(width);
    let max = (width - MIN_DOCUMENT).clamp(sidebar::MIN_W, sidebar::MAX_W);
    let w = s.workspace_panes.panel_sidebar.width.unwrap_or(sidebar::MIN_W).clamp(sidebar::MIN_W, max);
    let view = navigator(s, p, ctx, page);
    if single {
        return view;
    }
    row().key("deck-file-layout").w_full().grow(1.0).min_h(0.0).clip_soft(0.0)
        .child(col().grow(1.0).min_w(0.0).h_full().clip_soft(0.0).child(document(width - w)))
        .child(view.w(w).border_sides([0.0, 0.0, 0.0, 1.0], p.border_muted).border_layout())
        .child(sidebar::handle(w, sidebar::MIN_W, max, sidebar::Side::End, None))
}

fn navigator(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>, page: Page) -> El {
    let sid = ctx.session_id;
    let pinned = s.kernel.slots.get(&EXPLORER).nav.pinned();
    let title = match page {
        Page::Files if opencode_kit::path::is_scratch(ctx.directory) => "Standalone task",
        Page::Files => opencode_kit::path::basename(ctx.directory),
        Page::Search => "Find in files",
    };
    let tool = |key: &'static str, label: &'static str, glyph: &'static rune::Icon| {
        row().key(key).role("button").label_static(label).help(label)
            .size(26.0, 26.0).center().radius(5.0).focus_inset(p)
            .hover(p.hover).press(p.pressed)
            .child(icon(glyph, 15.0).color(p.icon_muted))
    };
    let header = row().w_full().h(34.0).px(7.0).gap(2.0).center_y()
        .child(text(title.to_owned()).font(LABEL).color(p.text).min_w(0.0).grow(1.0).truncate_fade().help(title.to_owned()))
        .children((page == Page::Files).then(|| {
            tool("deck-file", "Open file", &ic::MAGNIFYING_GLASS)
                .help_keys(crate::keymap::Bind::FileOpen.keycaps())
                .on_press(App::open_file_search)
        }))
        .children((page == Page::Files).then(|| {
            tool("deck-refresh", "Refresh files", &ic::REFRESH)
                .on_press(|s: &mut App, tx: &mut Tx| {
                    if let Some(id) = s.workspace_id().map(str::to_owned) {
                        s.refresh_workspace_tree(&id, true);
                        tx.instant();
                    }
                })
        }))
        .children((ctx.pane_size.0 >= SPLIT).then(|| {
            tool("deck-pin", if pinned { "Unpin navigator" } else { "Keep navigator open" }, &crate::shell::navigation::row_actions::PIN)
                .checked(pinned)
                .fill(if pinned { p.layer2 } else { rune::Color::TRANSPARENT })
                .on_press(|s: &mut App, tx: &mut Tx| {
                    s.kernel.slots.get_mut(&EXPLORER).nav.step(Event::TogglePin);
                    remember_pin(s);
                    tx.instant();
                })
        }))
        .child(tool("deck-close-tree", "Close navigator", &ic::CLOSE).on_press(dismiss));
    let content = match page {
        Page::Search => search_view(s, p).px(8.0),
        Page::Files => match s.kernel.slots.get(&super::FILES).sessions.get(sid) {
            Some(ws) => super::view::sidebar_contents(s, p, sid, ws, ctx.tab.file.as_deref()),
            None => text("Loading files…").font(LABEL).color(p.muted).padding(8.0),
        },
    };
    col().key("deck-navigator").w_full().h_full().min_h(0.0).clip_soft(0.0)
        .fill(p.bg_base).child(header).child(content)
}

fn search_view(s: &App, p: &Pal) -> El {
    let state = s.kernel.slots.get(&EXPLORER);
    let field = panel_chrome::filter_field(
        p,
        "deck-query",
        &state.query,
        "deck-query-inner",
        "Find in files",
        |s: &mut App| &mut s.kernel.slots.get_mut(&EXPLORER).query,
        search,
        |s, tx| {
            let state = s.kernel.slots.get_mut(&EXPLORER);
            state.query = TextEdit::new("");
            state.results = Results::Idle;
            tx.instant();
        },
        false,
        field_key,
    );
    let label = match &state.results {
        Results::Idle => "Press Return to search".to_owned(),
        Results::Pending(_) => "Searching…".to_owned(),
        Results::Failed => "Search failed · Check project".to_owned(),
        Results::Ready(hits) if hits.len() > LIMIT => format!("First {LIMIT} matching lines"),
        Results::Ready(hits) if hits.is_empty() => "No matches".to_owned(),
        Results::Ready(hits) if hits.len() == 1 => "1 matching line".to_owned(),
        Results::Ready(hits) => format!("{} matching lines", hits.len()),
    };
    let mut body = col()
        .key("deck-search-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(6.0)
        .child(field)
        .child(text(label).font(META).color(p.muted).truncate_fade());
    if let Results::Ready(hits) = &state.results {
        let scroll = state.scroll.clone();
        let restore = scroll.get();
        let rows = col()
            .w_full()
            .children(hits.iter().take(LIMIT).enumerate().map(|(idx, hit)| {
                let path = hit.path.clone();
                let line = hit.line;
                let title = format!("{path}:{line}");
                let (parent, name) = path.rsplit_once('/').unwrap_or(("", &path));
                col()
                    .key(format!("deck-hit-{idx}"))
                    .role("button")
                    .label(title.clone()).help(title)
                    .h(if parent.is_empty() { 46.0 } else { 62.0 })
                    .w_full()
                    .px(6.0)
                    .pt(6.0)
                    .radius(4.0)
                    .hover(p.hover)
                    .focus_inset(p)
                    .child(row().w_full().center_y().gap(6.0)
                        .child(text(name.to_owned()).font(LABEL).color(p.text).grow(1.0).min_w(0.0).truncate_head())
                        .child(text(format!("L{line}")).font(META).color(p.muted)))
                    .children((!parent.is_empty()).then(|| text(parent.to_owned()).font(META).color(p.faint).w_full().truncate_head()))
                    .child(row().w_full().center_y()
                        .child(text(hit.before.clone()).font(META).color(p.muted).max_w(68.0).truncate_head())
                        .child(text(hit.matched.clone()).font(META).color(p.accent).fill(p.search_bg).max_w(78.0).truncate_fade())
                        .child(text(hit.after.clone()).font(META).color(p.muted).grow(1.0).min_w(0.0).truncate_fade()))
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        s.open_workspace_file(&path, false, Some(line), tx)
                    })
            }));
        body = body.child(
            session_view::scroller::scroller("deck-matches").build::<App>(
                p,
                col().grow(1.0).min_h(0.0).w_full()
                    .on_mount_any(move |tx| tx.scroll_to_instant("deck-matches", 0.0, restore))
                    .on_scroll_offset(move |at| scroll.set(at.offset[1])),
                rows,
            ),
        );
    }
    body
}

const LIMIT: usize = 100;

fn search(s: &mut App, tx: &mut Tx) {
    let Some(dir) = super::workbench::local(s).map(str::to_owned) else {
        return;
    };
    let state = s.kernel.slots.get_mut(&EXPLORER);
    let query = state.query.text.trim().to_owned();
    if query.is_empty() {
        state.results = Results::Idle;
        return;
    }
    if matches!(state.results, Results::Pending(_)) {
        return;
    }
    let (send, rx) = mpsc::channel();
    let wake = state.wake.clone();
    state.submitted = query.clone();
    state.scroll = Rc::default();
    state.results = Results::Pending(rx);
    std::thread::spawn(move || {
        if send.send(find(&dir, &query)).is_ok()
            && let Some(wake) = wake
        {
            wake();
        }
    });
    tx.instant();
}

fn find(dir: &str, query: &str) -> std::io::Result<Vec<Hit>> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    // Fixed strings, separate arguments and NUL-delimited paths keep quotes and colons literal.
    let mut child = Command::new("/usr/bin/git")
        .current_dir(dir)
        .args([
            "--no-pager",
            "grep",
            "--no-index",
            "--exclude-standard",
            "--no-textconv",
            "--no-color",
            "-n",
            "--column",
            "-z",
            "-I",
            "-i",
            "-F",
            "-e",
            query,
            "--",
            ".",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes);
    let status = child.wait()?;
    read?;
    if !status.success() && status.code() != Some(1) && (bytes.len() as u64) < MAX_BYTES {
        return Err(std::io::Error::other("git grep failed"));
    }
    let mut hits = Vec::new();
    let mut rest = &bytes[..];
    while hits.len() <= LIMIT {
        let Some((path, tail)) = split(rest, 0) else {
            break;
        };
        let Some((number, tail)) = split(tail, 0) else {
            break;
        };
        let Some((column, tail)) = split(tail, 0) else {
            break;
        };
        let Some((line, tail)) = split(tail, b'\n') else {
            break;
        };
        rest = tail;
        let Ok(path) = std::str::from_utf8(path) else {
            continue;
        };
        let Some(line_no) = std::str::from_utf8(number)
            .ok()
            .and_then(|n| n.parse().ok())
        else {
            continue;
        };
        // Git reports a one-based byte column, including matches deep in a long line.
        let Some(offset) = std::str::from_utf8(column).ok().and_then(|n| n.parse::<usize>().ok())
            .and_then(|col| col.checked_sub(1)) else { continue };
        let Some((left, right)) = line.split_at_checked(offset) else { continue };
        let right = String::from_utf8_lossy(right);
        let end = right.ceil_char_boundary(query.len().min(right.len()));
        let left = String::from_utf8_lossy(&left[left.len().saturating_sub(48)..]);
        hits.push(Hit {
            path: path.trim_start_matches("./").to_owned(),
            line: line_no,
            before: left[left.char_indices().rev().nth(8).map_or(0, |(i, _)| i)..].trim_start().to_owned(),
            matched: right[..end].chars().take(80).collect(),
            after: right[end..].chars().take(80).collect(),
        });
    }
    if hits.len() <= LIMIT && bytes.len() as u64 == MAX_BYTES {
        return Err(std::io::Error::other("search output too large"));
    }
    Ok(hits)
}

fn split(bytes: &[u8], delimiter: u8) -> Option<(&[u8], &[u8])> {
    let end = bytes.iter().position(|b| *b == delimiter)?;
    Some((&bytes[..end], &bytes[end + 1..]))
}
