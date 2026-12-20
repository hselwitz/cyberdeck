//! Only retain in-flight labels and bounded file targets. A tool name and its arguments arrive separately.
//! Neither the transcript nor the lossless plugin payload is needed here.
use opencode_kernel::Slot;
use opencode_kit::servers::ServerKey;
use serde_json::Value;
use std::collections::VecDeque;

use super::runs::{self, Kind};
use crate::App;
use opencode_kit::model::Pending;

pub(super) static DETAILS: Slot<Details> = Slot::new();

// Cap the entire window, including parallel calls and other service connections.
// Losing an old label only falls back to the session's actual execution state.
const LIMIT: usize = 128;

#[derive(Default)]
pub(super) struct Details(VecDeque<Entry>);

struct Entry {
    server: ServerKey,
    session: Box<str>,
    action: Action,
}

enum Action {
    Thinking,
    Responding,
    Retrying,
    Compacting,
    Shell,
    Input { id: Box<str>, tool: Box<str> },
    Tool { id: Box<str>, label: Box<str>, kind: Kind, files: Box<[Box<str>]> },
}

impl Action {
    fn label(&self) -> &str {
        match self {
            Self::Thinking => "Thinking",
            Self::Responding => "Writing response",
            Self::Retrying => "Waiting to retry",
            Self::Compacting => "Compacting context",
            Self::Shell => "Running command",
            Self::Input { .. } => "Preparing tool",
            Self::Tool { label, .. } => label,
        }
    }

    fn call(&self) -> Option<&str> {
        match self {
            Self::Input { id, .. } | Self::Tool { id, .. } => Some(id),
            _ => None,
        }
    }
}

fn targets(tool: &str, input: &Value, dir: &str) -> Box<[Box<str>]> {
    match tool {
        "edit" | "multiedit" | "write" => input["filePath"]
            .as_str()
            .or_else(|| input["path"].as_str())
            .and_then(|path| runs::relative(dir, path))
            .into_iter()
            .collect(),
        "patch" | "apply_patch" => {
            if let Some(targets) = input["targets"].as_array() {
                return targets.iter().take(64).filter_map(|p| runs::relative(dir, p.as_str()?)).collect();
            }
            // Replay and non-prepared transports carry the original input.
            opencode_kit::model::PreparedToolCalled::patch_paths(input["patchText"].as_str().unwrap_or_default())
                .filter_map(|path| runs::relative(dir, path))
                .collect()
        }
        _ => Box::default(),
    }
}

fn tool_label(tool: &str, input: &Value, files: &[Box<str>]) -> Box<str> {
    let path = input["filePath"]
        .as_str()
        .or_else(|| input["path"].as_str())
        .map(opencode_kit::path::basename)
        .filter(|name| !name.is_empty() && name.len() <= 120 && !name.contains(char::is_control));
    let file = |verb: &str| match path {
        Some(name) => format!("{verb} {name}").into_boxed_str(),
        None => format!("{verb} file").into_boxed_str(),
    };
    match tool {
        "read" => return file("Reading"),
        "edit" | "multiedit" => return file("Editing"),
        "write" => return file("Writing"),
        "apply_patch" | "patch" => match files {
            [] => "Applying patch",
            [path] => return format!("Patching {}", opencode_kit::path::basename(path)).into(),
            _ => return format!("Patching {} files", files.len()).into(),
        },
        "grep" | "codesearch" => "Searching code",
        "lsp" => "Looking up symbols",
        "execute" | "codemode" => "Running code",
        "wait" => "Waiting for a job",
        "question" => "Preparing a question",
        "glob" | "list" => "Finding files",
        "webfetch" => "Reading web page",
        "websearch" => "Searching the web",
        "task" => "Delegating work",
        "todowrite" => "Updating tasks",
        "bash" | "shell" | "powershell" => {
            let command = input["command"].as_str().unwrap_or_default().trim_start();
            let mut words = command.split_ascii_whitespace();
            match (words.next(), words.next(), words.next()) {
                (Some("pytest" | "vitest" | "jest"), ..)
                | (Some("python" | "python3"), Some("-m"), Some("pytest" | "unittest"))
                | (Some("cargo" | "go" | "bun" | "npm" | "pnpm" | "yarn"), Some("test"), _)
                | (Some("bun" | "npm" | "pnpm" | "yarn"), Some("run"), Some("test")) => "Running tests",
                (Some("git"), Some("diff" | "status" | "log" | "show" | "branch"), _) => "Inspecting Git",
                (Some("cargo" | "go" | "bun" | "pnpm" | "yarn"), Some("build"), _)
                | (Some("bun" | "npm" | "pnpm" | "yarn"), Some("run"), Some("build")) => "Building project",
                (Some("cargo"), Some("check" | "clippy"), _) => "Checking code",
                (Some("bun" | "npm" | "pnpm" | "yarn"), Some("run"), Some("lint")) => "Running lint",
                (Some("bun" | "npm" | "pnpm" | "yarn"), Some("run"), Some("typecheck")) => "Checking types",
                (Some("rg" | "grep" | "ag"), ..) => "Searching code",
                (Some("find" | "ls" | "fd"), ..) => "Finding files",
                _ => "Running command",
            }
        }
        _ => "Running tool",
    }
    .into()
}

enum Event<'a> {
    Begin(Action),
    Called(&'a str, &'a Value, &'a str),
    Finished(&'a str),
    EndPart(&'a str),
    Clear,
    Disconnected,
}

impl Details {
    fn step(&mut self, server: &ServerKey, session: &str, event: Event<'_>) -> bool {
        let before = self.0.len();
        let matches = |item: &Entry| item.server == *server && item.session.as_ref() == session;
        let action = match event {
            Event::Begin(action) => action,
            Event::Called(id, data, dir) => {
                let tool = data["name"]
                    .as_str()
                    .or_else(|| {
                        self.0.iter().rev().find_map(|entry| match &entry.action {
                            Action::Input { id: call, tool } if matches(entry) && call.as_ref() == id => {
                                Some(tool.as_ref())
                            }
                            _ => None,
                        })
                    })
                    .unwrap_or_default();
                let files = targets(tool, &data["input"], dir);
                Action::Tool {
                    id: id.into(),
                    label: tool_label(tool, &data["input"], &files),
                    kind: Kind::of(tool),
                    files,
                }
            }
            Event::Finished(id) => {
                self.0.retain(|e| !matches(e) || e.action.call() != Some(id));
                return before != self.0.len();
            }
            Event::EndPart(ty) => {
                self.0.retain(|e| {
                    !matches(e)
                        || !matches!(
                            (&e.action, ty),
                            (Action::Thinking, "session.reasoning.ended")
                                | (Action::Responding, "session.text.ended")
                                | (Action::Shell, "session.shell.ended")
                                | (Action::Compacting, "session.compaction.ended" | "session.compaction.failed")
                        )
                });
                return before != self.0.len();
            }
            Event::Clear | Event::Disconnected => {
                self.0.retain(|e| e.server != *server || (!matches!(event, Event::Disconnected) && !matches(e)));
                return before != self.0.len();
            }
        };
        self.0.retain(|e| !matches(e) || (e.action.call().is_some() && e.action.call() != action.call()));
        if self.0.len() >= LIMIT {
            self.0.pop_front();
        }
        self.0.push_back(Entry { server: server.clone(), session: session.into(), action });
        true
    }
}

pub(crate) fn observe(s: &mut App, ty: &str, data: &Value, id: &str) -> bool {
    if id.is_empty() || id.len() > 160 {
        return false;
    }
    let call = || data["id"].as_str().filter(|v| v.len() <= 256).unwrap_or_default();
    let dir;
    let event = match ty {
        "session.execution.started"
        | "session.execution.succeeded"
        | "session.execution.failed"
        | "session.execution.interrupted"
        | "session.idle"
        | "session.deleted"
        | "session.step.started" => Event::Clear,
        "session.reasoning.started" => Event::Begin(Action::Thinking),
        "session.text.started" => Event::Begin(Action::Responding),
        "session.shell.started" => Event::Begin(Action::Shell),
        "session.retry.scheduled" => Event::Begin(Action::Retrying),
        "session.compaction.started" => Event::Begin(Action::Compacting),
        "session.reasoning.ended"
        | "session.text.ended"
        | "session.shell.ended"
        | "session.compaction.ended"
        | "session.compaction.failed" => Event::EndPart(ty),
        "session.tool.input.started" => Event::Begin(Action::Input {
            id: call().into(),
            tool: data["name"].as_str().filter(|v| v.len() <= 64).unwrap_or_default().into(),
        }),
        "session.tool.called" => {
            dir = s.session_untracked(id).map(|i| i.directory.to_string()).unwrap_or_default();
            Event::Called(call(), data, &dir)
        }
        "session.tool.success" | "session.tool.failed" => Event::Finished(call()),
        _ => return false,
    };
    let server = s.checkout.active_untracked().clone();
    let kind = if ty == "session.tool.success" {
        s.kernel
            .slots
            .untracked(&DETAILS)
            .0
            .iter()
            .find_map(|e| match &e.action {
                Action::Tool { id: cid, kind, .. }
                    if e.server == server && e.session.as_ref() == id && cid.as_ref() == call() =>
                {
                    Some(*kind)
                }
                _ => None,
            })
            .unwrap_or(Kind::Other)
    } else {
        Kind::Other
    };
    runs::observe(s, &server, ty, data, id, kind);
    s.kernel.slots.get_mut(&DETAILS).step(&server, id, event)
}

pub(crate) fn disconnected(s: &mut App) {
    let server = s.checkout.active_untracked().clone();
    s.kernel.slots.get_mut(&DETAILS).step(&server, "", Event::Disconnected);
    runs::disconnect(s, &server);
}

/// Active edits are keyed by checkout, including edits from other sessions in that checkout.
/// Pending permissions retain their resource paths across reconnects.
pub(crate) fn editing<'a>(s: &'a App, dir: &str, path: &str) -> Option<&'a str> {
    let server = s.checkout.active_untracked();
    let here = |sid: &str| s.session_untracked(sid).is_some_and(|info| info.directory.as_str() == dir);
    let live = s.kernel.slots.get(&DETAILS).0.iter().rev().find_map(|e| {
        let Action::Tool { files, .. } = &e.action else { return None };
        (e.server == *server && files.iter().any(|f| f.as_ref() == path) && here(&e.session))
            .then_some(e.session.as_ref())
    });
    let sid = live.or_else(|| {
        s.pending.iter().find_map(|p| match p {
            Pending::Permission { session, resources, action, .. }
                if action == "edit"
                    && here(session)
                    && resources.iter().any(|r| runs::relative(dir, r).as_deref() == Some(path)) =>
            {
                Some(session.as_str())
            }
            _ => None,
        })
    })?;
    Some(s.root_of(sid))
}

pub(super) fn label<'a>(s: &'a App, server: &ServerKey, id: &str) -> Option<&'a str> {
    let details = &s.kernel.slots.get(&DETAILS).0;
    let running = rune::Tracked::untracked(&s.running);
    let entry = details.iter().rev().find(|e| e.server == *server && e.session.as_ref() == id).or_else(|| {
        details
            .iter()
            .rev()
            .find(|e| e.server == *server && running.contains(e.session.as_ref()) && s.root_of(&e.session) == id)
    })?;
    Some(entry.action.label())
}

#[cfg(feature = "perf-monitor")]
pub(crate) fn estimated_bytes(s: &App) -> usize {
    let entries = &s.kernel.slots.untracked(&DETAILS).0;
    runs::estimated_bytes(s)
        + entries.capacity() * size_of::<Entry>()
        + entries
            .iter()
            .map(|e| {
                e.session.len()
                    + match &e.action {
                        Action::Input { id, tool } => id.len() + tool.len(),
                        Action::Tool { id, label, files, .. } => {
                            id.len()
                                + label.len()
                                + files.iter().map(|p| size_of::<Box<str>>() + p.len()).sum::<usize>()
                        }
                        _ => 0,
                    }
            })
            .sum::<usize>()
}
