//! Global within the selected service, independent of project and tab visibility.
use super::{Activity, for_row, outcome};
use crate::App;
use crate::palette::{Elevate, Pal};
use crate::shell::navigation::model::Status;
use crate::view::UI_MED;
use opencode_ui::style::{CAPTION, TELEMETRY};
use opencode_kernel::{AppOverlays, Slot};
use opencode_kit::model::SessionInfo;
use opencode_ui::focus::FocusExt;
use rune::{Align, Color, Cx, El, Icon, Key, KeyEvent, Side, TextStyle, Tracked, Tx, col, el, icon, row, spacer, text};
use rustc_hash::FxHashSet;

pub(super) const COMMAND: &str = "cyberdeck.activity";
pub(super) const OVERLAY: &str = "overlay.cyberdeck.activity";
pub(super) static CENTER: Slot<Center> = Slot::new();
const LIST: &str = "deck-activity-scroll";
const PANEL: &str = "deck-activity-center";
const RECENT: usize = 8;
const DAY: i64 = 86_400_000;
const SMALL: TextStyle = TextStyle::new(11.5, 460.0).lh(16.0);
const CLOCK: TextStyle = TextStyle::new(11.0, 480.0).mono().lh(16.0);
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
    },
}

enum Event {
    Open { selected: Option<String>, restore: Option<String> },
    Select(String),
    Close,
}

impl Center {
    fn step(&mut self, event: Event) -> Option<String> {
        match event {
            Event::Open { selected, restore } => *self = Self::Open { selected, restore },
            Event::Select(id) => {
                if let Self::Open { selected, .. } = self {
                    *selected = Some(id);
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

fn open(s: &mut App, id: &str, tx: &mut Tx) {
    dismiss(s, tx);
    s.open(id, tx);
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
    let Center::Open { selected, .. } = s.kernel.slots.untracked(&CENTER) else { return false };
    if ev.key == Key::Escape {
        close(s, tx);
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
    let chord = match crate::keymap::overrides::command(COMMAND) {
        Some(binding) => binding.chords().first().copied(),
        None => s.kernel.commands.get(COMMAND).and_then(|entry| entry.chord()),
    };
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
        .help_keys(chord.map(crate::keymap::caps).unwrap_or_default())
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
            live.to_string()
        } else if needed > 0 && crate::view::sidebar::effective_w(s) >= 226.0 {
            format!("{live} live · {needed} waiting")
        } else {
            format!("{live} live")
        };
        row().center_y().h(19.0).px(6.0).radius(2.0).fill(ink.alpha(0.10)).child(text(count).font(TELEMETRY).color(ink))
    }))
}

fn item_row(s: &App, p: &Pal, item: &Item<'_>, selected: bool) -> El {
    let activity = item.activity;
    let id = item.id.to_owned();
    let id_for_trace = item.id;
    let title = item.info.map(|info| crate::tabs::tab_title(&info.title)).unwrap_or_else(|| "Session".into());
    let context = item.info.map_or("Loading project", |info| super::context(s, info));
    let summary = item.info.filter(|_| activity == Activity::Completed).and_then(|info| super::summary(s, info));
    let detail = summary.map_or_else(|| activity.label(), |summary| summary.text.as_str());
    let time = if activity.live() {
        activity.elapsed(s)
    } else {
        Some(crate::shell::navigation::row::short_age(s.now_minute_ms(), item.time))
    };
    let viewed = activity == Activity::Completed && item.info.is_some_and(|info| !info.unread());
    let ink = if viewed { p.faint } else { activity.ink(p) };
    let dot = if viewed {
        icon(&rune_theme_opencode::icons::CHECK, 12.0).color(ink)
    } else {
        activity.dot(p).unwrap_or_else(el)
    };
    let label = format!("{context} · {title} · {detail}");
    row()
        .key(format!("activity-{id}"))
        .role("option")
        .label(label.clone())
        .help(label)
        .focus_selected(selected)
        .w_full()
        .gap(7.0)
        .px(9.0)
        .py(7.0)
        .radius(3.0)
        .items_start()
        .fill(if selected { p.layer2 } else { Color::TRANSPARENT })
        .hover(p.hover)
        .press(p.pressed)
        .preserve_focus_on_press(true)
        .on_press(move |s: &mut App, tx: &mut Tx| open(s, &id, tx))
        .child(el().size(13.0, 16.0).center().child(dot))
        .child(
            col()
                .min_w(0.0)
                .grow(1.0)
                .shrink()
                .gap(1.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            text(context.to_owned())
                                .font(SMALL)
                                .color(p.muted)
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .truncate_fade(),
                        )
                        .children(time.map(|time| text(time).font(CLOCK).color(p.faint))),
                )
                .child(text(title).font(UI_MED).color(p.text).truncate_fade())
                .children((activity != Activity::Completed || summary.is_some()).then(|| {
                    let trace = super::trace(s, crate::servers::runtime::active(s), &id_for_trace)
                        .and_then(|trace| super::trace_view(p, &trace, activity.live()));
                    row().w_full().center_y().gap(8.0)
                        .child(text(detail.to_owned())
                            .font(SMALL)
                            .color(if summary.is_some() { p.muted } else { ink })
                            .grow(1.0).shrink().min_w(0.0)
                            .truncate_fade())
                        .children(trace)
                })),
        )
}

pub(super) fn view(s: &App, cx: &mut Cx<App>) -> Vec<El> {
    let Center::Open { selected, .. } = s.kernel.slots.get(&CENTER) else { return vec![] };
    let p = &crate::palette::pal(s.dark(cx));
    let items = entries(s);
    let live = items.iter().filter(|i| i.activity.live()).count();
    let selected = index(&items, selected);
    let mut list = col().w_full().gap(2.0).role("listbox").label_static("Agent activity");
    if items.is_empty() {
        list = list.child(
            col()
                .w_full()
                .py(26.0)
                .gap(5.0)
                .center()
                .child(icon(&SIGNAL, 21.0).color(p.icon_faint))
                .child(text("No recent activity").font(UI_MED).color(p.text))
                .child(text("Runs from all projects and tasks appear here.").font(SMALL).color(p.muted)),
        );
    }
    for (idx, item) in items.iter().enumerate() {
        if idx == 0 || items[idx - 1].group != item.group {
            let (heading, ink) = match item.group {
                Group::Attention => ("NEEDS YOU", p.warning),
                Group::Working => ("WORKING", p.signal),
                Group::Recent => ("RECENT", p.faint),
            };
            list = list.child(text(heading).font(CAPTION).color(ink).px(10.0).pt(9.0).pb(3.0));
        }
        list = list.child(item_row(s, p, item, idx == selected));
    }
    let window = rune::memo::layout_with("window", |r| (r[2], r[3])).unwrap_or((420.0, 720.0));
    let viewport = col().w_full().max_h((window.1 - 150.0).clamp(96.0, 480.0)).shrink().min_h(0.0);
    let footer = s.shows_sidebar() && *s.sidebar_open;
    let (anchor, side) = if footer { ("activity-footer", Side::Top) } else { ("activity-header", Side::Bottom) };
    let panel = col()
        .key(PANEL)
        .role("group")
        .label_static("Activity")
        .focusable(true)
        .anchored(anchor, side, Align::Start, 6.0)
        .w((window.0 - 24.0).clamp(220.0, 348.0))
        .padding(6.0)
        .radius(4.0)
        .fill(p.bg_base)
        .border(1.0, p.border_muted)
        .elevate(p.floating)
        .on_key(key)
        .on_press(|_: &mut App| {})
        .child(
            row()
                .w_full()
                .center_y()
                .px(10.0)
                .h(36.0)
                .child(text("ACTIVITY").font(CAPTION).color(p.text))
                .child(spacer())
                .child(text(format!("{live} live")).font(TELEMETRY).color(if live > 0 { p.signal } else { p.faint })),
        )
        .child(el().h(1.0).w_full().fill(p.border_muted))
        .child(session_view::scroller::scroller(LIST).build::<App>(p, viewport, list));
    let dismiss = el()
        .key("activity-dismiss")
        .a11y_hidden()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .preserve_focus_on_press(true)
        .on_press(close);
    vec![dismiss, panel]
}
