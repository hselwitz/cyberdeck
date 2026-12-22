//! Home's front page: a box to start work from and the tasks you've run on the left, your
//! projects on the right. A task is a session in a folder of its own, outside every project.
//! Picking a project, or searching, shows Home's session list instead ([`front`]).

use super::*;
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
mod demo;
mod facts;
mod project_rows;
mod start;
mod task_rows;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use demo::tasks as demo_tasks;
pub(crate) use facts::{heap_bytes, poll};
pub(crate) use start::{Opening, begin};

pub(crate) static DESK: opencode_kernel::Slot<Desk> = opencode_kernel::Slot::new();

#[derive(Default)]
pub(crate) struct Desk {
    text: rune::TextEdit,
    to: To,
    listed: Listed,
    ask: Ask,
    drag: Drag,
    facts: facts::Facts,
}

/// Where the box starts its session.
#[derive(Clone, Default, PartialEq)]
enum To {
    #[default]
    Task,
    Project(String),
}

/// How many tasks the page lists.
#[derive(Clone, Copy, Default, PartialEq)]
enum Listed {
    #[default]
    Latest,
    All,
}

/// Whether files are being dragged over the page.
#[derive(Clone, Copy, Default, PartialEq)]
enum Drag {
    #[default]
    Away,
    Over,
}

/// The waiting run whose request is open on the page. Home opens the first one as you arrive.
/// One that starts waiting later stays shut, so no button appears under a click meant for another.
#[derive(Clone, Default, PartialEq)]
enum Ask {
    #[default]
    Arriving,
    Shut,
    Open(String),
}

enum AskEvent {
    Leave,
    Arrive { first: Option<String> },
    Toggle(String),
}

impl Ask {
    fn step(&mut self, event: AskEvent) {
        *self = match (std::mem::take(self), event) {
            (_, AskEvent::Leave) => Self::Arriving,
            (Self::Arriving, AskEvent::Arrive { first }) => first.map_or(Self::Shut, Self::Open),
            (was, AskEvent::Arrive { .. }) => was,
            (Self::Open(open), AskEvent::Toggle(run)) if open == run => Self::Shut,
            (_, AskEvent::Toggle(run)) => Self::Open(run),
        }
    }

    fn shows(&self, run: &str) -> bool {
        matches!(self, Self::Open(open) if open == run)
    }
}

const TITLE: TextStyle = TextStyle::new(15.0, 440.0).lh(21.0);
const TITLE_NEW: TextStyle = TextStyle::new(15.0, 600.0).lh(21.0);
const SAID: TextStyle = TextStyle::new(13.5, 440.0).lh(20.0);
const HEADING: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
const WORD: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0);
const WORD_NEW: TextStyle = TextStyle::new(13.0, 600.0).lh(18.0);

/// How wide the start box and the tasks get.
const LEFT_MAX: f32 = 840.0;

/// Whether Home shows its front page rather than a session list.
pub(super) fn front(s: &App) -> bool {
    s.home_selected().is_none() && s.search.text.trim().is_empty() && !s.home_search_open()
}

/// The page in a panel `panel_w` wide: two columns that scroll by themselves in a wide window,
/// one under the other in a smaller one.
pub(super) fn page(s: &App, p: &Pal, tier: Tier, [panel_w, panel_h]: [f32; 2]) -> El {
    let snap = list::HomeStatusSnap::of(s);
    let slots = crate::plugin_host::home_main_slots(s, p);
    if slots.is_empty() && nothing_yet(s) {
        return around(s, p, first(s, p, tier, panel_h));
    }
    let left = |pad: [f32; 4]| {
        col().key("desk-left").w_full().max_w(LEFT_MAX + pad[1] + pad[3])
            .pt(pad[0]).pr(pad[1]).pb(pad[2]).pl(pad[3]).gap(tier.pick(24.0, 32.0))
            .child(start::view(s, p))
            .children((!slots.is_empty()).then(|| col().key("plugin-home-main").w_full().gap(8.0).children(slots)))
            .child(task_rows::view(s, p, tier, &snap))
    };
    let body = if tier == Tier::Wide {
        let right_w = (panel_w * 0.39).clamp(400.0, 600.0);
        let roomy = panel_w >= 1280.0;
        let (side, gap) = if roomy { (80.0, 64.0) } else { (48.0, 40.0) };
        let (outer, inner) = if roomy { (56.0, 48.0) } else { (32.0, 32.0) };
        row().key("desk").w_full().grow(1.0).min_h(0.0)
            .child(column(s, p, "home", p.bg_base, Some(graphite::grid(p)), col().w_full().items_center().child(left([56.0, gap, 48.0, side]))).grow(1.0).w(0.0))
            .child(
                column(s, p, "home-projects-scroll", p.bg_deep, None, col().w_full().pt(48.0).pb(48.0).pl(inner).pr(outer).child(project_rows::view(s, p, &snap, p.bg_deep, right_w - inner - outer)))
                    .w(right_w)
                    .border_sides([0.0, 0.0, 0.0, 1.0], p.border_muted),
            )
    } else {
        let side = tier.pick(16.0, 40.0);
        let inner_w = (panel_w - 2.0 * side).min(LEFT_MAX);
        let stack = col().w_full().items_center()
            .child(left([tier.pick(20.0, 40.0), side, 0.0, side]))
            .child(col().w_full().max_w(LEFT_MAX + 2.0 * side).px(side).pt(28.0).pb(48.0).child(project_rows::view(s, p, &snap, p.bg_base, inner_w)));
        col().key("desk").w_full().grow(1.0).min_h(0.0).child(column(s, p, "home", p.bg_base, Some(graphite::grid(p)), stack).grow(1.0))
    };
    around(s, p, body)
}

/// Whether there's nothing to list: no projects, no tasks, and no agent at work elsewhere.
/// The list has to have loaded, so a slow server never looks like a new one.
pub(crate) fn nothing_yet(s: &App) -> bool {
    front(s)
        && s.used_projects().is_empty()
        && !servers::grouped(s)
        && matches!(crate::projects::home::list_view(s), opencode_servers::home_load::ListView::Ready { .. })
        && task_rows::all(s).is_empty()
        && project_rows::none(s)
}

/// The page before there's anything to list: the name, the box, and where projects come from.
fn first(s: &App, p: &Pal, tier: Tier, panel_h: f32) -> El {
    let add = row().key("desk-add-project").role("button").label_static(t!("home.project.add")).h(28.0).px(6.0).center().radius(3.0)
        .focus_inset(p).hover(p.hover).press(p.pressed)
        .child(text(t!("home.project.add")).font(WORD_NEW).color(p.text))
        .on_press(project_rows::add);
    let content = col().w_full().items_center().pt((panel_h * 0.27).clamp(24.0, 280.0)).pb(48.0).px(tier.pick(16.0, 40.0))
        .child(col().key("desk-first").w_full().max_w(736.0).gap(24.0)
            .child(opencode_ui::brand::wordmark(p, 22.0).w_full().justify_center())
            .child(start::view(s, p))
            .child(row().w_full().justify_center().center_y().gap(2.0)
                .child(text("Have a folder to work in?").font(WORD).color(p.muted))
                .child(add)));
    col().key("desk").w_full().grow(1.0).min_h(0.0)
        .child(column(s, p, "home", p.bg_base, Some(graphite::grid(p)), content).grow(1.0))
}

/// What every version of the page has: its heading for a screen reader, its tip and its drop target.
fn around(s: &App, p: &Pal, body: El) -> El {
    let page = col().key("home-page").grow(1.0).w_full().h_full().min_h(0.0)
        .children(crate::speech::listening(s).then(home_heading))
        .child(col().key("home-body").w_full().grow(1.0).shrink().min_h(0.0).child(body).children(tip::tip(s, p)));
    drops(page)
}

/// `under` stays put behind what scrolls.
fn column(s: &App, p: &Pal, key: &'static str, fill: Color, under: Option<El>, content: El) -> El {
    let viewport = col().w_full().shrink().min_h(0.0).clip_soft(0.0).focusable(true).tab_index(-1).no_focus_ring()
        .on_scroll_offset(list::watch_home_scroll(s, list::ScrollTarget::Home));
    col().h_full().min_h(0.0).fill(fill).children(under)
        .child(session_view::scroller::scroller(key).build::<App>(p, viewport, content).grow(1.0))
}

/// Files dropped anywhere on the page start a session with them attached.
fn drops(page: El) -> El {
    page.on_drop_files(|s: &mut App, paths: &[PathBuf], tx: &mut Tx| {
        s.kernel.slots.get_mut(&DESK).drag = Drag::Away;
        start::go(s, start::Then::Attach(paths.to_vec()), tx);
    })
    .accepts_drag(|s: &App, paths: &[PathBuf]| {
        #[cfg(not(target_arch = "wasm32"))]
        if crate::diag_viewer::is_single_external_runecap_for(s, paths) {
            return false;
        }
        !paths.is_empty() && !crate::plugin_host::services::ui::any_dialog_open(s)
    })
    .on_drop_hover(|s: &mut App, over: bool, tx: &mut Tx| {
        s.kernel.slots.get_mut(&DESK).drag = if over { Drag::Over } else { Drag::Away };
        tx.instant();
    })
}

/// A column's heading, with its one action at the end.
fn heading(p: &Pal, title: &'static str, action: Option<El>) -> El {
    row().w_full().h(40.0).center_y()
        .child(text(title).role("heading").font(HEADING).color(p.text).grow(1.0))
        .children(action)
}

fn quiet_button(p: &Pal, key: &'static str, label: &'static str) -> El {
    row().key(key).role("button").label_static(label).h(28.0).px(8.0).center().radius(3.0)
        .focus_inset(p).hover_group_focus().hover(p.hover).press(p.pressed)
        .child(text(label).font(WORD).color(p.muted).group_color(p.text))
}

/// The request run `root` waits on, answered where it stands, when it's the one open.
fn request(s: &App, p: &Pal, root: &str) -> Option<El> {
    s.kernel.slots.get(&DESK).ask.shows(root).then(|| crate::shell::activity::request_view(s, p, root)).flatten()
}

/// A press on a session's row: its request, when one can be answered here, or else the session.
fn press(s: &mut App, root: &str, kind: Kind, tx: &mut Tx) {
    if kind != Kind::Waiting || !crate::shell::activity::has_request(s, root) {
        return s.open(root, tx);
    }
    s.kernel.slots.get_mut(&DESK).ask.step(AskEvent::Toggle(root.to_owned()));
    tx.instant();
}

/// What a row says about its session, most pressing first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Waiting,
    Failed,
    Working,
    New,
    Seen,
}

fn kind(snap: &list::HomeStatusSnap<'_>, info: &SessionInfo) -> Kind {
    let marks = snap.marks(&info.id);
    match () {
        _ if marks.attention => Kind::Waiting,
        _ if marks.busy => Kind::Working,
        _ if marks.unread && info.outcome == model::SessionOutcome::Failed => Kind::Failed,
        _ if marks.unread => Kind::New,
        _ => Kind::Seen,
    }
}

fn activity<'a>(s: &'a App, info: &'a SessionInfo, kind: Kind) -> crate::shell::activity::Activity<'a> {
    use crate::shell::navigation::model::Status;
    let status = match kind {
        Kind::Waiting => Status::Approval,
        Kind::Working => Status::Working,
        Kind::Failed => Status::Failed,
        Kind::New => Status::Unread,
        Kind::Seen => Status::Idle,
    };
    crate::shell::activity::for_row(s, crate::servers::runtime::active(s), &info.id, status)
}

/// A row's age: how long it has waited or worked, or when it last did anything.
fn age(s: &App, info: &SessionInfo, activity: crate::shell::activity::Activity<'_>) -> String {
    use crate::shell::activity::Activity;
    let at = match activity {
        Activity::NeedsYou { since: Some(at), .. } | Activity::Working { since: Some(at), .. } => at,
        _ => s.recent_page.active_ms(info),
    };
    crate::shell::navigation::row::short_age(s.now_minute_ms(), at)
}
