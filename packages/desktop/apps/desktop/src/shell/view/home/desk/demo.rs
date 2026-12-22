//! The demo's tasks: the fixture's own sessions all belong to projects.

use super::*;

struct Task {
    id: &'static str,
    folder: &'static str,
    title: &'static str,
    /// Minutes since it last did anything.
    ago: i64,
    outcome: model::SessionOutcome,
    seen: bool,
    said: &'static str,
    file: Option<&'static str>,
}

const RUNNING: &str = "ses_fxt001aaaaaaaaaaaaaaaaaa";

const TASKS: &[Task] = &[
    Task { id: RUNNING, folder: "3e0c1f52-7d0a-4c55-9d3f-0b6a51c1a001", title: "Compare three note-taking apps for the team", ago: 1, outcome: model::SessionOutcome::None, seen: true, said: "", file: None },
    Task { id: "ses_fxt002aaaaaaaaaaaaaaaaaa", folder: "3e0c1f52-7d0a-4c55-9d3f-0b6a51c1a002", title: "Turn the September receipts into a spreadsheet", ago: 18, outcome: model::SessionOutcome::Succeeded, seen: false, said: "41 receipts, $1,284.60 in all. Two had no date, so I left those cells empty.", file: Some("receipts-september.csv") },
    Task { id: "ses_fxt003aaaaaaaaaaaaaaaaaa", folder: "3e0c1f52-7d0a-4c55-9d3f-0b6a51c1a003", title: "Why does my regex match an empty string?", ago: 95, outcome: model::SessionOutcome::Succeeded, seen: true, said: "Both halves of the pattern are optional, so it matches before the first character.", file: None },
    Task { id: "ses_fxt004aaaaaaaaaaaaaaaaaa", folder: "3e0c1f52-7d0a-4c55-9d3f-0b6a51c1a004", title: "Resize the talk photos to 1600 px", ago: 1500, outcome: model::SessionOutcome::Succeeded, seen: true, said: "All 23 are resized. The originals are untouched.", file: Some("photos-1600.zip") },
    Task { id: "ses_fxt005aaaaaaaaaaaaaaaaaa", folder: "3e0c1f52-7d0a-4c55-9d3f-0b6a51c1a005", title: "Draft a polite no to the conference invite", ago: 2900, outcome: model::SessionOutcome::Succeeded, seen: true, said: "Here's a short version that leaves next year open.", file: Some("reply.md") },
];

pub(crate) fn tasks(s: &mut App) {
    s.fixture_run.fixture["scratch"] = "/demo/opencode/scratch/560fc64f-cce4-40d2-8f1b-f23716d1f6b6".into();
    let now = *s.now_ms;
    for task in TASKS {
        let at = now - task.ago * 60_000;
        let mut info = SessionInfo {
            id: task.id.into(),
            title: task.title.into(),
            directory: opencode_kit::model::intern_directory(&format!("/demo/opencode/scratch/{}", task.folder)),
            created: at - 120_000,
            updated: at,
            outcome: task.outcome,
            ..Default::default()
        };
        if task.id == RUNNING {
            info.busy = Some(at).into();
            s.running.insert(task.id.into());
        } else {
            info.idle = Some(at).into();
            if task.seen {
                info.viewed = Some(at).into();
            }
        }
        s.sessions.push(info);
        if !task.said.is_empty() {
            facts::seed(s.kernel.slots.get_mut(&DESK), task.id, task.said, task.file);
        }
    }
    if let Some((session, id)) = s.requests.iter().next().cloned() {
        s.pending.push(model::Pending::Permission {
            id,
            session,
            action: "bash".into(),
            resources: vec!["cargo bench -p tiles --bench eviction".into()],
            message: "Allow running cargo bench -p tiles --bench eviction?".into(),
            input: Vec::new(),
            can_save: true,
            automation: None,
            required: true,
        });
    }
    let quill = s.projects.iter().find(|project| project.name == "quill").map(|project| project.directory.clone());
    if let Some(dir) = quill {
        facts::seed_checkout(s.kernel.slots.get_mut(&DESK), &dir, 3);
    }
}
