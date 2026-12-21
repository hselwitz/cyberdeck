//! Cyberdeck's status bar: one mono line along the window's foot. The checkout on the left, a
//! light per live agent in the middle, the open session's context and spend on the right.
use super::*;
use crate::shell::activity::Activity;
use opencode_ui::style::TELEMETRY;

/// The bar's height, seam included.
pub(super) const H: f32 = 24.0;

/// Whether the bar shows: on a wide window, which has room for it.
pub(super) fn shown(s: &App) -> bool {
    !s.narrow() && !cfg!(target_arch = "wasm32")
}

/// The bar, where it [`shown`].
pub(super) fn bar(s: &App, p: &Pal) -> Option<El> {
    if !shown(s) {
        return None;
    }
    Some(
        row().key("status-bar").w_full().h(H).px(12.0).gap(14.0).center_y()
            .fill(p.bg_deep)
            .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
            .children(checkout(s, p))
            .child(agents(s, p))
            .child(spacer())
            .children(meters(s, p)),
    )
}

/// What the open checkout holds: its changed files, and how far it is ahead of and behind its
/// upstream. The window's header names the branch; without that header it's named here.
fn checkout(s: &App, p: &Pal) -> Option<El> {
    let root = crate::files::workbench::local(s).filter(|root| !opencode_kit::path::is_scratch(root))?;
    let branches = &s.sidebar_inbox.branches;
    let server = crate::servers::runtime::active(s);
    let branch = branches.get(server, root).or_else(|| branches.is_detached(server, root).then_some("Detached HEAD"))?;
    let tracking = crate::files::workbench::tracking(s, root);
    if chrome().workspace_header() {
        let changed = crate::files::workbench::changed(s, root)?;
        let words = if changed == 0 { "CLEAN".to_owned() } else { format!("{changed} CHANGED") };
        let moved = tracking.filter(|&(ahead, behind)| ahead + behind > 0);
        return Some(
            row().key("status-checkout").role("button").label(format!("Changes · {words}")).help(format!("Changes · {root}"))
                .focus_inset(p).h(20.0).px(4.0).gap(8.0).center_y().radius(2.0).hover(p.hover).press(p.pressed)
                .child(text(words).font(TELEMETRY).color(if changed == 0 { p.faint } else { p.text }))
                .children(moved.map(|(ahead, behind)| text(format!("↑{ahead} ↓{behind}")).font(TELEMETRY).color(p.muted)))
                .on_press(|s: &mut App, tx: &mut Tx| crate::files::workbench::open(s, None, tx)),
        );
    }
    Some(
        row().key("status-checkout").role("button").label(format!("Switch branch · {branch}"))
            .help(format!("Switch checkout branch · {root}")).focus_inset(p)
            .h(20.0).px(4.0).gap(6.0).center_y().radius(2.0).hover(p.hover).press(p.pressed)
            .shrink().min_w(0.0).max_w(320.0)
            .child(icon(&ic::BRANCH, 12.0).color(p.icon_muted))
            .child(text(branch.to_owned()).font(TELEMETRY).color(p.text).shrink().min_w(0.0).truncate_fade())
            .children(tracking.map(|(ahead, behind)| text(format!("↑{ahead} ↓{behind}")).font(TELEMETRY).color(p.faint)))
            .on_press(crate::files::workbench::open_branches),
    )
}

/// One light per live agent, amber where it needs you, and the count. Pressing it opens Activity.
fn agents(s: &App, p: &Pal) -> El {
    let (lights, live, waiting) = s.marks_snapshot().live_roots().fold((Vec::new(), 0usize, 0usize), |(mut lights, live, waiting), (_, needs)| {
        // Past a dozen the count says it.
        if lights.len() < 12 {
            let activity = if needs { Activity::NeedsYou { label: "", since: None } } else { Activity::Working { label: "", since: None } };
            lights.extend(activity.dot(p));
        }
        (lights, live + 1, waiting + usize::from(needs))
    });
    let label = match (live, waiting) {
        (0, _) => "No agents running".to_owned(),
        (_, 0) => format!("{live} live"),
        _ => format!("{live} live · {waiting} waiting"),
    };
    row().key("status-agents").role("button").label(format!("Activity · {label}")).help(format!("Activity · {label}"))
        .focus_inset(p).no_window_drag().preserve_focus_on_press(true)
        .h(20.0).px(4.0).gap(7.0).center_y().radius(2.0).hover(p.hover).press(p.pressed)
        .children((!lights.is_empty()).then(|| row().gap(2.0).center_y().children(lights)))
        .child(text(if live == 0 { "IDLE".to_owned() } else { format!("{live} LIVE") }).font(TELEMETRY).color(if live == 0 { p.faint } else { p.text }))
        .children((waiting > 0).then(|| text(format!("· {waiting} WAITING")).font(TELEMETRY).color(p.warning)))
        .on_press(crate::shell::activity::toggle)
}

/// The open session's tokens in context and its spend, once it has any. The composer has no
/// meter of its own while the bar shows, so pressing these opens the session's context panel.
fn meters(s: &App, p: &Pal) -> Vec<El> {
    let Some(readout) = s.active_session_id().and_then(|id| super::header::plugins::readout(s, id)) else {
        return Vec::new();
    };
    let cost = readout.cost;
    let ctx = readout.tokens.map(|(total, percent)| {
        let size = if total >= 10_000 { format!("{}k", total / 1000) } else if total >= 1000 { format!("{:.1}k", total as f64 / 1000.0) } else { total.to_string() };
        let share = percent.map(|pc| format!(" · {pc}%")).unwrap_or_default();
        text(format!("CTX {size}{share}")).font(TELEMETRY).color(p.muted)
    });
    let spend = (cost > 0.0).then(|| text(if cost < 0.01 { format!("${cost:.4}") } else { format!("${cost:.2}") }).font(TELEMETRY).color(p.muted));
    let readings: Vec<El> = ctx.into_iter().chain(spend).collect();
    if readings.is_empty() {
        return readings;
    }
    vec![
        row().key("status-context").role("button").label_static("Toggle session context").help("Session context")
            .focus_inset(p).no_window_drag().preserve_focus_on_press(true)
            .h(20.0).px(4.0).gap(14.0).center_y().radius(2.0).hover(p.hover).press(p.pressed)
            .children(readings)
            .on_press(super::header::plugins::toggle_context_panel),
    ]
}
