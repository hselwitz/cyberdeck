//! Workstation navigation. Actions delegate to the same handlers as the menus.
use super::*;
use opencode_i18n::t;

const CAPTION: TextStyle = TextStyle::new(10.5, 590.0).lh(16.0).tracking(1.25);
const META: TextStyle = TextStyle::new(11.5, 450.0).mono().lh(16.0);

// The angled return from the Cyberdeck app icon.
pub(crate) fn return_bar(p: &Pal) -> El {
    static BAR: Icon = Icon {
        name: "deck-return",
        view: 16.0,
        body: r#"<path d="M0 10 4 6h12v4Z" fill="currentColor"/>"#,
    };
    icon(&BAR, 16.0).color(p.accent).a11y_hidden()
}

static HOME: Icon = Icon {
    name: "deck-home",
    view: 16.0,
    body: r#"<path d="M2 7 8 2l6 5v6a1 1 0 0 1-1 1h-3V9H6v5H3a1 1 0 0 1-1-1Z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#,
};

fn tool(p: &Pal, key: &'static str, glyph: &'static Icon, label: &'static str, active: bool) -> El {
    el().key(key).role("button").label_static(label).help(label)
        .size(29.0, 29.0).radius(6.0).center().focus_inset(p)
        .hover_group_focus().hover(p.hover).press(p.pressed)
        .child(icon(glyph, 16.0).color(if active { p.accent } else { p.icon_muted }).group_color(p.text))
}

fn action(p: &Pal, key: &str, glyph: &'static Icon, label: &str) -> El {
    row().key(key).role("button").label(label).focus_inset(p)
        .center_y().gap(9.0).px(9.0).h(30.0).radius(5.0)
        .hover_group_focus().hover(p.hover).press(p.pressed)
        .child(icon(glyph, 15.0).color(p.icon_muted).group_color(p.accent))
        .child(text(label.to_owned()).font(UI).color(p.muted).group_color(p.text).truncate_fade())
}

pub(super) fn context(s: &App, p: &Pal) -> El {
    let dir = s.workspace_id().and_then(|id| s.workspace_directory(id)).filter(|d| !d.is_empty());
    let shared = chrome().workspace_header();
    if shared && (s.home_shown() || s.settings_open() || matches!(*s.route, Route::Automations)) {
        let label = if s.settings_open() { t!("sidebar.settings") } else if s.home_shown() { t!("home.title") } else { t!("automations.title") };
        return row().w_full().center_y().gap(8.0)
            .child(return_bar(p)).child(text(label).font(UI_MED).color(p.text))
            .child(spacer())
            .child(tool(p, "deck-switch-project", &ic::FOLDER, "Open project", false)
                .help_keys(crate::keymap::Bind::SelectProject.keycaps())
                .on_press(|s: &mut App, _: &mut Tx| s.open_project_switcher()));
    }
    let project = dir.and_then(|path| crate::shell::navigation::scope::project(s, path));
    let name = match dir {
        Some(path) if opencode_kit::path::is_scratch(path) => "Standalone task",
        Some(path) => project.map(|project| project.name.as_str()).filter(|name| !name.is_empty())
            .unwrap_or_else(|| opencode_kit::path::basename(path)),
        None => "Open project",
    };
    let font = TextStyle::new(14.0, 600.0).lh(20.0);
    let switch = row().key("deck-context").role("button").label(name)
        .help(match dir {
            Some(path) if opencode_kit::path::is_scratch(path) => "Switch project".to_owned(),
            Some(path) => format!("Switch project · {path}"),
            None => "Open project".to_owned(),
        })
        .min_w(0.0).h(34.0).px(8.0).gap(8.0).center_y()
        .radius(6.0).focus_inset(p).hover(p.hover).press(p.pressed)
        .child(match dir {
            Some(_) => crate::icons::badge_at(s, p, project, name, 18.0),
            None => icon(&ic::FOLDER, 17.0).color(p.accent),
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
            if opencode_kit::path::is_scratch(root) {
                bar = bar.child(text(root.to_owned()).font(META).color(p.muted).truncate_head().min_w(0.0).shrink());
            } else if let Some(branch) = branches.get(server, root).or_else(|| branches.is_detached(server, root).then_some("Detached HEAD")) {
                bar = bar.child(el().w(1.0).h(16.0).fill(p.border))
                    .child(row().key("deck-checkout").role("button").label(format!("Switch branch · {branch}"))
                        .help(format!("Switch checkout branch · {root}")).focus_inset(p)
                        .h(28.0).px(8.0).gap(6.0).center_y().radius(5.0).hover(p.hover).press(p.pressed)
                        .shrink().min_w(0.0).max_w(242.0)
                        .child(icon(&ic::BRANCH, 14.0).color(p.accent))
                        .child(text(branch.to_owned()).font(META).color(p.muted).shrink().min_w(0.0).truncate_fade())
                        .child(icon(&ic::CHEVRON_DOWN, 12.0).color(p.icon_muted))
                        .on_press(crate::files::workbench::open_branches));
            }
        }
        bar.child(spacer())
    } else {
        row().w_full().center_y().gap(4.0).mb(6.0).child(switch.grow(1.0))
    };
    bar
        .children((!s.settings_open() && !s.narrow()
            && crate::files::workbench::local(s).is_some_and(|dir| !opencode_kit::path::is_scratch(dir)))
            .then(|| (if shared {
                    action(p, "deck-changes", &ic::REVIEW, "Changes").help("Files Changed")
                        .fill(if s.side_tab_visible(crate::review::REVIEW_KEY) { p.layer2 } else { Color::TRANSPARENT })
                } else {
                    tool(p, "deck-changes", &ic::REVIEW, "Files Changed", s.side_tab_visible(crate::review::REVIEW_KEY))
                })
                .on_press(|s: &mut App, tx: &mut Tx| crate::files::workbench::open(s, None, tx))))
        .children((s.workspace_id().is_some() && !s.settings_open()).then(||
            tool(p, "deck-terminal", &ic::TERMINAL, t!("plugin.terminal.tab.title"), false)
                .on_press(|s: &mut App, tx: &mut Tx| s.toggle_terminal(tx))))
}

pub(super) fn tools(s: &App, p: &Pal) -> Option<El> {
    use crate::files::explorer::{Mode, mode};
    use crate::keymap::Bind;
    let bar = row().w_full().center_y().gap(4.0).mb(6.0);
    let main = |key, glyph, label: &'static str| {
        action(p, key, glyph, label).grow(1.0).min_w(0.0).help(label)
    };
    match mode(s) {
        Mode::Sessions => Some(bar
            .child(main("nav-new", &ic::PLUS, t!("command.session.new"))
                .border(1.0, p.border_muted).fill(p.layer1)
                .children((sidebar::effective_w(s) >= 226.0).then(|| spacer()))
                .children((sidebar::effective_w(s) >= 226.0).then(|| opencode_ui::keymap::keycaps(p, Bind::TabNew)))
                .help_keys(Bind::TabNew.keycaps())
                .preserve_focus_on_press(true)
                .on_press(App::new_session)
                .on_secondary_press(|s: &mut App, press, tx| crate::recently_closed::open(s, press, tx)))
            .child(tool(p, "nav-search", &ic::MAGNIFYING_GLASS, t!("command.session.search"), false)
                .help_keys(Bind::SessionSearch.keycaps())
                .on_press(App::open_session_search))),
        Mode::Files => Some(bar
            .child(main("deck-file", &ic::MAGNIFYING_GLASS, t!("command.file.open"))
                .help_keys(Bind::FileOpen.keycaps())
                .on_press(App::open_file_search))
            .child(tool(p, "deck-refresh", &ic::REFRESH, "Refresh files", false)
                .on_press(|s: &mut App, tx: &mut Tx| {
                    if let Some(id) = s.workspace_id().map(str::to_owned) {
                        s.refresh_workspace_tree(&id, true);
                        tx.instant();
                    }
                }))),
        Mode::Search => None,
    }
}

pub(super) fn workspace(s: &App, p: &Pal) -> El {
    let task = if sidebar::effective_w(s) < 238.0 {
        tool(p, "deck-task", &ic::FOLDER_ADD_LEFT, "Standalone task", false)
    } else {
        action(p, "deck-task", &ic::FOLDER_ADD_LEFT, "Standalone task")
            .gap(6.0).px(5.0).min_w(0.0).shrink()
    }.help("Start a standalone task in a new folder outside your projects");
    col().key("deck-workspace").w_full().mt(8.0).pt(6.0).gap(2.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .child(crate::shell::activity::control(s, p, false))
        .child(row().w_full().center_y()
        .child(task.on_press(|s: &mut App, tx: &mut Tx| s.start_scratch(crate::start_location::Scratch::New, tx)))
        .child(spacer())
        .child(tool(p, "nav-home", &HOME, t!("home.title"), s.home_shown())
            .on_press(|s: &mut App, tx: &mut Tx| { s.toggle_home(tx); }))
        .child(tool(p, "nav-automations", &crate::automations::CLOCK, t!("automations.title"), *s.route == Route::Automations)
            .on_press(|s: &mut App, tx: &mut Tx| crate::automations::toggle(s, tx)))
        .child(tool(p, "deck-settings", &ic::SETTINGS_GEAR, t!("sidebar.settings"), s.settings_open())
            .on_press(|s: &mut App, _: &mut Tx| s.open_settings())))
}

pub(super) fn start(s: &App, p: &Pal, height: f32) -> El {
    let dir = s.draft_dir();
    let general = opencode_kit::path::is_scratch(dir);
    let server = crate::servers::runtime::active(s);
    let limit = if height > 670.0 { 3 } else { 1 };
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
            .children((s.shows_sidebar() && crate::files::explorer::can_search(s)).then(||
                action(p, "deck-find", &ic::MAGNIFYING_GLASS, "Find in files")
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
    let title = if opencode_kit::path::is_scratch(s.draft_dir()) { "Standalone task" } else { t!("command.session.new") };
    row().w_full().gap(12.0).center_y()
        .child(opencode_ui::brand::mark(p, 22.0))
        .child(text(title).font(TextStyle::new(22.0, 590.0).lh(32.0).tracking(-0.4)).color(p.text))
}

pub(super) fn run_summary(s: &App, p: &Pal, id: &str) -> Option<El> {
    if s.active_session_id() != Some(id) || s.busy(id) { return None; }
    let info = s.session_untracked(id)?;
    let summary = crate::shell::activity::summary(s, info)?;
    let link = summary.first.as_deref().filter(|_| crate::files::workbench::session_checkout(s, info));
    let label = summary.text.clone();
    let line = row().key("deck-run-summary").center_y().gap(5.0).h(28.0).px(6.0).min_w(0.0).shrink()
        .child(icon(&ic::CHECK, 12.0).color(p.muted))
        .child(text(label.clone()).font(UI_SMALL).color(p.muted).shrink().min_w(0.0).truncate_fade());
    let Some(path) = link else { return Some(line.help(label)); };
    let path = path.to_owned();
    Some(line.role("button").label(format!("{label} · View changes"))
        .help(format!("{label} · Open {path} in Files Changed"))
        .radius(5.0).focus_inset(p).hover(p.hover).press(p.pressed)
        .child(text("View changes").font(UI_SMALL).color(p.accent))
        .on_press(move |s: &mut App, tx: &mut Tx| crate::files::workbench::open(s, Some(&path), tx)))
}

pub(super) fn review_session(s: &App, p: &Pal, id: &str) -> Option<El> {
    let info = s.session_untracked(id)?;
    if s.active_session_id() != Some(id) || s.busy(id) || !crate::files::workbench::session_checkout(s, info) {
        return None;
    }
    let id = id.to_owned();
    Some(row().key("deck-review-session").role("button").label_static("Review session edits")
                .help("Match uncommitted changes to edits from this entire session")
                .focus_inset(p).hover(p.hover).press(p.pressed).radius(5.0)
                .center_y().h(30.0).px(8.0).gap(7.0).min_w(0.0).shrink()
                .child(return_bar(p))
                .child(text("Review session edits").font(UI_MED).color(p.accent).shrink().min_w(0.0).truncate_fade())
                .child(icon(&ic::CHEVRON_RIGHT, 14.0).color(p.accent))
                .on_press(move |s: &mut App, tx: &mut Tx| crate::files::workbench::session_edits(s, &id, tx)))
}

pub(super) fn status(s: &App, p: &Pal, id: &str) -> Option<El> {
    let activity = crate::shell::activity::current(s, id);
    let dot = activity.dot(p)?;
    Some(row().key("deck-status").h(28.0).gap(6.0).center_y().help(activity.label().to_owned())
        .child(dot)
        .child(text(activity.title()).font(META).color(activity.ink(p))))
}
