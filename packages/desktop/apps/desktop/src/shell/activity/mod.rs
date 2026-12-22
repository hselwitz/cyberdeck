//! Session activity is a projection of the service's execution, request and read
//! models. Navigation scope only filters where that projection is displayed.
mod center;
mod detail;
mod request;
mod runs;

use crate::App;
use crate::shell::navigation::model::Status;
use opencode_kernel::{CommandEntry, KernelBuilder, OverlayRegistration};
use opencode_kit::model::{Pending, SessionInfo, SessionOutcome};
use opencode_kit::servers::ServerKey;
use opencode_ui::palette::Pal;
use rune::{Color, El, Tracked, el};

pub(crate) use center::{control, toggle};
#[cfg(feature = "perf-monitor")]
pub(crate) use detail::estimated_bytes;
pub(crate) use detail::{disconnected, editing, observe};
pub(crate) use runs::{Mark, Trace, summary, trace};

pub(crate) fn register(builder: &mut KernelBuilder<App>) {
    builder.register_slot(&detail::DETAILS);
    builder.register_slot(&runs::RUNS);
    builder.register_slot(&center::CENTER);
    builder.add_command(
        CommandEntry::<App>::new(center::COMMAND, "Show activity", crate::commands::order::ACTIVITY, center::toggle)
            .keybind("mod+shift+i")
            .when(|s| !s.settings_open()),
    );
    builder.add_command(
        CommandEntry::<App>::new(center::NEXT, "Go to the next waiting agent", crate::commands::order::NEXT_WAITING, center::next_waiting)
            .keybind("mod+shift+j")
            .when(|s| !s.settings_open() && center::any_waiting(s)),
    );
    builder.register_overlay(
        OverlayRegistration::<App>::new(center::OVERLAY)
            .with_render(crate::overlays::layer::SURFACE_POPOVER, center::view)
            .above("overlay.home_projects")
            .with_key(center::key)
            .with_dismiss(center::close),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Activity<'a> {
    NeedsYou { label: &'a str, since: Option<i64> },
    Working { label: &'a str, since: Option<i64> },
    Completed,
    Failed,
    Stopped,
    Idle,
}

impl Activity<'_> {
    pub(crate) fn live(self) -> bool {
        matches!(self, Self::Working { .. } | Self::NeedsYou { .. })
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::NeedsYou { .. } => "Needs you",
            Self::Working { .. } => "Working",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Stopped => "Stopped",
            Self::Idle => "Idle",
        }
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::NeedsYou { label, .. } | Self::Working { label, .. } => label,
            _ => self.title(),
        }
    }

    pub(crate) fn ink(self, p: &Pal) -> Color {
        match self {
            Self::NeedsYou { .. } => p.warning,
            Self::Working { .. } => p.signal,
            Self::Completed => p.success,
            Self::Failed => p.danger,
            Self::Stopped | Self::Idle => p.faint,
        }
    }

    pub(crate) fn dot(self, p: &Pal) -> Option<El> {
        if self == Self::Idle {
            return None;
        }
        let ink = self.ink(p);
        let dot = el().size(7.0, 7.0).radius(1.0).a11y_hidden();
        if !matches!(self, Self::Working { .. }) {
            return Some(dot.fill(ink));
        }
        const PULSE: rune::Cycle = rune::Cycle {
            period: 1.9,
            phase: 0.0,
            still: 1.0,
            fps: 24.0,
            stops: &[(0.0, 0.48), (0.12, 0.56), (0.38, 0.94), (0.5, 1.0), (0.62, 0.94), (0.88, 0.56), (1.0, 0.48)],
        };
        const DOTS: &[rune::DotCycleDot] =
            &[rune::DotCycleDot { x: 0.0, y: 0.0, size: 7.0, radius: 1.0, still: 1.0, cycle: Some(PULSE) }];
        Some(dot.dot_cycle(rune::DotCycle { view: 7.0, color: ink, fps: PULSE.fps, dots: DOTS, essential: false }))
    }

    pub(crate) fn elapsed(self, s: &App) -> Option<String> {
        let start = match self {
            Self::Working { since, .. } | Self::NeedsYou { since, .. } => since?,
            _ => return None,
        };
        let secs = (s.now_second_ms() - start).max(0) / 1000;
        Some(if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
        } else {
            format!("{}:{:02}", secs / 60, secs % 60)
        })
    }
}

pub(crate) fn context<'a>(s: &'a App, info: &'a SessionInfo) -> &'a str {
    if info.is_projectless() || opencode_kit::path::is_scratch(&info.directory) {
        return "Task";
    }
    s.project_for_session(info)
        .map(|p| p.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| opencode_kit::path::basename(&info.directory))
}

/// Whether [`request_view`] has something to show for `root`.
pub(crate) fn has_request(s: &App, root: &str) -> bool {
    request::of(s, root).is_some()
}

/// The request run `root` waits on, with its answers, outside Activity. None while Activity is
/// open: it shows the same request, and one set of buttons is enough.
pub(crate) fn request_view(s: &App, p: &Pal, root: &str) -> Option<El> {
    if matches!(s.kernel.slots.get(&center::CENTER), center::Center::Open { .. }) {
        return None;
    }
    request::of(s, root).map(|ask| request::view(s, p, root, &ask, false))
}

fn outcome(info: &SessionInfo) -> Activity<'static> {
    match info.outcome {
        SessionOutcome::Succeeded => Activity::Completed,
        SessionOutcome::Failed => Activity::Failed,
        SessionOutcome::Interrupted => Activity::Stopped,
        SessionOutcome::None | SessionOutcome::Custom => Activity::Idle,
    }
}

pub(crate) fn current<'a>(s: &'a App, id: &str) -> Activity<'a> {
    let marks = s.marks_scoped(id, s.root_of(id) == id);
    let status = if marks.attention {
        Status::Approval
    } else if marks.busy {
        Status::Working
    } else if marks.unread {
        Status::Unread
    } else {
        Status::Idle
    };
    for_row(s, s.checkout.active_untracked(), id, status)
}

pub(crate) fn for_row<'a>(s: &'a App, server: &ServerKey, id: &str, status: Status) -> Activity<'a> {
    let here = server == s.checkout.active_untracked();
    let info = here.then(|| s.session_untracked(id)).flatten();
    match status {
        Status::Approval | Status::Question => {
            let (permission, form) = if here { s.family_requests(id) } else { (None, None) };
            let request = permission.or(form);
            let label = match request.and_then(|rid| s.pending.iter().find(|p| p.id() == rid)) {
                Some(Pending::Form { kind, .. }) if kind.as_deref() == Some("question") => "Waiting for an answer",
                Some(Pending::Form { .. }) => "Waiting for input",
                Some(Pending::Permission { action, .. }) => match action.as_str() {
                    "bash" | "shell" => "Permission to run a command",
                    "edit" | "write" => "Permission to edit files",
                    "read" => "Permission to read files",
                    _ => "Waiting for approval",
                },
                None if status == Status::Question || form.is_some() => "Waiting for an answer",
                None => "Waiting for approval",
            };
            let since = request
                .and_then(|rid| s.sidebar_inbox.asked.get(rid).copied())
                .or_else(|| info.and_then(crate::inbox_model::working_since));
            Activity::NeedsYou { label, since }
        }
        Status::Working => {
            let since = info.and_then(crate::inbox_model::working_since).or_else(|| {
                if !here {
                    return None;
                }
                s.working_job(id).flatten().or_else(|| {
                    s.running
                        .iter()
                        .filter(|child| s.root_of(child) == id)
                        .filter_map(|child| s.session_untracked(child).and_then(crate::inbox_model::working_since))
                        .min()
                })
            });
            let label = detail::label(s, server, id).unwrap_or_else(|| {
                if here && !Tracked::untracked(&s.running).contains(id) && s.has_running_child(id) {
                    "Subagent working"
                } else {
                    "Working"
                }
            });
            Activity::Working { label, since }
        }
        Status::Failed => Activity::Failed,
        Status::Unread => info.filter(|i| i.unread()).map_or(Activity::Idle, outcome),
        Status::Idle => Activity::Idle,
    }
}

/// A run's trace: a 4 × 8 pt cell per tool call, edits darkest and reads lightest, with the
/// newest lit while the run is live. Decoration only: the summary beside it says the counts.
pub(crate) fn trace_view(p: &Pal, trace: &Trace, live: bool) -> Option<El> {
    let marks = trace.marks();
    let last = marks.len().checked_sub(1)?;
    Some(rune::row().key("run-trace").gap(1.0).center_y().a11y_hidden().children(marks.iter().enumerate().map(|(idx, mark)| {
        let ink = match mark {
            _ if live && idx == last => p.signal,
            Mark::Edit => p.text,
            Mark::Command => p.icon_muted,
            Mark::Read | Mark::Search => p.icon_faint,
            Mark::Other => p.border,
        };
        el().size(4.0, 8.0).fill(ink)
    })))
}

pub(crate) fn line(p: &Pal, activity: Activity<'_>, elapsed: Option<&str>) -> El {
    let font = rune::TextStyle::new(11.5, 450.0).lh(16.0);
    let ink = if matches!(activity, Activity::NeedsYou { .. }) { p.warning } else { p.muted };
    rune::row()
        .key("live-detail")
        .w_full()
        .h(16.0)
        .gap(6.0)
        .center_y()
        .child(
            rune::text(activity.label().to_owned()).font(font).color(ink).grow(1.0).shrink().min_w(0.0).truncate_fade(),
        )
        .children(elapsed.map(|age| rune::text(age.to_owned()).font(font.mono()).color(p.faint)))
}
