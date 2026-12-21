use crate::App;
use crate::session::meta::status::MarksSnapshot;
use opencode_feature_switcher::{SessionScope, SwitcherHost, SwitcherMode};
use opencode_kit::model::Project;
use opencode_kit::path;

pub(crate) fn active(s: &App) -> Option<SessionScope<'_>> {
    let dir = s.workspace_directory(s.workspace_id()?)?;
    if dir.is_empty() || dir == "/" {
        return None;
    }
    let session = s.active_session_id().and_then(|id| s.session_untracked(id));
    if path::is_scratch(dir) || session.is_some_and(|info| info.is_projectless()) {
        return Some(SessionScope { dir, id: None });
    }
    let id = project(s, dir).map(|p| p.id.as_str()).or_else(|| session.map(|info| info.project.as_str()));
    Some(SessionScope { dir, id: id.filter(|id| !id.is_empty() && *id != "global") })
}

/// Whether the open project already says where `row` lives. A run waiting in another project is
/// listed beside this one's, and names its own.
pub(super) fn covers(scope: Option<SessionScope<'_>>, row: &super::view_model::Row) -> bool {
    use super::view_model::Row;
    scope.is_some_and(|scope| match row {
        Row::Session(sr) => scope.matches(&sr.session.directory, sr.session.project_id.as_deref()),
        Row::Draft(_) => true,
    })
}

/// The runs waiting for you, which stay listed whichever project is open, along with any subagent
/// doing the asking.
pub(super) fn waiting<'a>(marks: &MarksSnapshot<'a>) -> rustc_hash::FxHashSet<&'a str> {
    marks.live_roots().filter(|&(_, waiting)| waiting).map(|(id, _)| id).collect()
}

pub(crate) fn project<'a>(s: &'a App, dir: &str) -> Option<&'a Project> {
    match s.active_session_id().and_then(|id| s.session_untracked(id)) {
        Some(info) => s.project_for_session(info),
        None => s.project_at(dir),
    }
}

pub(crate) fn search(s: &App) -> Option<SessionScope<'_>> {
    match s.switcher().mode {
        SwitcherMode::Sessions | SwitcherMode::Archived | SwitcherMode::All => active(s),
        _ => None,
    }
}
