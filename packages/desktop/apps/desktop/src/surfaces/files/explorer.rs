//! Cyberdeck's project navigation. The native tree and the workbench share SessionFiles.
use crate::{App, palette::Pal};
use opencode_feature_files::FilesHost;
use opencode_kernel::Slot;
use opencode_ui::focus::FocusExt;
use opencode_ui::panel_chrome;
use rune::{El, TextEdit, TextStyle, Tx, Waker, col, icon, row, text};
use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver};

pub(crate) static EXPLORER: Slot<Explorer> = Slot::new();
const PREF: &str = "cyberdeck.explorer.projects";
const LABEL: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0);
const META: TextStyle = TextStyle::new(11.0, 450.0).lh(16.0).mono();

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Sessions,
    Files,
    Search,
}

#[derive(Default)]
pub(crate) struct Explorer {
    projects: BTreeSet<String>,
    session: Option<String>,
    directory: Option<String>,
    submitted: String,
    mode: Mode,
    query: TextEdit,
    results: Results,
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
    let state = s.kernel.slots.get_mut(&EXPLORER);
    state.wake = Some(wake);
    if crate::attended() {
        state.projects = crate::storage::json("opencode.global.dat", PREF)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
    }
}

pub(crate) fn mode(s: &App) -> Mode {
    let state = s.kernel.slots.get(&EXPLORER);
    if s.settings_open() || s.narrow() || state.session.as_deref() != s.workspace_id() {
        return Mode::Sessions;
    }
    state.mode
}

pub(crate) fn stamp(s: &App) -> (u64, Option<(u64, u64, u64)>) {
    let slots = &s.kernel.slots;
    (
        slots.version(&EXPLORER),
        (mode(s) == Mode::Files).then(|| {
            (
                slots.version(&super::FILES),
                slots.version(&crate::review::REVIEW),
                slots.version(&crate::panels::SIDE),
            )
        }),
    )
}

pub(crate) fn poll(s: &mut App) -> bool {
    let state = s.kernel.slots.untracked(&EXPLORER);
    let directory = s.workspace_id().and_then(|id| s.session_directory(id));
    if state.session.as_deref() != s.workspace_id() || state.directory.as_deref() != directory
    {
        let directory = directory.map(str::to_owned);
        let session = s.workspace_id().map(str::to_owned);
        let files = directory
            .as_deref()
            .is_some_and(|dir| state.projects.contains(dir));
        let state = s.kernel.slots.get_mut(&EXPLORER);
        state.session = session;
        state.directory = directory;
        state.submitted.clear();
        state.query = TextEdit::new("");
        state.results = Results::Idle;
        state.mode = Mode::Sessions;
        if files {
            select(s, Mode::Files);
        }
        return true;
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

pub(super) fn select(s: &mut App, next: Mode) {
    let Some(sid) = s.workspace_id().map(str::to_owned) else {
        return;
    };
    let dir = s.session_directory(&sid).map(str::to_owned);
    let state = s.kernel.slots.get_mut(&EXPLORER);
    state.mode = next;
    if matches!(next,Mode::Sessions|Mode::Files)
        && let Some(dir) = dir
    {
        let changed = if next == Mode::Files {
            state.projects.insert(dir)
        } else {
            state.projects.remove(&dir)
        };
        if changed && crate::attended() {
            crate::storage::set_json(
                "opencode.global.dat",
                PREF,
                &serde_json::json!(state.projects),
            );
        }
    }

    if next == Mode::Files {
        s.workspace_panes.panel_sidebar.files_tree_shown = false;
        super::on_tree_shown(s, &sid);
        if s.active_session_id().is_some() { s.ensure_session_review(&sid); }
    }
}

pub(crate) fn can_search(s: &App) -> bool {
    super::workbench::local(s).is_some()
}

pub(crate) fn open_search(s: &mut App, tx: &mut Tx) {
    if !*s.sidebar_open {
        s.toggle_sidebar(tx);
    }
    select(s, Mode::Search);
    tx.focus_when_shown("deck-query", false);
    tx.instant();
}

pub(crate) fn tabs(s: &App, p: &Pal) -> Option<El> {
    s.workspace_id()?;
    if s.settings_open() || s.narrow() {
        return None;
    }
    let active = mode(s);
    let compact = crate::view::sidebar::effective_w(s) < 206.0;
    let button = |key: &'static str, title: &'static str, next: Mode, glyph: &'static rune::Icon| {
        let chosen = active == next;
        let ink = if chosen { p.text } else { p.muted };
        row().key(key).role("tab").checked(chosen).label(title).help(title)
            .h(32.0).grow(1.0).min_w(0.0).center().px(2.0)
            .focus_inset(p).hover(p.hover).press(p.pressed)
            .child(if compact {
                icon(glyph, 16.0).color(ink)
            } else {
                text(title).font(TextStyle::new(12.0, if chosen { 600.0 } else { 480.0 }).lh(16.0)).color(ink).truncate_fade()
            })
            .children(chosen.then(|| row().pin(Some(0.0), None, Some(0.0), Some(-6.0))
                .h(16.0).justify_center().inert().child(crate::view::graphite::return_bar(p))))
            .on_press(move |s: &mut App, tx: &mut Tx| {
                if next == Mode::Search {
                    return open_search(s, tx);
                }
                select(s, next);
                tx.instant();
            })
    };
    Some(
        row()
            .key("deck-nav")
            .w_full()
            .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
            .mb(8.0)
            .child(button("deck-sessions", "Sessions", Mode::Sessions, &crate::view::sidebar::pinned_area::SESSIONS_STACK))
            .child(button("deck-files", "Files", Mode::Files, &rune_theme_opencode::icons::FOLDER))
            .children(
                can_search(s)
                    .then(|| button("deck-search-code", "Search", Mode::Search, &rune_theme_opencode::icons::MAGNIFYING_GLASS)),
            ),
    )
}

pub(crate) fn view(s: &App, p: &Pal) -> Option<El> {
    let sid = s.workspace_id()?;
    match mode(s) {
        Mode::Sessions => None,
        Mode::Search => Some(search_view(s, p)),
        Mode::Files => {
            let pane = s.kernel.slots.get(&super::FILES);
            let tree = match pane.sessions.get(sid) {
                Some(ws) if ws.tree_load.is_ready() => {
                    let path = s.active_file_tab().and_then(|(_, path)| path);
                    super::view::workspace_tree_view::<App>(p, sid, ws, path.as_deref(), None)
                }
                Some(ws) => super::view::tree_status_view::<App>(p, sid, ws.tree_load),
                None => text("Loading files…").font(LABEL).color(p.muted),
            };
            Some(
                col()
                    .key("deck-tree")
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .child(tree),
            )
        }
    }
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
        |_, _, _| false,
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
                col().grow(1.0).min_h(0.0).w_full(),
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
