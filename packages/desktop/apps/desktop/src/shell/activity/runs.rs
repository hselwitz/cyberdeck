//! Bounded facts from the current execution. Never inspect a transcript, infer
//! authorship from Git state, or count a requested edit as a successful write.
use crate::App;
use opencode_kernel::Slot;
use opencode_kit::model::{SessionInfo, SessionOutcome};
use opencode_kit::servers::ServerKey;
use serde_json::Value;
use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};

pub(super) static RUNS: Slot<Runs> = Slot::new();
const MAX_RUNS: usize = 64;
const MAX_FILES: usize = 64;

#[derive(Default)]
pub(super) struct Runs(VecDeque<Run>);

struct Run {
    server: ServerKey,
    root: Box<str>,
    state: State,
}

enum State {
    Observing(Totals),
    Finished { idle: i64, summary: Summary },
}

#[derive(Default)]
struct Totals {
    files: Vec<Box<str>>,
    reads: usize,
    searches: usize,
    commands: usize,
    other: usize,
    trace: Trace,
}

pub(crate) struct Summary {
    pub(crate) text: String,
    pub(crate) first: Option<Box<str>>,
    pub(crate) trace: Trace,
}

/// How many of a run's latest tool calls its trace keeps.
const TRACE: usize = 24;

/// One successful tool call in a run's trace, by what it did.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Mark {
    #[default]
    Read,
    Search,
    Command,
    Edit,
    Other,
}

/// A run's latest tool calls, oldest first, inline: at most [`TRACE`], dropping the oldest.
#[derive(Clone, Copy, Default)]
pub(crate) struct Trace {
    marks: [Mark; TRACE],
    len: u8,
}

impl Trace {
    fn push(&mut self, mark: Mark) {
        let len = usize::from(self.len);
        if len < TRACE {
            self.marks[len] = mark;
            self.len += 1;
            return;
        }
        self.marks.rotate_left(1);
        self.marks[TRACE - 1] = mark;
    }

    pub(crate) fn marks(&self) -> &[Mark] {
        &self.marks[..usize::from(self.len)]
    }
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Read,
    Search,
    Command,
    Other,
}

impl Kind {
    pub(super) fn of(tool: &str) -> Self {
        match tool {
            "read" => Self::Read,
            "grep" | "glob" | "list" | "lsp" | "codesearch" | "websearch" => Self::Search,
            "bash" | "shell" | "powershell" => Self::Command,
            _ => Self::Other,
        }
    }
}

/// Relative display identity only. Do not probe the filesystem in the event or render path.
pub(super) fn relative(dir: &str, raw: &str) -> Option<Box<str>> {
    if raw.is_empty() || raw.len() > 1024 || raw.contains(char::is_control) {
        return None;
    }
    let path = Path::new(raw);
    let local = if path.is_absolute() { path.strip_prefix(dir).ok()? } else { path };
    let mut clean = PathBuf::new();
    for part in local.components() {
        match part {
            Component::Normal(name) => clean.push(name),
            Component::CurDir => (),
            Component::ParentDir if clean.pop() => (),
            _ => return None,
        }
    }
    clean.to_str().filter(|s| !s.is_empty()).map(Box::from)
}

impl Totals {
    fn record(&mut self, kind: Kind, changed: &[Box<str>]) {
        for path in changed {
            if self.files.len() < MAX_FILES && !self.files.contains(path) {
                self.files.push(path.clone());
            }
        }
        match kind {
            Kind::Read => self.reads += 1,
            Kind::Search => self.searches += 1,
            Kind::Command => self.commands += 1,
            Kind::Other if changed.is_empty() => self.other += 1,
            _ => {}
        }
        // A call that changed files is an edit, whatever the tool.
        self.trace.push(match kind {
            _ if !changed.is_empty() => Mark::Edit,
            Kind::Read => Mark::Read,
            Kind::Search => Mark::Search,
            Kind::Command => Mark::Command,
            Kind::Other => Mark::Other,
        });
    }

    fn finish(&self) -> Summary {
        let mut parts = Vec::new();
        let n = self.files.len();
        if n == 1 {
            parts.push(format!("Edited {}", opencode_kit::path::basename(&self.files[0])));
        } else if n > 1 {
            let more = if n == MAX_FILES { "+" } else { "" };
            parts.push(format!("{n}{more} files changed"));
        }
        for (count, one, many) in [
            (self.commands, "command", "commands"),
            (self.reads, "read", "reads"),
            (self.searches, "search", "searches"),
            (self.other, "tool call", "tool calls"),
        ] {
            if count > 0 {
                parts.push(format!("{count} {}", if count == 1 { one } else { many }));
            }
        }
        Summary { text: parts.join(" · "), first: self.files.first().cloned(), trace: self.trace }
    }
}

enum Event<'a> {
    Start,
    Tool(Kind, &'a [Box<str>]),
    End(i64),
    Remove,
}

impl Runs {
    fn step(&mut self, server: &ServerKey, root: &str, event: Event<'_>) {
        let matches = |r: &Run| r.server == *server && r.root.as_ref() == root;
        if matches!(event, Event::Start | Event::Remove) {
            self.0.retain(|r| !matches(r));
            if matches!(event, Event::Start) {
                if self.0.len() == MAX_RUNS {
                    let oldest = self.0.iter().position(|r| matches!(r.state, State::Finished { .. })).unwrap_or(0);
                    self.0.remove(oldest);
                }
                self.0.push_back(Run {
                    server: server.clone(),
                    root: root.into(),
                    state: State::Observing(Totals::default()),
                });
            }
            return;
        }
        let Some(run) = self.0.iter_mut().find(|r| matches(r)) else { return };
        let State::Observing(totals) = &mut run.state else { return };
        match event {
            Event::Tool(kind, paths) => totals.record(kind, paths),
            Event::End(idle) => run.state = State::Finished { idle, summary: totals.finish() },
            _ => {}
        }
    }
}

pub(super) fn observe(s: &mut App, server: &ServerKey, ty: &str, data: &Value, sid: &str, kind: Kind) {
    if ty == "session.tool.success" {
        let root = s.root_of(sid).to_owned();
        let dir = s.session_untracked(sid).map(|i| i.directory.to_string()).unwrap_or_default();
        let paths: Vec<_> = data["metadata"]["files"]
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_FILES)
            .filter(|f| ["additions", "deletions"].iter().any(|k| f[*k].as_u64().is_some_and(|n| n > 0)))
            .filter_map(|f| relative(&dir, f["file"].as_str()?))
            .collect();
        if !paths.is_empty() && !dir.is_empty() && crate::servers::runtime::is_local_sidecar(server) {
            crate::files::workbench::agent_changed(s, &dir, &paths);
        }
        s.kernel.slots.get_mut(&RUNS).step(server, &root, Event::Tool(kind, &paths));
        return;
    }
    let event = match ty {
        "session.execution.started" if s.root_of(sid) == sid => Event::Start,
        "session.execution.succeeded" => {
            let Some(idle) = s.session_untracked(sid).and_then(|i| i.idle.get()) else { return };
            Event::End(idle)
        }
        "session.execution.failed" | "session.execution.interrupted" | "session.deleted" => Event::Remove,
        _ => return,
    };
    s.kernel.slots.get_mut(&RUNS).step(server, sid, event);
}

pub(super) fn disconnect(s: &mut App, server: &ServerKey) {
    s.kernel.slots.get_mut(&RUNS).0.retain(|r| r.server != *server || matches!(r.state, State::Finished { .. }));
}

pub(crate) fn summary<'a>(s: &'a App, session: &SessionInfo) -> Option<&'a Summary> {
    if session.outcome != SessionOutcome::Succeeded {
        return None;
    }
    let server = s.checkout.active_untracked();
    s.kernel.slots.get(&RUNS).0.iter().find_map(|r| match &r.state {
        State::Finished { idle, summary }
            if r.server == *server
                && *r.root == *session.id
                && Some(*idle) == session.idle.get()
                && !summary.text.is_empty() =>
        {
            Some(summary)
        }
        _ => None,
    })
}

/// The trace of `root`'s current run, or of its last one once it has finished.
pub(crate) fn trace(s: &App, server: &ServerKey, root: &str) -> Option<Trace> {
    s.kernel.slots.get(&RUNS).0.iter().find(|r| r.server == *server && *r.root == *root).map(|r| match &r.state {
        State::Observing(totals) => totals.trace,
        State::Finished { summary, .. } => summary.trace,
    })
}

#[cfg(feature = "perf-monitor")]
pub(super) fn estimated_bytes(s: &App) -> usize {
    let runs = &s.kernel.slots.untracked(&RUNS).0;
    runs.capacity() * size_of::<Run>()
        + runs
            .iter()
            .map(|r| {
                r.root.len()
                    + match &r.state {
                        State::Observing(t) => {
                            t.files.capacity() * size_of::<Box<str>>() + t.files.iter().map(|p| p.len()).sum::<usize>()
                        }
                        State::Finished { summary, .. } => {
                            summary.text.capacity() + summary.first.as_deref().map_or(0, str::len)
                        }
                    }
            })
            .sum::<usize>()
}
