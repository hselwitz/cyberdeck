//! Workstation navigation. Actions delegate to the same handlers as the menus.
use super::*;
use opencode_i18n::t;

const CAPTION: TextStyle = TextStyle::new(10.5, 590.0).lh(16.0).tracking(1.25);
const META: TextStyle = TextStyle::new(11.5, 450.0).mono().lh(16.0);

pub(super) fn brand(p: &Pal) -> El {
    row().key("deck-brand").w_full().h(36.0).px(9.0).mb(6.0).center_y().gap(9.0)
        .child(col()
            .child(el().size(17.0, 3.0).fill(p.text))
            .child(row().center_y().gap(4.0)
                .child(el().size(3.0, 9.0).fill(p.text))
                .child(el().size(10.0, 3.0).fill(p.accent)))
            .child(el().size(17.0, 3.0).fill(p.text)))
        .child(text("CYBERDECK").font(TextStyle::new(12.0, 680.0).lh(16.0).tracking(1.65)).color(p.text))
}

fn action(p: &Pal, key: &str, glyph: &'static Icon, label: &str) -> El {
    row().key(key).role("button").label(label).focus_inset(p)
        .center_y().gap(9.0).px(9.0).h(30.0).radius(5.0)
        .hover_group_focus().hover(p.hover).press(p.pressed)
        .child(icon(glyph, 15.0).color(p.icon_muted).group_color(p.accent))
        .child(text(label.to_owned()).font(UI).color(p.muted).group_color(p.text).truncate_fade())
}

pub(super) fn workspace(s: &App, p: &Pal) -> El {
    let session = s.active_session_id().is_some() && !s.settings_open();
    col().key("deck-workspace").w_full().mt(8.0)
        .child(el().w_full().h(1.0).fill(p.border_muted).mb(6.0))
        .children(session.then(|| action(p, "deck-file", &ic::FOLDER, t!("command.file.open"))
            .on_press(App::open_file_search)))
        .children(session.then(|| action(p, "deck-terminal", &ic::TERMINAL, t!("plugin.terminal.tab.title"))
            .on_press(|s: &mut App, tx: &mut Tx| s.toggle_terminal(tx))))
        .child(action(p, "deck-settings", &ic::SETTINGS_GEAR, t!("sidebar.settings"))
            .on_press(|s: &mut App, _: &mut Tx| s.open_settings()))
}

pub(super) fn start(s: &App, p: &Pal, height: f32) -> El {
    let dir = s.draft_dir();
    let server = crate::servers::runtime::active(s);
    let limit = if height > 670.0 { 3 } else { 1 };
    let mut recent: Vec<&SessionInfo> = Vec::with_capacity(limit);
    for info in s.sessions.iter().filter(|i| i.parent.is_none() && !i.is_archived() && i.directory.as_str() == dir) {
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
            .child(text(t!("home.projects").to_uppercase()).font(CAPTION).color(p.faint))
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
        .child(text(project_or_dir(s.draft_project(), s.draft_dir())).font(TextStyle::new(23.0, 590.0).lh(32.0).tracking(-0.4)).color(p.text).truncate_fade())
        .child(el().grow(1.0).h(1.0).fill(p.border_muted))
        .child(text(t!("command.session.new").to_uppercase()).font(CAPTION).color(p.accent).truncate_fade())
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
