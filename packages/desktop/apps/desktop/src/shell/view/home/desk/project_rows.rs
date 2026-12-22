//! Projects: each one's checkout and what its sessions are doing. They keep one order, by name,
//! so a project is always where you last saw it.

use super::*;

const NAME: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0);
const TILE: f32 = 60.0;
/// The most sessions a project lists, though every one waiting for you shows.
const LINES: usize = 3;

/// The projects in the order Home keeps them.
pub(super) fn fixed(s: &App) -> Vec<&model::Project> {
    let mut projects = s.used_projects();
    projects.sort_by_cached_key(|project| by_name(project));
    projects
}

fn by_name(project: &model::Project) -> (String, String) {
    (project.name.to_lowercase(), project.directory.clone())
}

struct Line<'a> {
    info: &'a SessionInfo,
    kind: Kind,
}

struct Row<'a> {
    project: &'a model::Project,
    lines: Vec<Line<'a>>,
    /// Active sessions past the ones listed.
    more: usize,
}

impl<'a> Row<'a> {
    fn new(project: &'a model::Project) -> Self {
        Self { project, lines: Vec::new(), more: 0 }
    }
}

/// Each project with what to say about it: whatever needs you, is new or is running, or failing
/// those the session you were last in. A project you haven't opened here shows only while one of
/// its agents runs or waits for you, so none does either out of sight.
fn rows<'a>(s: &'a App, snap: &list::HomeStatusSnap<'_>) -> Vec<Row<'a>> {
    let server = crate::servers::runtime::active(s);
    let mut rows: Vec<Row<'_>> = fixed(s).into_iter().map(Row::new).collect();
    let yours = rows.len();
    rows.extend(s.other_projects().into_iter().map(Row::new));
    let at: rustc_hash::FxHashMap<&str, usize> = rows.iter().enumerate().map(|(at, row)| (row.project.id.as_str(), at)).collect();
    for info in s.home_roots(None) {
        if is_automation(&info.title) || crate::session_menu::preferences::hidden(server, &info.id) {
            continue;
        }
        let Some(&at) = s.project_for_session(info).and_then(|project| at.get(project.id.as_str())) else { continue };
        rows[at].lines.push(Line { info, kind: kind(snap, info) });
    }
    let mut at = 0..;
    rows.retain(|row| {
        at.next().is_some_and(|at| at < yours) || row.lines.iter().any(|line| matches!(line.kind, Kind::Waiting | Kind::Working))
    });
    rows.sort_by_cached_key(|row| by_name(row.project));
    for Row { lines, more, .. } in &mut rows {
        lines.sort_by_key(|line| (line.kind, std::cmp::Reverse(s.recent_page.active_ms(line.info))));
        let waiting = lines.iter().take_while(|line| line.kind == Kind::Waiting).count();
        let active = lines.iter().take_while(|line| line.kind != Kind::Seen).count();
        let shown = active.min(LINES).max(waiting);
        *more = active - shown;
        lines.truncate(shown.max(1));
    }
    rows
}

/// The first run waiting for you, down the page.
pub(super) fn first_waiting(s: &App) -> Option<String> {
    let snap = list::HomeStatusSnap::of(s);
    let task = task_rows::all(s).into_iter().take(task_rows::limit(s)).find(|info| kind(&snap, info) == Kind::Waiting);
    rows(s, &snap).iter().flat_map(|row| &row.lines).find(|line| line.kind == Kind::Waiting).map(|line| line.info)
        .or(task)
        .map(|info| info.id.to_string())
}

/// Whether no project has a row.
pub(super) fn none(s: &App) -> bool {
    rows(s, &list::HomeStatusSnap::of(s)).is_empty()
}

pub(super) fn add(s: &mut App, tx: &mut Tx) {
    let key = crate::servers::runtime::active(s).clone();
    servers::choose_project(s, &key, tx);
}

pub(super) fn view(s: &App, p: &Pal, snap: &list::HomeStatusSnap<'_>, behind: Color, width: f32) -> El {
    let add_key = quiet_button(p, "desk-add-project", t!("home.project.add")).on_press(add);
    let body = if servers::grouped(s) {
        servers::groups(s, p, false, width)
    } else {
        let rows = rows(s, snap);
        if rows.is_empty() {
            col().key("desk-no-projects").w_full().pt(16.0).border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
                .child(text("Add a folder to keep its sessions, files and Git together.").font(SAID).color(p.muted).wrap())
        } else {
            col().key("desk-projects").role("list").w_full()
                .children(rows.iter().map(|row| project_row(s, p, row, behind)))
        }
    };
    col().w_full().child(heading(p, t!("home.projects"), Some(add_key))).child(body)
}

fn project_row(s: &App, p: &Pal, listed: &Row<'_>, behind: Color) -> El {
    let Row { project, lines, more } = listed;
    let project = *project;
    let server = crate::servers::runtime::active(s).clone();
    let dir = project.directory.clone();
    let open = move |s: &mut App, tx: &mut Tx| {
        tx.instant();
        crate::projects::home::toggle(s, &server, &dir);
    };
    let tile = el().key("tile").role("button").label(format!("{} sessions", project.name)).help("Show all of its sessions")
        .size(TILE, TILE).focus_inset(p)
        .child(crate::icons::tile(s, p, project, TILE))
        .child(opencode_ui::chassis::chamfer(behind, None, 0.0))
        .on_press(open.clone());
    let branches = &s.sidebar_inbox.branches;
    let server = crate::servers::runtime::active(s);
    let branch = branches.get(server, &project.directory)
        .or_else(|| branches.is_detached(server, &project.directory).then_some("Detached HEAD"));
    let new_dir = project.directory.clone();
    let name = row().w_full().h(26.0).gap(10.0).center_y()
        .child(row().key("name").role("button").label(project.name.clone()).tab_index(-1).focus_inset(p).shrink().min_w(0.0)
            .child(text(project.name.clone()).font(NAME).color(p.text).truncate_fade())
            .on_press(open.clone()))
        .children(branch.map(|branch| text(branch.to_owned()).font(opencode_ui::style::TELEMETRY).color(p.faint).shrink().min_w(0.0).truncate_fade()))
        .child(spacer())
        .child(session_view::style::hover_reveal(
            projects::icon_button(p, &format!("desk-new-{}", project.id), t!("command.session.new"), &ic::PLUS, false)
                .help(format!("New session in {}", project.name))
                .on_press(move |s: &mut App, tx: &mut Tx| s.new_session_in(&new_dir, tx)),
        ));
    let more = (*more > 0).then(|| {
        row().key("more").role("button").label(format!("{more} more in {}", project.name)).h(26.0).pl(17.0).center_y().self_start()
            .focus_inset(p).hover_group_focus()
            .child(text(format!("{more} more")).font(WORD).color(p.faint).group_color(p.text))
            .on_press(open)
    });
    let (menu_server, menu_id, menu_dir) = (server.clone(), project.id.clone(), project.directory.clone());
    row().key(projects::menu_key(server, &project.id, &project.directory)).role("listitem")
        .w_full().gap(18.0).py(16.0).items_start().hover_group()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .on_secondary_press(move |s: &mut App, _: rune::PointerPress, tx: &mut Tx| {
            projects::open_menu(s, &menu_server, &menu_id, &menu_dir, tx);
        })
        .child(tile)
        .child(col().grow(1.0).shrink().min_w(0.0).gap(2.0)
            .child(name)
            .children(lines.iter().map(|line| session(s, p, project, line)))
            .children(more)
            .children(lines.is_empty().then(|| text("No sessions yet").font(WORD).color(p.faint).h(26.0))))
}

/// A label carried on after a title.
fn lower_first(label: &str) -> String {
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |first| first.to_lowercase().chain(chars).collect())
}

fn session(s: &App, p: &Pal, project: &model::Project, line: &Line<'_>) -> El {
    let Line { info, kind } = *line;
    let activity = activity(s, info, kind);
    let title = crate::tabs::tab_title(&info.title).to_string();
    let said = match kind {
        // Its request says what for.
        Kind::Waiting => "needs you".to_owned(),
        Kind::Working => lower_first(activity.label()),
        Kind::Failed => "failed".to_owned(),
        Kind::New => crate::shell::activity::summary(s, info).map_or_else(|| "finished".to_owned(), |summary| summary.text.clone()),
        // Files count against the checkout they're in, so a session in a worktree says nothing.
        Kind::Seen => match s.kernel.slots.get(&DESK).facts.uncommitted(&project.directory) {
            Some(1) if info.directory.as_str() == project.directory => "1 file not committed".to_owned(),
            Some(files @ 2..) if info.directory.as_str() == project.directory => format!("{files} files not committed"),
            _ => "you left off here".to_owned(),
        },
    };
    let label = format!("{title}, {said}");
    let said = text(said).font(WORD).color(if kind == Kind::Waiting { p.warning } else { p.muted });
    // Only a run's own words are long enough to give way to its title.
    let said = if matches!(kind, Kind::New | Kind::Working) { said.max_w(150.0).shrink().min_w(56.0).truncate_fade() } else { said };
    let bold = matches!(kind, Kind::Waiting | Kind::Failed | Kind::New);
    let dot = match kind {
        Kind::New => el().size(7.0, 7.0).radius(1.0).fill(p.text).a11y_hidden(),
        _ => activity.dot(p).unwrap_or_else(|| el().size(7.0, 7.0).radius(1.0).fill(p.icon_faint).a11y_hidden()),
    };
    let id = info.id.to_string();
    let press_id = id.clone();
    let line = row().key(format!("desk-session-{id}")).role("button").label(label).w_full()
        .h(26.0).gap(10.0).center_y().focus_inset(p).hover_group_focus()
        .child(dot)
        .child(row().grow(1.0).shrink().min_w(0.0).gap(8.0).center_y()
            .child(text(title).font(if bold { WORD_NEW } else { WORD }).color(if kind == Kind::Working { p.muted } else { p.text }).group_color(p.text).shrink().min_w(0.0).truncate_fade())
            .child(said))
        .child(text(age(s, info, activity)).font(opencode_ui::style::TELEMETRY).color(p.faint))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            press(s, &press_id, kind, tx)
        });
    let target = crate::session_menu::Target::on(crate::servers::runtime::active(s), &id, crate::session_menu::Spot::Row);
    col().key(format!("desk-session-row-{id}")).w_full()
        .child(crate::session_menu::on_home(line, target))
        .children((kind == Kind::Waiting).then(|| request(s, p, &id)).flatten().map(|ask| ask.pl(17.0).pb(8.0)))
}
