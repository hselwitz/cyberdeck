//! Workstation navigation. Actions delegate to the same handlers as the menus.
use super::*;
use opencode_i18n::t;

use opencode_ui::style::{CAPTION, TELEMETRY};

// The angled return from the Cyberdeck app icon.
pub(crate) fn return_bar(p: &Pal) -> El {
    icon(&opencode_ui::brand::RETURN_KEY, 16.0).color(p.signal).a11y_hidden()
}

static HOME: Icon = Icon {
    name: "deck-home",
    view: 16.0,
    body: r#"<path d="M2 7 8 2l6 5v6a1 1 0 0 1-1 1h-3V9H6v5H3a1 1 0 0 1-1-1Z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#,
};

/// A task: a folder of its own, outside every project.
pub(crate) static TASK: Icon = Icon {
    name: "deck-task",
    view: 18.0,
    body: r#"<rect x="2" y="2" width="14" height="14" rx="3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-dasharray="3 2.2"/>"#,
};

/// The app's name in Home's title bar, which goes back to where you were.
pub(super) fn name_key(p: &Pal) -> El {
    row().key("nav-home").role("button").label_static(t!("home.title")).help(t!("home.title"))
        .h(29.0).px(7.0).gap(9.0).center_y().radius(3.0).focus_inset(p).hover(p.hover).press(p.pressed)
        .child(opencode_ui::brand::mark(p, 15.0))
        .child(text("Cyberdeck").font(TextStyle::new(14.0, 600.0).lh(20.0)).color(p.text))
        .on_press(|s: &mut App, tx: &mut Tx| { s.toggle_home(tx); })
}

/// Home, and from it back to where you were.
pub(super) fn home_key(p: &Pal, shown: bool) -> El {
    tool(p, "nav-home", &HOME, t!("home.title"), shown)
        .on_press(|s: &mut App, tx: &mut Tx| { s.toggle_home(tx); })
}

fn automations_key(s: &App, p: &Pal) -> El {
    tool(p, "nav-automations", &crate::automations::CLOCK, t!("automations.title"), *s.route == Route::Automations)
        .on_press(|s: &mut App, tx: &mut Tx| crate::automations::toggle(s, tx))
}

fn settings_key(s: &App, p: &Pal) -> El {
    tool(p, "deck-settings", &ic::SETTINGS_GEAR, t!("sidebar.settings"), s.settings_open())
        .on_press(|s: &mut App, _: &mut Tx| s.open_settings())
}

fn tool(p: &Pal, key: &'static str, glyph: &'static Icon, label: &'static str, active: bool) -> El {
    el().key(key).role("button").label_static(label).help(label)
        .size(29.0, 29.0).radius(3.0).center().focus_inset(p)
        .hover_group_focus().hover(p.hover).press(p.pressed)
        .child(icon(glyph, 16.0).color(if active { p.action } else { p.icon_muted }).group_color(p.text))
}

fn action(p: &Pal, key: &str, glyph: &'static Icon, label: &str) -> El {
    row().key(key).role("button").label(label).focus_inset(p)
        .center_y().gap(9.0).px(9.0).h(30.0).radius(3.0)
        .hover_group_focus().hover(p.hover).press(p.pressed)
        .child(icon(glyph, 15.0).color(p.icon_muted).group_color(p.action))
        .child(text(label.to_owned()).font(UI).color(p.muted).group_color(p.text).truncate_fade())
}

pub(super) fn context(s: &App, p: &Pal) -> El {
    let dir = s.workspace_id().and_then(|id| s.workspace_directory(id)).filter(|d| !d.is_empty());
    let shared = chrome().workspace_header();
    if shared && (s.home_shown() || s.settings_open() || matches!(*s.route, Route::Automations)) {
        // Home's own key already names it.
        let label = match () {
            _ if s.settings_open() => Some(t!("sidebar.settings")),
            _ if s.home_shown() => None,
            _ => Some(t!("automations.title")),
        };
        let bar = row().w_full().center_y().gap(8.0)
            .children(label.map(|_| return_bar(p)))
            .children(label.map(|label| text(label).font(UI_MED).color(p.text)))
            .child(spacer());
        if s.home_shown() {
            let keys = crate::keymap::Bind::SessionSearch.keycaps();
            return bar
                .child(row().key("nav-search").role("button").label_static(t!("command.session.search")).help_keys(keys.clone())
                    .h(26.0).px(10.0).gap(8.0).center_y().radius(3.0).border(1.0, p.border_muted).focus_inset(p).hover(p.hover).press(p.pressed)
                    .child(icon(&ic::MAGNIFYING_GLASS, 14.0).color(p.icon_muted))
                    .child(text(t!("command.session.search")).font(UI_SMALL).color(p.muted))
                    .child(text(keys.concat()).font(TELEMETRY).color(p.faint).a11y_hidden())
                    .on_press(App::open_session_search))
                .child(automations_key(s, p))
                .child(settings_key(s, p));
        }
        return bar
            .child(tool(p, "deck-switch-project", &ic::FOLDER, "Open project", false)
                .help_keys(crate::keymap::Bind::SelectProject.keycaps())
                .on_press(|s: &mut App, _: &mut Tx| s.open_project_switcher()));
    }
    let project = dir.and_then(|path| crate::shell::navigation::scope::project(s, path));
    let name = match dir {
        Some(path) if opencode_kit::path::is_scratch(path) => "Task",
        Some(path) => project.map(|project| project.name.as_str()).filter(|name| !name.is_empty())
            .unwrap_or_else(|| opencode_kit::path::basename(path)),
        None => "Open project",
    };
    let font = TextStyle::new(14.0, 600.0).lh(20.0);
    let switch = row().key("deck-context").role("button").label(name)
        .help(match dir {
            Some(path) => format!("Switch project · {path}"),
            None => "Open project".to_owned(),
        })
        .min_w(0.0).h(34.0).px(8.0).gap(8.0).center_y()
        .radius(3.0).focus_inset(p).hover(p.hover).press(p.pressed)
        .child(match dir {
            Some(path) if opencode_kit::path::is_scratch(path) => icon(&TASK, 17.0).color(p.icon),
            Some(_) => crate::icons::badge_at(s, p, project, name, 18.0),
            None => icon(&ic::FOLDER, 17.0).color(p.icon),
        })
        .child(text(name.to_owned()).font(font).color(p.text)
            .min_w(0.0).shrink().truncate_fade())
        .child(icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon_muted))
        .on_press(|s: &mut App, _: &mut Tx| s.open_project_switcher());
    let bar = if shared {
        let mut bar = row().key("deck-project-bar").w_full().gap(5.0).center_y()
            .child(switch.w((super::narrow::text_w(name, font).ceil() + 66.0).min(224.0)).shrink().h(30.0));
        if let Some(root) = crate::files::workbench::local(s) {
            let server = crate::servers::runtime::active(s);
            let branches = &s.sidebar_inbox.branches;
            if !opencode_kit::path::is_scratch(root)
                && let Some(branch) = branches.get(server, root).or_else(|| branches.is_detached(server, root).then_some("Detached HEAD"))
            {
                bar = bar.child(el().w(1.0).h(16.0).fill(p.border))
                    .child(row().key("deck-checkout").role("button").label(format!("Switch branch · {branch}"))
                        .help(format!("Switch checkout branch · {root}")).focus_inset(p)
                        .h(28.0).px(8.0).gap(6.0).center_y().radius(3.0).hover(p.hover).press(p.pressed)
                        .shrink().min_w(0.0).max_w(242.0)
                        .child(icon(&ic::BRANCH, 14.0).color(p.icon_muted))
                        .child(text(branch.to_owned()).font(TELEMETRY).color(p.muted).shrink().min_w(0.0).truncate_fade())
                        .child(icon(&ic::CHEVRON_DOWN, 12.0).color(p.icon_muted))
                        .on_press(crate::files::workbench::open_branches));
            }
        }
        bar.child(spacer())
    } else {
        row().w_full().center_y().gap(4.0).mb(6.0).child(switch.grow(1.0))
    };
    if shared || chrome().row_h > 0.0 {
        return bar;
    }
    bar.children(workbench_tools(s, p))
}

pub(super) fn workbench_tools(s: &App, p: &Pal) -> Option<El> {
    use crate::files::explorer::{self, Page};
    if !explorer::available(s) {
        return None;
    }
    let shown = explorer::visible(s);
    let button = |key, glyph, label: &'static str, active| {
        action(p, key, glyph, label)
            .gap(6.0).px(8.0).h(28.0)
            .fill(if active { p.layer2 } else { Color::TRANSPARENT })
            .checked(active)
    };
    Some(row().gap(3.0).center_y()
        .child(button("deck-files", &ic::FOLDER, "Files", shown == Some(Page::Files))
            .help("Browse project files")
            .preserve_focus_on_press(true)
            .on_press(explorer::open_files))
        .children(explorer::can_search(s).then(||
            tool(p, "deck-search-code", &ic::MAGNIFYING_GLASS, "Find in files", shown == Some(Page::Search))
                .help_keys(crate::keymap::sequence::caps(&crate::keymap::command_strokes(s, "files.find")))
                .preserve_focus_on_press(true)
                .checked(shown == Some(Page::Search))
                .on_press(explorer::open_search)))
        .children(crate::files::workbench::local(s).is_some_and(|dir| !opencode_kit::path::is_scratch(dir)).then(||
            button("deck-changes", &ic::REVIEW, "Changes", s.side_tab_visible(crate::review::REVIEW_KEY))
                // The open panel's own tab counts them.
                .children(crate::files::workbench::local(s).filter(|_| !s.side_tab_visible(crate::review::REVIEW_KEY)).and_then(|dir| crate::files::workbench::changed(s, dir)).filter(|&n| n > 0)
                    .map(|n| text(n.to_string()).font(TELEMETRY).color(p.text)))
                .on_press(|s: &mut App, tx: &mut Tx| crate::files::workbench::open(s, None, tx))))
        .child(tool(p, "deck-terminal", &ic::TERMINAL, t!("plugin.terminal.tab.title"), false)
            .help_keys(crate::keymap::TERMINAL_TOGGLE.keycaps())
            .on_press(|s: &mut App, tx: &mut Tx| s.toggle_terminal(tx))))
}

pub(super) fn tools(s: &App, p: &Pal) -> El {
    use crate::keymap::Bind;
    let bar = row().w_full().center_y().gap(4.0).mb(6.0);
    let main = |key, glyph, label: &'static str| {
        action(p, key, glyph, label).grow(1.0).min_w(0.0).help(label)
    };
    bar.child(main("nav-new", &ic::PLUS, t!("command.session.new"))
            .border(1.0, p.border_muted).fill(p.layer1)
            .children((sidebar::effective_w(s) >= 226.0).then(|| spacer()))
            .children((sidebar::effective_w(s) >= 226.0).then(|| opencode_ui::keymap::keycaps(p, Bind::TabNew)))
            .help_keys(Bind::TabNew.keycaps())
            .preserve_focus_on_press(true)
            .on_press(App::new_session)
            .on_secondary_press(|s: &mut App, press, tx| crate::recently_closed::open(s, press, tx)))
        .child(tool(p, "nav-search", &ic::MAGNIFYING_GLASS, t!("command.session.search"), false)
            .help_keys(Bind::SessionSearch.keycaps())
            .on_press(App::open_session_search))
}

pub(super) fn workspace(s: &App, p: &Pal) -> El {
    let task = if sidebar::effective_w(s) < 238.0 {
        tool(p, "deck-task", &TASK, "New task", false)
    } else {
        action(p, "deck-task", &TASK, "New task")
            .gap(6.0).px(5.0).min_w(0.0).shrink()
    }.help("Start a task in a folder of its own, outside your projects");
    col().key("deck-workspace").w_full().mt(8.0).pt(6.0).gap(2.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .child(crate::shell::activity::control(s, p, false))
        .child(row().w_full().center_y()
        .child(task.on_press(|s: &mut App, tx: &mut Tx| s.start_scratch(crate::start_location::Scratch::New, tx)))
        .child(spacer())
        .child(home_key(p, s.home_shown()))
        .child(automations_key(s, p))
        .child(settings_key(s, p)))
}

pub(super) fn start(s: &App, p: &Pal, height: f32) -> El {
    let dir = s.draft_dir();
    let general = opencode_kit::path::is_scratch(dir);
    let server = crate::servers::runtime::active(s);
    // The open sidebar already lists them.
    let limit = match () {
        _ if s.shows_sidebar() && *s.sidebar_open => 0,
        _ if height > 670.0 => 3,
        _ => 1,
    };
    let mut recent: Vec<&SessionInfo> = Vec::with_capacity(limit);
    for info in s.sessions.iter().filter(|i| i.parent.is_none() && !i.is_archived() && (i.directory.as_str() == dir || (general && opencode_kit::path::is_scratch(&i.directory)))) {
        let pos = recent.partition_point(|i| i.updated >= info.updated);
        if pos >= limit || crate::session_menu::preferences::hidden(server, &info.id) {
            continue;
        }
        if recent.len() == limit {
            recent.pop();
        }
        recent.insert(pos, info);
    }
    let has_recent = !recent.is_empty();
    let rows = recent.into_iter().map(|i| {
        let id = i.id.clone();
        let title = crate::tabs::tab_title(&i.title);
        action(p, &format!("deck-resume-{id}"), &crate::automations::CLOCK, &title)
            .help(title).w_full().on_press(move |s: &mut App, tx: &mut Tx| s.open(&id, tx))
    });
    let actions = if s.draft_workspace().is_some() && !s.narrow() {
        row().w_full().gap(5.0)
            .child(action(p, "deck-open", &ic::FOLDER, t!("command.file.open"))
                .help(t!("command.file.open")).help_keys(crate::keymap::Bind::FileOpen.keycaps())
                .on_press(App::open_file_search))
            .children(crate::files::explorer::can_search(s).then(||
                action(p, "deck-find", &ic::MAGNIFYING_GLASS, "Find in files")
                    .help("Find in files")
                    .help_keys(crate::keymap::sequence::caps(&crate::keymap::command_strokes(s, "files.find")))
                    .on_press(crate::files::explorer::open_search)))
            .child(action(p, "deck-start-terminal", &ic::TERMINAL, t!("plugin.terminal.tab.title"))
                .on_press(|s: &mut App, tx: &mut Tx| s.toggle_terminal(tx)))
    } else {
        row().w_full().gap(12.0)
            .child(action(p, "deck-add", &ic::FOLDER_ADD_LEFT, t!("home.project.add"))
                .on_press(|s: &mut App, tx: &mut Tx| {
                    let key = crate::servers::runtime::active(s).clone();
                    super::home::servers::choose_project(s, &key, tx);
                }))
            .child(action(p, "deck-search", &ic::MAGNIFYING_GLASS, t!("command.session.search"))
                .on_press(App::open_session_search))
    };
    col().key("deck-start").w_full().mt(10.0).px(6.0)
        .child(actions)
        .children(has_recent.then(|| text(t!("navigation.setting.mode.sessions").to_uppercase()).font(CAPTION).color(p.faint).mt(14.0)))
        .children(rows)
}

pub(super) fn heading(s: &App, p: &Pal, width: f32) -> El {
    if !chrome().workspace_header() && (!s.shows_sidebar() || !*s.sidebar_open || width < 450.0) {
        return super::draft::cyberdeck_mark(p);
    }
    let title = if opencode_kit::path::is_scratch(s.draft_dir()) { "New task" } else { t!("command.session.new") };
    row().w_full().gap(12.0).center_y()
        .child(opencode_ui::brand::mark(p, 22.0))
        .child(text(title).font(TextStyle::new(22.0, 590.0).lh(32.0).tracking(-0.4)).color(p.text))
}

/// The new-session page's readout: what a session starting here walks into. The project and the
/// branch are named above and under the composer; this says what they hold.
pub(super) fn readout(s: &App, p: &Pal) -> Option<El> {
    let dir = s.draft_dir();
    if opencode_kit::path::is_scratch(dir) {
        return None;
    }
    let changed = crate::files::workbench::changed(s, dir);
    let tracking = crate::files::workbench::tracking(s, dir);
    let (live, waiting) = s.marks_snapshot().live_roots()
        .filter(|(id, _)| s.session_untracked(id).is_some_and(|info| info.directory.as_str() == dir))
        .fold((0usize, 0usize), |(live, waiting), (_, needs)| (live + 1, waiting + usize::from(needs)));
    let cell = |key: &'static str, caption: &'static str, value: String, ink: Color| {
        col().key(key).w(0.0).grow(1.0).min_w(0.0).px(12.0).py(9.0).gap(3.0)
            .role("button").label(format!("{caption}: {value}"))
            .focus_inset(p).hover(p.hover).press(p.pressed)
            .child(text(caption.to_uppercase()).font(CAPTION).color(p.faint))
            .child(text(value).font(TELEMETRY).color(ink).shrink().min_w(0.0).truncate_fade())
    };
    let mut cells = Vec::with_capacity(3);
    if let Some(changed) = changed {
        let (value, ink) = match changed {
            0 => (t!("rune.ready.clean").to_owned(), p.muted),
            n => (opencode_i18n::plural!("ui.git.files", n), p.text),
        };
        cells.push(cell("ready-changes", t!("rune.ready.changes"), value, ink)
            .on_press(|s: &mut App, tx: &mut Tx| crate::files::workbench::open(s, None, tx)));
    }
    if let Some((ahead, behind)) = tracking.filter(|&(ahead, behind)| ahead + behind > 0) {
        cells.push(cell("ready-upstream", t!("rune.ready.upstream"), format!("↑{ahead} ↓{behind}"), p.text)
            .on_press(crate::files::workbench::open_branches));
    }
    // Agents already at work here share this checkout with the one about to start.
    if live > 0 {
        let value = if waiting > 0 { format!("{live} live · {waiting} waiting") } else { format!("{live} live") };
        cells.push(cell("ready-agents", t!("rune.ready.agents"), value, if waiting > 0 { p.warning } else { p.signal })
            .on_press(crate::shell::activity::toggle));
    }
    if cells.is_empty() {
        return None;
    }
    let last = cells.len() - 1;
    Some(row().key("deck-readout").w_full().mb(-8.0).fill(p.bg_base).border(1.0, p.border_muted)
        .children(cells.into_iter().enumerate().map(|(idx, cell)| {
            cell.border_sides([0.0, if idx == last { 0.0 } else { 1.0 }, 0.0, 0.0], p.border_muted)
        })))
}

thread_local! {
    /// One 16 pt cell of the ready grid at 2×: a 2 px dot in its top-left corner, alpha only.
    static GRID: rune::Pixels = {
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for (x, y) in [(0usize, 0usize), (1, 0), (0, 1), (1, 1)] {
            rgba[(y * 32 + x) * 4..][..4].copy_from_slice(&[255, 255, 255, 255]);
        }
        rune::Pixels::from_rgba(32, 32, rgba)
    };
}

/// The new-session page's faint dot grid, behind everything on it.
pub(super) fn grid(p: &Pal) -> El {
    GRID.with(|tile| {
        el().key("deck-grid").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .pixels_tile(tile, [16.0, 16.0])
            .pixels_tint(p.text.alpha(if p.dark { 0.24 } else { 0.22 }))
            .inert().a11y_hidden()
    })
}

pub(super) fn run_summary(s: &App, p: &Pal, id: &str) -> Option<El> {
    if s.active_session_id() != Some(id) || s.busy(id) { return None; }
    let info = s.session_untracked(id)?;
    let summary = crate::shell::activity::summary(s, info)?;
    let link = summary.first.as_deref().filter(|_| crate::files::workbench::session_checkout(s, info));
    let label = summary.text.clone();
    let line = row().key("deck-run-summary").center_y().gap(5.0).h(28.0).px(6.0).min_w(0.0).shrink()
        .child(icon(&ic::CHECK, 12.0).color(p.muted))
        .child(text(label.clone()).font(TELEMETRY).color(p.muted).shrink().min_w(0.0).truncate_fade())
        .children(crate::shell::activity::trace_view(p, &summary.trace, false).map(|trace| trace.ml(4.0)));
    let Some(path) = link else { return Some(line.help(label)); };
    let path = path.to_owned();
    Some(line.role("button").label(format!("{label} · View changes"))
        .help(format!("{label} · Open {path} in Changes"))
        .radius(3.0).focus_inset(p).hover(p.hover).press(p.pressed)
        .child(text("View changes").font(UI_SMALL).color(p.action))
        .on_press(move |s: &mut App, tx: &mut Tx| crate::files::workbench::open(s, Some(&path), tx)))
}

pub(super) fn status(s: &App, p: &Pal, id: &str) -> Option<El> {
    let activity = crate::shell::activity::current(s, id);
    let dot = activity.dot(p)?;
    Some(row().key("deck-status").h(28.0).gap(6.0).center_y().help(activity.label().to_owned())
        .child(dot)
        .child(text(activity.title()).font(TELEMETRY).color(activity.ink(p))))
}
