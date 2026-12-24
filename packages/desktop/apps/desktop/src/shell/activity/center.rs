//! Global within the selected service, independent of project and tab visibility.
use super::request::{self, Answer};
use super::{Activity, for_row, outcome};
use crate::App;
use crate::palette::Pal;
use crate::shell::navigation::model::Status;
use crate::view::UI_MED;
use opencode_ui::style::{CAPTION, TELEMETRY};
use opencode_kernel::{AppOverlays, Slot};
use opencode_kit::model::SessionInfo;
use opencode_ui::focus::FocusExt;
use rune::{Color, Cx, El, Icon, Key, KeyEvent, TextStyle, Tracked, Tx, col, el, icon, row, spacer, text};
use rustc_hash::FxHashSet;

pub(super) const COMMAND: &str = "cyberdeck.activity";
pub(super) const NEXT: &str = "cyberdeck.activity.next";
pub(super) const OVERLAY: &str = "overlay.cyberdeck.activity";
pub(super) static CENTER: Slot<Center> = Slot::new();
const LIST: &str = "deck-activity-scroll";
const PANEL: &str = "deck-activity-center";
const RECENT: usize = 8;
const DAY: i64 = 86_400_000;
const CLOCK: TextStyle = TextStyle::new(11.0, 480.0).mono().lh(16.0);
/// A run's current step and a key's label: mono, as the instruments around them are.
const STEP: TextStyle = TextStyle::new(11.0, 450.0).mono().lh(16.0);
const SMALL: TextStyle = TextStyle::new(11.5, 460.0).lh(16.0);
/// The overlay's header: its height is fixed, so its cut face can be drawn to size.
const HEADER_H: f32 = 44.0;
const FOOTER_H: f32 = 34.0;
/// The most segments the header's gauge draws, one per live run.
const GAUGE: usize = 12;
static SIGNAL: Icon = Icon {
    name: "deck-activity",
    view: 18.0,
    body: r#"<path d="M1 9h4l2.5-6 3 12L13 9h4" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linejoin="round" stroke-linecap="round"/>"#,
};

#[derive(Default)]
pub(super) enum Center {
    #[default]
    Closed,
    Open {
        selected: Option<String>,
        restore: Option<String>,
        /// When an answer last moved the selection on to another run (`App::now_ms`).
        moved: i64,
    },
}

enum Event {
    Open { selected: Option<String>, restore: Option<String> },
    Select(String),
    /// A request was answered, so the selection moves on to the next run waiting, if any.
    Answered { next: Option<String>, at: i64 },
    Close,
}

impl Center {
    fn step(&mut self, event: Event) -> Option<String> {
        match event {
            Event::Open { selected, restore } => *self = Self::Open { selected, restore, moved: 0 },
            Event::Select(id) => {
                if let Self::Open { selected, .. } = self {
                    *selected = Some(id);
                }
            }
            Event::Answered { next, at } => {
                if let Self::Open { selected, moved, .. } = self {
                    *moved = at;
                    if next.is_some() {
                        *selected = next;
                    }
                }
            }
            Event::Close => {
                if let Self::Open { restore, .. } = std::mem::take(self) {
                    return restore;
                }
            }
        }
        None
    }
}

pub(crate) fn toggle(s: &mut App, tx: &mut Tx) {
    if matches!(s.kernel.slots.untracked(&CENTER), Center::Open { .. }) {
        return close(s, tx);
    }
    let selected = entries(s).first().map(|item| item.id.to_owned());
    let restore = tx.focused().map(str::to_owned);
    s.kernel.slots.get_mut(&CENTER).step(Event::Open { selected, restore: restore.clone() });
    s.on_overlay_opened(OVERLAY, restore);
    tx.focus(PANEL, false);
    tx.instant();
}

fn dismiss(s: &mut App, tx: &mut Tx) -> Option<String> {
    let restore = s.kernel.slots.get_mut(&CENTER).step(Event::Close);
    s.on_overlay_closed(OVERLAY);
    tx.instant();
    restore
}

pub(super) fn close(s: &mut App, tx: &mut Tx) {
    if let Some(key) = dismiss(s, tx) {
        tx.return_focus(key, tx.focus_visible());
    }
}

pub(super) fn open(s: &mut App, id: &str, tx: &mut Tx) {
    dismiss(s, tx);
    s.open(id, tx);
}

/// Answers run `root`'s request `id`, and moves on to the run waiting after it.
pub(super) fn answer(s: &mut App, root: &str, id: &str, answer: Answer) {
    let waiting = waiting(s);
    if !request::send(s, root, id, answer) {
        return;
    }
    let after = waiting.iter().position(|run| run == root).map_or(0, |at| at + 1);
    let next = waiting[after..].iter().chain(&waiting[..after]).find(|run| *run != root).cloned();
    let at = *s.now_ms;
    s.kernel.slots.get_mut(&CENTER).step(Event::Answered { next, at });
}

/// The runs waiting for you, longest first.
fn waiting(s: &App) -> Vec<String> {
    entries(s).iter().take_while(|item| item.group == Group::Attention).map(|item| item.id.to_owned()).collect()
}

/// Opens the run that has waited longest, or the one after the run already open.
pub(super) fn next_waiting(s: &mut App, tx: &mut Tx) {
    let runs = waiting(s);
    let here = s.active_session_id().map(|id| s.root_of(id));
    let after = runs.iter().position(|run| Some(run.as_str()) == here).map_or(0, |at| at + 1);
    let Some(next) = runs.get(after).or(runs.first()).cloned() else { return };
    if matches!(s.kernel.slots.untracked(&CENTER), Center::Open { .. }) {
        dismiss(s, tx);
    }
    s.open(&next, tx);
}

pub(super) fn any_waiting(s: &App) -> bool {
    s.marks_snapshot().live_roots().any(|(_, waiting)| waiting)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Attention,
    Working,
    Recent,
}

struct Item<'a> {
    id: &'a str,
    info: Option<&'a SessionInfo>,
    activity: Activity<'a>,
    group: Group,
    time: i64,
}

fn entries(s: &App) -> Vec<Item<'_>> {
    let marks = s.marks_snapshot();
    let mut roots = FxHashSet::default();
    let mut rows = Vec::with_capacity(RECENT);
    for (id, waiting) in marks.live_roots() {
        roots.insert(id);
        let status = if waiting { Status::Approval } else { Status::Working };
        let activity = for_row(s, s.checkout.active_untracked(), id, status);
        let (group, since) = match activity {
            Activity::NeedsYou { since, .. } => (Group::Attention, since),
            Activity::Working { since, .. } => (Group::Working, since),
            _ => continue,
        };
        rows.push(Item { id, info: s.session_untracked(id), activity, group, time: since.unwrap_or(i64::MAX) });
    }
    rows.sort_unstable_by_key(|item| (item.group, item.time, item.id));
    let live = rows.len();
    let after = s.now_minute_ms() - DAY;
    for info in Tracked::untracked(&s.sessions) {
        let Some(time) = info.idle.get().filter(|&t| t >= after) else { continue };
        let id = info.id.as_str();
        if info.parent.is_some()
            || info.is_archived()
            || roots.contains(id)
            || crate::plugin_host::services::session::owners::is_hidden(s, id)
        {
            continue;
        }
        let activity = outcome(info);
        if activity == Activity::Idle {
            continue;
        }
        let at = live + rows[live..].partition_point(|i| i.time > time || (i.time == time && i.id < id));
        if at >= live + RECENT {
            continue;
        }
        if rows.len() == live + RECENT {
            rows.pop();
        }
        rows.insert(at, Item { id, info: Some(info), group: Group::Recent, time, activity });
    }
    rows
}

fn index(items: &[Item<'_>], selected: &Option<String>) -> usize {
    items.iter().position(|item| Some(item.id) == selected.as_deref()).unwrap_or(0)
}

pub(super) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Center::Open { selected, moved, .. } = s.kernel.slots.untracked(&CENTER) else { return false };
    if ev.key == Key::Escape {
        close(s, tx);
        return true;
    }
    if let Key::Text(typed) = &ev.key {
        let Some(reply) = request::answer_for(typed) else { return false };
        let items = entries(s);
        let root = items.get(index(&items, selected)).filter(|item| item.group == Group::Attention).map(|item| item.id);
        let asked = root.and_then(|root| {
            let id = request::of(s, root)?.id;
            request::settled(s, id, *moved).then(|| (root.to_owned(), id.to_owned()))
        });
        if let Some((root, id)) = asked {
            answer(s, &root, &id, reply);
            if let Center::Open { selected: Some(next), .. } = s.kernel.slots.untracked(&CENTER) {
                tx.scroll_into_view_in(LIST, format!("activity-{next}"));
            }
            tx.instant();
        }
        return true;
    }
    if !matches!(ev.key, Key::Up | Key::Down | Key::Home | Key::End | Key::Enter | Key::Tab) {
        return false;
    }
    let items = entries(s);
    let count = items.len();
    if count == 0 {
        return true;
    }
    let pos = index(&items, selected);
    let next = match ev.key {
        Key::Enter => {
            let id = items[pos].id.to_owned();
            open(s, &id, tx);
            return true;
        }
        Key::Home => 0,
        Key::End => count - 1,
        Key::Up => (pos + count - 1) % count,
        Key::Tab if ev.mods.shift => (pos + count - 1) % count,
        _ => (pos + 1) % count,
    };
    let id = items[next].id.to_owned();
    tx.scroll_into_view_in(LIST, format!("activity-{id}"));
    s.kernel.slots.get_mut(&CENTER).step(Event::Select(id));
    tx.instant();
    true
}

pub(crate) fn control(s: &App, p: &Pal, compact: bool) -> El {
    let (live, needed) = s
        .marks_snapshot()
        .live_roots()
        .fold((0, 0), |(count, waiting), (_, needs_input)| (count + 1, waiting + usize::from(needs_input)));
    let open = matches!(s.kernel.slots.get(&CENTER), Center::Open { .. });
    let ink = if needed > 0 {
        p.warning
    } else if live > 0 || open {
        p.signal
    } else {
        p.icon_muted
    };
    let label = if needed > 0 {
        format!("Activity · {live} live · {needed} waiting")
    } else if live > 0 {
        format!("Activity · {live} live")
    } else {
        "Activity".to_owned()
    };
    let button = row()
        .key(if compact { "activity-header" } else { "activity-footer" })
        .role("button")
        .label(label.clone())
        .help(label)
        .help_keys(keys(s))
        .expanded(open)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .focus_inset(p)
        .radius(3.0)
        .h(30.0)
        .center_y()
        .gap(8.0)
        .fill(if open {
            p.pressed
        } else if needed > 0 {
            ink.alpha(0.08)
        } else {
            Color::TRANSPARENT
        })
        .hover(p.hover)
        .press(p.pressed)
        .on_press(toggle)
        .child(icon(&SIGNAL, 16.0).color(ink));
    let button = if compact {
        button.px(6.0)
    } else {
        button
            .w_full()
            .px(8.0)
            .child(
                text("Activity")
                    .font(UI_MED)
                    .color(if needed > 0 { ink } else { p.muted })
                    .min_w(0.0)
                    .shrink()
                    .truncate_fade(),
            )
            .child(spacer())
    };
    button.children((live > 0).then(|| {
        let count = if compact || crate::view::sidebar::effective_w(s) < 188.0 {
            if needed > 0 { needed.to_string() } else { live.to_string() }
        } else if needed > 0 {
            format!("{needed} waiting")
        } else {
            format!("{live} live")
        };
        row().center_y().h(19.0).px(6.0).radius(2.0).fill(ink.alpha(0.10)).child(text(count).font(TELEMETRY).color(ink))
    }))
}

/// The Activity command's keys, as the user has bound them.
fn keys(s: &App) -> Vec<String> {
    let chord = match crate::keymap::overrides::command(COMMAND) {
        Some(binding) => binding.chords().first().copied(),
        None => s.kernel.commands.get(COMMAND).and_then(|entry| entry.chord()),
    };
    chord.map(crate::keymap::caps).unwrap_or_default()
}

fn item_row(s: &App, p: &Pal, item: &Item<'_>, selected: bool) -> El {
    let activity = item.activity;
    let id = item.id.to_owned();
    let title = item.info.map(|info| crate::tabs::tab_title(&info.title)).unwrap_or_else(|| "Session".into());
    let context = item.info.map_or("Loading project", |info| super::context(s, info));
    let project = item.info.and_then(|info| s.project_for_session(info));
    let summary = item.info.filter(|_| activity == Activity::Completed).and_then(|info| super::summary(s, info));
    let time = if activity.live() {
        activity.elapsed(s)
    } else {
        Some(crate::shell::navigation::row::short_age(s.now_minute_ms(), item.time))
    };
    let needs = matches!(activity, Activity::NeedsYou { .. });
    let detail = summary.map_or_else(|| activity.label().to_owned(), |summary| summary.text.clone());
    let label = format!("{context} · {title} · {detail}");
    let tint = if needs { session_view::palette::over(p.bg_base, p.warning, 0.07) } else { Color::TRANSPARENT };
    let base = row()
        .key(format!("activity-{id}"))
        .role("option")
        .label(label.clone())
        .help(label)
        .focus_selected(selected)
        .w_full()
        .gap(14.0)
        .px(16.0)
        .py(if activity.live() { 9.0 } else { 7.0 })
        .fill(if selected { p.layer2 } else { tint })
        .hover(p.hover)
        .press(p.pressed)
        .preserve_focus_on_press(true)
        .on_press({
            let id = id.clone();
            move |s: &mut App, tx: &mut Tx| open(s, &id, tx)
        })
        .children(needs.then(|| el().key("edge").absolute(0.0, 0.0).w(2.0).h_full().fill(p.warning).a11y_hidden()))
        .child(el().size(16.0, 16.0).a11y_hidden().child(crate::icons::badge_at(s, p, project, context, 16.0)));
    // A request stands as tall as it reads, so its row hangs from its first line.
    let base = if needs { base.items_start() } else { base.center_y() };
    let clock = time.map(|time| row().w(40.0).child(spacer()).child(text(time).font(CLOCK).color(p.faint)));
    if !activity.live() {
        let viewed = item.info.is_some_and(|info| !info.unread());
        let ink = if viewed && activity == Activity::Completed { p.faint } else { activity.ink(p) };
        let result = match activity {
            Activity::Completed => format!("✓ {}", summary.map_or("Done", |summary| summary.text.as_str())),
            _ => activity.title().to_uppercase(),
        };
        return base
            .child(text(context.to_owned()).font(STEP).color(p.muted).w(116.0).truncate_fade())
            .child(
                text(title)
                    .font(SMALL)
                    .color(if viewed { p.muted } else { p.text })
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .truncate_fade(),
            )
            .child(text(result).font(STEP).color(ink).shrink().min_w(0.0).truncate_fade())
            .children(clock);
    }
    let words = col()
        .min_w(0.0)
        .grow(1.0)
        .shrink()
        .gap(3.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(text(context.to_owned()).font(STEP).color(p.muted).shrink().min_w(0.0).truncate_fade())
                .child(text(title).font(UI_MED).color(p.text).grow(1.0).shrink().min_w(0.0).truncate_fade()),
        )
        .child(text(detail).font(STEP).color(if needs { p.warning } else { p.muted }).w_full().truncate_fade())
        .children(needs.then(|| request::of(s, item.id)).flatten().map(|ask| request::view(s, p, item.id, &ask, selected)));
    let trace = (!needs)
        .then(|| super::trace(s, crate::servers::runtime::active(s), item.id).and_then(|trace| super::trace_view(p, &trace, true)))
        .flatten();
    base.child(words).children(trace).children(clock)
}

/// The header's gauge: a segment per live run, the waiting ones first in the warning ink.
fn gauge(p: &Pal, waiting: usize, working: usize) -> El {
    let cells = (0..waiting).map(|_| p.warning).chain((0..working).map(|_| p.signal)).take(GAUGE);
    row().key("activity-gauge").gap(2.0).center_y().a11y_hidden().children(cells.map(|ink| el().size(10.0, 8.0).fill(ink)))
}

fn heading(p: &Pal, group: Group, count: usize) -> El {
    let (title, ink, count) = match group {
        Group::Attention => ("NEEDS YOU", p.warning, format!("{count:02}")),
        Group::Working => ("WORKING", p.signal, format!("{count:02}")),
        Group::Recent => ("RECENT", p.faint, "24H".to_owned()),
    };
    row()
        .px(16.0)
        .pt(14.0)
        .pb(6.0)
        .gap(10.0)
        .child(text(title).font(CAPTION).color(ink))
        .child(text(count).font(CAPTION).color(p.faint))
}

fn footer(s: &App, p: &Pal, selected: Option<&Item<'_>>) -> El {
    let hint = |key: &str, word: &'static str| {
        row().gap(6.0).center_y().child(text(key.to_owned()).font(CAPTION).color(p.text)).child(text(word).font(CAPTION).color(p.faint))
    };
    row()
        .key("activity-keys")
        .w_full()
        .h(FOOTER_H)
        .px(16.0)
        .gap(18.0)
        .center_y()
        .a11y_hidden()
        .child(hint("↑↓", "MOVE"))
        .children(
            selected
                .filter(|item| item.group == Group::Attention)
                .and_then(|item| request::of(s, item.id))
                .into_iter()
                .flat_map(|ask| ask.keys())
                .map(|(key, word)| hint(&key, word)),
        )
        .child(hint("⏎", "OPEN"))
        .child(hint("ESC", "BACK TO WORK"))
        .child(spacer())
        .child(text(keys(s).concat()).font(CAPTION).color(p.faint))
}

pub(super) fn view(s: &App, cx: &mut Cx<App>) -> Vec<El> {
    let Center::Open { selected, .. } = s.kernel.slots.get(&CENTER) else { return vec![] };
    let p = &crate::palette::pal(s.dark(cx));
    let items = entries(s);
    let count = |group| items.iter().filter(|i| i.group == group).count();
    let (waiting, working) = (count(Group::Attention), count(Group::Working));
    let selected = index(&items, selected);
    let mut list = col().w_full().pb(6.0).role("listbox").label_static("Agent activity");
    if items.is_empty() {
        list = list.child(
            col()
                .w_full()
                .py(30.0)
                .gap(5.0)
                .center()
                .child(icon(&SIGNAL, 21.0).color(p.icon_faint))
                .child(text("No recent activity").font(UI_MED).color(p.text))
                .child(text("Runs from all projects and tasks appear here.").font(SMALL).color(p.muted)),
        );
    }
    for (idx, item) in items.iter().enumerate() {
        if idx == 0 || items[idx - 1].group != item.group {
            list = list.child(heading(p, item.group, count(item.group)));
        }
        list = list.child(item_row(s, p, item, idx == selected));
    }
    let window = rune::memo::layout_with("window", |r| (r[2], r[3])).unwrap_or((1280.0, 800.0));
    let width = (window.0 - 48.0).clamp(300.0, 720.0);
    let top = (window.1 * 0.11).clamp(24.0, 96.0);
    let viewport = col()
        .w_full()
        .max_h((window.1 - top - HEADER_H - FOOTER_H - 48.0).clamp(96.0, 560.0))
        .shrink()
        .min_h(0.0);
    let live = waiting + working;
    let header = row()
        .key("activity-header-bar")
        .w_full()
        .h(HEADER_H)
        .px(16.0)
        .gap(14.0)
        .center_y()
        .shape(opencode_ui::chassis::chamfered_ring([width, HEADER_H], p.bg_base, p.border))
        .child(text("ACTIVITY").font(CAPTION).color(p.text))
        .children((live > 0).then(|| gauge(p, waiting, working)))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(text(format!("{live} LIVE")).font(STEP).color(if live > 0 { p.text } else { p.faint }))
                .children((waiting > 0).then(|| text(format!("· {waiting} WAITING")).font(STEP).color(p.warning))),
        );
    // The body carries the outline on from the header: its sides and its bottom.
    let body = col().w_full().px(1.0).pb(1.0).fill(p.border).child(
        col()
            .w_full()
            .fill(p.bg_base)
            .child(el().h(1.0).w_full().fill(p.border_muted))
            .child(session_view::scroller::scroller(LIST).build::<App>(p, viewport, list))
            .child(el().h(1.0).w_full().fill(p.border_muted))
            .child(footer(s, p, items.get(selected))),
    );
    let panel = col()
        .key(PANEL)
        .role("dialog")
        .label_static("Activity")
        .focusable(true)
        .absolute((window.0 - width) / 2.0, top)
        .w(width)
        .on_key(key)
        .on_press(|_: &mut App| {})
        // The mouse's Back closes it, wherever the pointer is.
        .on_any_press(|s: &mut App, button, _, tx| match button {
            rune::PointerButton::Back => close(s, tx),
            _ => tx.live_only(),
        })
        .child(header)
        .child(body);
    let dismiss = el()
        .key("activity-dismiss")
        .a11y_hidden()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(p.scrim)
        .preserve_focus_on_press(true)
        .on_press(close);
    vec![dismiss, panel]
}

// Activity open over the fixture, whose runs include two waiting for you (`--scene activity`).
#[cfg(not(target_arch = "wasm32"))]
rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("activity", |s| {
        crate::open_scene(s);
        let selected = entries(s).first().map(|item| item.id.to_owned());
        s.kernel.slots.get_mut(&CENTER).step(Event::Open { selected, restore: None });
        s.on_overlay_opened(OVERLAY, None);
    }),
]);
