//! Workstation navigation. Actions delegate to the same handlers as the menus.
use super::*;
use opencode_i18n::t;

const CAPTION: TextStyle = TextStyle::new(10.5, 590.0).lh(16.0).tracking(1.25);
const META: TextStyle = TextStyle::new(11.5, 450.0).mono().lh(16.0);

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
    let name = match dir {
        Some(path) if opencode_kit::path::is_scratch(path) => "General task",
        Some(path) => opencode_kit::path::basename(path),
        None => "Open project",
    };
    let switch = row().key("deck-context").role("button").label(name)
        .help(match dir {
            Some(path) if opencode_kit::path::is_scratch(path) => "Switch project".to_owned(),
            Some(path) => format!("Switch project · {path}"),
            None => "Open project".to_owned(),
        })
        .grow(1.0).min_w(0.0).h(34.0).px(8.0).gap(8.0).center_y()
        .radius(6.0).focus_inset(p).hover(p.hover).press(p.pressed)
        .child(match crate::shell::navigation::scope::active(s) {
            Some(scope) => crate::icons::badge_at(s, p, crate::shell::navigation::scope::project(s, scope.dir), name, 18.0),
            None => icon(&ic::FOLDER, 17.0).color(p.accent),
        })
        .child(text(name.to_owned()).font(TextStyle::new(14.0, 600.0).lh(20.0)).color(p.text)
            .min_w(0.0).shrink().truncate_fade())
        .child(icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon_muted))
        .on_press(|s: &mut App, _: &mut Tx| s.open_project_switcher());
    row().w_full().center_y().gap(4.0).mb(6.0)
        .child(switch)
        .children((!s.settings_open() && !s.narrow()
            && crate::files::workbench::local(s).is_some_and(|dir| !opencode_kit::path::is_scratch(dir)))
            .then(|| tool(p, "deck-changes", &ic::REVIEW, "Files Changed", s.side_tab_visible(crate::review::REVIEW_KEY))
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
            .child(main("nav-search", &ic::MAGNIFYING_GLASS, t!("command.session.search"))
                .help_keys(Bind::SessionSearch.keycaps())
                .on_press(App::open_session_search))
            .child(tool(p, "nav-new", &ic::EDIT, t!("command.session.new"), false)
                .help_keys(Bind::TabNew.keycaps())
                .preserve_focus_on_press(true)
                .on_press(App::new_session)
                .on_secondary_press(|s: &mut App, press, tx| crate::recently_closed::open(s, press, tx)))),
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
    let task = if sidebar::effective_w(s) < 200.0 {
        tool(p, "deck-task", &ic::PLUS, "New task", false)
    } else {
        action(p, "deck-task", &ic::PLUS, "New task").help("Start a task outside this project")
    };
    row().key("deck-workspace").w_full().mt(8.0).pt(8.0).center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .child(task.on_press(|s: &mut App, tx: &mut Tx| s.start_scratch(crate::start_location::Scratch::New, tx)))
        .child(spacer())
        .child(tool(p, "nav-home", &HOME, t!("home.title"), s.home_shown())
            .on_press(|s: &mut App, tx: &mut Tx| { s.toggle_home(tx); }))
        .child(tool(p, "nav-automations", &crate::automations::CLOCK, t!("automations.title"), *s.route == Route::Automations)
            .on_press(|s: &mut App, tx: &mut Tx| crate::automations::toggle(s, tx)))
        .child(tool(p, "deck-settings", &ic::SETTINGS_GEAR, t!("sidebar.settings"), s.settings_open())
            .on_press(|s: &mut App, _: &mut Tx| s.open_settings()))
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
        action(p, &format!("deck-resume-{id}"), &crate::automations::CLOCK, &i.title)
            .w_full().on_press(move |s: &mut App, tx: &mut Tx| s.open(&id, tx))
    });
    let provider = s.selection().model.provider;
    col().key("deck-start").w_full().mt(22.0).px(6.0)
        .child(row().w_full().center_y().gap(12.0).mb(8.0)
            .child(text(if general { "TASK TOOLS" } else { "PROJECT TOOLS" }).font(CAPTION).color(p.faint))
            .child(el().grow(1.0).h(1.0).fill(p.border_muted))
            .children((!provider.is_empty()).then(|| text(provider.to_string()).font(META).color(p.accent).truncate_fade())))
        .child(row().w_full().gap(12.0)
            .child(action(p, "deck-add", &ic::FOLDER_ADD_LEFT, t!("home.project.add"))
                .on_press(|s: &mut App, tx: &mut Tx| {
                    let key = crate::servers::runtime::active(s).clone();
                    super::home::servers::choose_project(s, &key, tx);
                }))
            .child(action(p, "deck-search", &ic::MAGNIFYING_GLASS, t!("command.session.search"))
                .on_press(App::open_session_search)))
        .children(has_recent.then(|| text(t!("navigation.setting.mode.sessions").to_uppercase()).font(CAPTION).color(p.faint).mt(14.0)))
        .children(rows)
}

pub(super) fn heading(s: &App, p: &Pal, width: f32) -> El {
    if !s.shows_sidebar() || !*s.sidebar_open || width < 450.0 {
        return super::draft::cyberdeck_mark(p);
    }
    row().w_full().gap(12.0).center_y()
        .child(text(if opencode_kit::path::is_scratch(s.draft_dir()) { "New task".to_owned() } else { project_or_dir(s.draft_project(), s.draft_dir()) }).font(TextStyle::new(23.0, 590.0).lh(32.0).tracking(-0.4)).color(p.text).truncate_fade())
        .child(el().grow(1.0).h(1.0).fill(p.border_muted))
        .child(text(if opencode_kit::path::is_scratch(s.draft_dir()) { "GENERAL" } else { "WORKSPACE" }).font(CAPTION).color(p.accent).truncate_fade())
}

pub(super) fn status(s: &App, p: &Pal, id: &str) -> Option<El> {
    use opencode_kit::model::SessionOutcome;
    let info = s.session_untracked(id)?;
    let (state, ink) = match info.outcome {
        _ if s.busy(id) => (t!("session.timeline.working"), p.accent),
        SessionOutcome::Succeeded => (t!("automations.status.done"), p.success),
        SessionOutcome::Failed => (t!("navigation.status.failed"), p.danger),
        SessionOutcome::Interrupted => (t!("session.child.status.interrupted"), p.warning),
        _ => (t!("sidebar.view.status.idle"), p.muted),
    };
    let selected = s.selection();
    Some(row().key("deck-status").w_full().h(27.0).px(14.0).gap(9.0).center_y().fill(p.layer1)
        .child(el().size(6.0, 6.0).radius(3.0).fill(ink))
        .child(text(state).font(META).color(ink))
        .child(el().size(1.0, 12.0).fill(p.border))
        .child(text(info.directory.to_string()).font(META).color(p.muted).grow(1.0).min_w(0.0).truncate_head())
        .child(text(selected.model.provider.to_string()).font(META).color(p.muted).truncate_fade()))
}
