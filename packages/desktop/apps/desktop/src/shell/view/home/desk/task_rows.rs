//! Tasks: the sessions you ran outside a project, by what each came back with.

use super::*;

/// How many tasks show before "All tasks", and after it.
const LATEST: usize = 6;
const ALL: usize = 100;

/// Every task, newest first.
pub(super) fn all(s: &App) -> Vec<&SessionInfo> {
    let server = crate::servers::runtime::active(s);
    let mut tasks: Vec<&SessionInfo> = s.home_roots(None)
        .filter(|info| info.is_projectless() || opencode_kit::path::is_scratch(&info.directory))
        .filter(|info| !is_automation(&info.title) && !crate::session_menu::preferences::hidden(server, &info.id))
        .collect();
    tasks.sort_by_key(|info| std::cmp::Reverse(s.recent_page.active_ms(info)));
    tasks
}

/// How many of them the page lists.
pub(super) fn limit(s: &App) -> usize {
    match s.kernel.slots.get(&DESK).listed {
        Listed::Latest => LATEST,
        Listed::All => ALL,
    }
}

pub(super) fn view(s: &App, p: &Pal, tier: Tier, snap: &list::HomeStatusSnap<'_>) -> El {
    let tasks = all(s);
    let limit = limit(s);
    let listed = s.kernel.slots.get(&DESK).listed;
    let more = (tasks.len() > LATEST).then(|| {
        let label = if listed == Listed::All { "Latest tasks" } else { "All tasks" };
        quiet_button(p, "desk-all-tasks", label).on_press(|s: &mut App, tx: &mut Tx| {
            let desk = s.kernel.slots.get_mut(&DESK);
            desk.listed = if desk.listed == Listed::All { Listed::Latest } else { Listed::All };
            tx.instant();
        })
    });
    let body = match list_state(s, p, tier, false) {
        Some(state) => state,
        None if tasks.is_empty() => {
            col().key("desk-no-tasks").w_full().pt(16.0).gap(3.0).border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
                .child(text("No tasks yet").font(TITLE).color(p.text))
                .child(text("Ask for something above. It gets a folder of its own, outside your projects.").font(SAID).color(p.muted).wrap())
        }
        None => col().key("desk-tasks").role("list").w_full()
            .children(tasks.into_iter().take(limit).map(|info| task(s, p, info, kind(snap, info)))),
    };
    col().w_full().child(heading(p, "Tasks", more)).child(body)
}

fn task(s: &App, p: &Pal, info: &SessionInfo, kind: Kind) -> El {
    let activity = activity(s, info, kind);
    let facts = &s.kernel.slots.get(&DESK).facts;
    let said = match kind {
        Kind::Waiting | Kind::Working => Some(activity.label().to_owned()),
        Kind::Failed => Some("Stopped with an error".to_owned()),
        Kind::New | Kind::Seen => facts.said(&info.id).map(str::to_owned)
            .or_else(|| crate::shell::activity::summary(s, info).map(|summary| summary.text.clone())),
    };
    let title = crate::tabs::tab_title(&info.title).to_string();
    let fresh = matches!(kind, Kind::New | Kind::Failed | Kind::Waiting);
    let id = info.id.to_string();
    let words = col().key("words").grow(1.0).shrink().min_w(0.0).gap(3.0)
        .child(row().w_full().gap(9.0).center_y()
            .child(text(title.clone()).font(if fresh { TITLE_NEW } else { TITLE }).color(p.text).shrink().min_w(0.0).truncate_fade())
            .children(matches!(kind, Kind::Waiting | Kind::Working | Kind::Failed).then(|| activity.dot(p)).flatten()))
        .children(said.map(|said| {
            text(said).font(SAID).color(if kind == Kind::Waiting { p.warning } else { p.muted }).w_full().truncate_fade()
        }));
    let file = facts.file(&info.id).filter(|_| kind != Kind::Working).map(|name| {
        let (id, path) = (id.clone(), name.to_owned());
        row().key(format!("desk-file-{id}")).role("button").label(format!("Open {name}")).help(format!("Open {name}"))
            .h(32.0).px(12.0).gap(8.0).max_w(220.0).center_y().fill(p.layer2).focus_inset(p).hover(p.hover).press(p.pressed)
            .child(icon(&FILE, 16.0).color(p.icon_muted))
            .child(text(name.to_owned()).font(WORD).color(p.text).shrink().min_w(0.0).truncate_fade())
            .on_press(move |s: &mut App, tx: &mut Tx| {
                s.open(&id, tx);
                s.open_workspace_file_for_session(&id, &path, false, None, false, tx);
            })
    });
    let press_id = id.clone();
    let line = row().key(format!("desk-task-{id}")).role("button").label(title).w_full()
        .py(13.0).gap(16.0).center_y().focus_inset(p).hover(p.hover.alpha(p.hover.a * 0.6)).press(p.pressed)
        .child(words)
        .children(file)
        .child(row().w(44.0).child(spacer()).child(text(age(s, info, activity)).font(opencode_ui::style::TELEMETRY).color(p.faint)))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            press(s, &press_id, kind, tx)
        });
    let target = crate::session_menu::Target::on(crate::servers::runtime::active(s), &id, crate::session_menu::Spot::Row);
    col().key(format!("desk-task-row-{id}")).role("listitem").w_full().border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .child(crate::session_menu::on_home(line, target))
        .children((kind == Kind::Waiting).then(|| request(s, p, &id)).flatten().map(|ask| ask.pb(16.0)))
}

static FILE: Icon = Icon {
    name: "desk-file",
    view: 16.0,
    body: r#"<path d="M3.5 2h6l3 3v9h-9ZM9.5 2v3h3M5.8 8.5h4.4M5.8 11h4.4" fill="none" stroke="currentColor" stroke-width="1.2"/>"#,
};
