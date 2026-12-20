//! A session snapshot spans all writers. Only actual completed tool patches
//! and successful editor saves can preselect a Git block.
use super::super::{File, STORE};
use super::{
    Scope,
    selection::{Block, Change, blocks},
};
use opencode_kit::{
    client::Server,
    model::{Message, NoticeKind, Part, ToolStatus},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Result, path::Path};

type Hash = [u8; 16];
fn hash(value: &str) -> Hash {
    Sha256::digest(value.as_bytes())[..16].try_into().unwrap()
}

#[derive(Serialize, Deserialize)]
struct Edit {
    line: usize,
    to: usize,
    before: Hash,
    after: Hash,
    time: i64,
    // A single line already has a fingerprint above. Keep multi-line saves
    // replayable without persisting the editor's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    removed: Option<Box<[Hash]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inserted: Option<Box<[Hash]>>,
}
impl Edit {
    fn from_part(part: &Block, time: i64) -> Self {
        Self {
            line: part.start,
            to: part.at,
            before: hash(&part.old),
            after: hash(&part.new),
            time,
            removed: None,
            inserted: None,
        }
    }
}

fn multiline(lines: &[&str]) -> Option<Box<[Hash]>> {
    // Bound the extra evidence per save. A larger paste requires manual review.
    (2..=128)
        .contains(&lines.len())
        .then(|| lines.iter().map(|line| hash(line)).collect())
}

fn key(session: &str, dir: &str, path: &str) -> String {
    format!(
        "cyberdeck.edits.{session}.{:x}",
        Sha256::digest(format!("{dir}/{path}"))
    )
}

fn saved(key: &str) -> Vec<Edit> {
    crate::storage::json(STORE, key)
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

// Coalesce keystrokes only within one open editor and session. A local commit
// closes the editor, so the next save must start from the newly committed line.
pub(in super::super) fn record(session: &str, file: &File, old: &str, new: &str, coalesce: bool) {
    let mut left = old.split_inclusive('\n').peekable();
    let mut right = new.split_inclusive('\n').peekable();
    let mut line = 0;
    while left.peek().is_some() && left.peek() == right.peek() {
        left.next();
        right.next();
        line += 1;
    }
    let mut before: Vec<_> = left.collect();
    let mut after: Vec<_> = right.collect();
    while !before.is_empty() && before.last() == after.last() {
        before.pop();
        after.pop();
    }
    let key = key(session, &file.dir, &file.path);
    let mut edits = saved(&key);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let mut next = Edit {
        line,
        to: line,
        before: hash(&before.concat()),
        after: hash(&after.concat()),
        time,
        removed: multiline(&before),
        inserted: multiline(&after),
    };
    if coalesce
        && !before.is_empty()
        && let Some(previous) = edits.pop_if(|last| last.to == line && last.after == next.before)
    {
        next.before = previous.before;
        next.removed = previous.removed;
    }
    if next.before != next.after {
        edits.push(next)
    }
    if edits.len() > 128 {
        edits.remove(0);
    }
    crate::storage::set_json_owned(STORE, &key, serde_json::json!(edits));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Origin {
    Session,
    Review,
    Other,
}
pub(super) struct Pick {
    pub file: Change,
    pub origins: Vec<Origin>,
    pub checked: Vec<bool>,
    pub expanded: bool,
}
impl Pick {
    pub fn selected(&self) -> Option<Change> {
        if !self.checked.contains(&true) {
            return None;
        }
        let mut file = self.file.clone();
        file.parts = file
            .parts
            .into_iter()
            .zip(&self.checked)
            .filter_map(|(p, yes)| yes.then_some(p))
            .collect();
        Some(file)
    }
}

fn matches(edits: &[Edit], part: &Block) -> bool {
    let expected = hash(&part.old);
    let mut after = hash(&part.new);
    let mut line = part.at;
    for edit in edits.iter().rev() {
        if edit.to != line && edit.line != part.start {
            continue;
        }
        if edit.after != after {
            return false;
        }
        if edit.before == expected {
            return true;
        }
        // Empty text has no identity to chain a deletion to an unrelated insertion.
        if edit.before == hash("") {
            return false;
        }
        after = edit.before;
        line = edit.line;
    }
    false
}

// Git represents a new file as one insertion. Starting with that exact file,
// undo only this session's changes, newest first, until its creation is reached.
// Line fingerprints let us include editor saves without storing source text.
enum History<'a> {
    Blocks(Vec<Edit>),
    Added {
        text: &'a str,
        saves: Vec<Edit>,
        lines: Option<Vec<Hash>>,
    },
    Done(Origin),
}

fn fingerprints(text: &str) -> impl Iterator<Item = Hash> + '_ {
    text.split_inclusive('\n').map(hash)
}

fn saved_lines<'a>(digest: &'a Hash, multi: Option<&'a [Hash]>) -> &'a [Hash] {
    if *digest == hash("") {
        return &[];
    }
    multi.unwrap_or_else(|| std::slice::from_ref(digest))
}

fn undo(
    lines: &mut Vec<Hash>,
    at: usize,
    inserted: &[Hash],
    removed: impl Iterator<Item = Hash>,
) -> bool {
    let end = at.saturating_add(inserted.len());
    if lines.get(at..end) != Some(inserted) {
        return false;
    }
    lines.splice(at..end, removed);
    true
}

impl History<'_> {
    fn patch(&mut self, status: Option<&str>, parts: &[Block], time: i64) {
        match self {
            Self::Blocks(edits) => {
                let room = 1024 - edits.len();
                edits.extend(
                    parts
                        .iter()
                        .rev()
                        .take(room)
                        .map(|part| Edit::from_part(part, time)),
                );
            }
            Self::Added { text, saves, lines } => {
                while let Some(save) = saves.pop_if(|edit| edit.time >= time) {
                    let current = lines.get_or_insert_with(|| fingerprints(text).collect());
                    let inserted = saved_lines(&save.after, save.inserted.as_deref());
                    let removed = saved_lines(&save.before, save.removed.as_deref());
                    if !undo(current, save.to, inserted, removed.iter().copied()) {
                        *self = Self::Done(Origin::Review);
                        return;
                    }
                }
                if status == Some("added") {
                    let created = match parts {
                        [] => Some(""),
                        [part] if part.start == 0 && part.at == 0 && part.old.is_empty() => {
                            Some(part.new.as_str())
                        }
                        _ => None,
                    };
                    let exact = created.is_some_and(|original| match lines {
                        None => original == *text,
                        Some(current) => fingerprints(original).eq(current.iter().copied()),
                    });
                    *self = Self::Done(if exact {
                        Origin::Session
                    } else {
                        Origin::Review
                    });
                    return;
                }
                // Post-edit line numbers stay valid when undoing from the bottom up.
                let current = lines.get_or_insert_with(|| fingerprints(text).collect());
                if status != Some("modified")
                    || !parts.iter().rev().all(|part| {
                        let inserted: Vec<_> = fingerprints(&part.new).collect();
                        undo(current, part.at, &inserted, fingerprints(&part.old))
                    })
                {
                    *self = Self::Done(Origin::Review);
                }
            }
            Self::Done(_) => {}
        }
    }

    fn origins(self, file: &Change) -> Vec<Origin> {
        let mut edits = match self {
            Self::Done(origin) => return vec![origin; file.parts.len()],
            Self::Added { lines: Some(_), .. } => return vec![Origin::Review],
            Self::Added { saves, .. } => saves,
            Self::Blocks(mut edits) => {
                edits.reverse();
                edits
            }
        };
        edits.sort_by_key(|edit| edit.time);
        file.parts
            .iter()
            .map(|part| {
                if edits.is_empty() {
                    return Origin::Other;
                }
                if matches(&edits, part) {
                    Origin::Session
                } else {
                    Origin::Review
                }
            })
            .collect()
    }
}

pub(super) async fn collect(
    server: &Server,
    session: &str,
    dir: &str,
    changes: Vec<Change>,
) -> Result<(Scope, Vec<Pick>)> {
    let mut all = HashMap::new();
    let mut scope = if session.starts_with('/') {
        Scope::All
    } else {
        Scope::Session
    };
    if scope == Scope::Session && !changes.is_empty() {
        for file in &changes {
            let mut saves = saved(&key(session, dir, &file.path));
            let history = match file.parts.as_slice() {
                [part] if file.before == "000000" && !file.unsupported => History::Added {
                    text: &part.new,
                    saves,
                    lines: None,
                },
                _ => {
                    // Keep ties in original order when the combined list is reversed.
                    saves.reverse();
                    History::Blocks(saves)
                }
            };
            all.insert(file.path.as_str(), history);
        }
        let mut query = "order=desc".to_owned();
        'pages: loop {
            let url = format!("/api/session/{session}/message?limit=50&{query}");
            let Ok((page, _)) = server.read_message_page(&url, true, false).await else {
                // Partial history cannot establish attribution. Offer the full patch for manual review.
                all.clear();
                scope = Scope::HistoryUnavailable;
                break;
            };
            // The API pages backwards, but the desktop decoder sorts each page
            // oldest first. Undo messages, tool calls and files newest first.
            for msg in page.messages.into_iter().rev() {
                if let Message::Notice(notice) = &msg
                    && matches!(notice.kind, NoticeKind::Moved { .. })
                {
                    break 'pages;
                }
                let Message::Assistant(step) = msg else {
                    continue;
                };
                for part in step.parts.iter().rev() {
                    let Part::Tool(tool) = part else { continue };
                    if tool.status != ToolStatus::Completed
                        || !matches!(
                            &*tool.name,
                            "edit"
                                | "multiedit"
                                | "write"
                                | "patch"
                                | "apply_patch"
                                | "execute"
                                | "codemode"
                                | "wait"
                        )
                    {
                        continue;
                    }
                    let metadata = tool.payload.metadata();
                    let Some(files) = metadata["files"].as_array() else {
                        continue;
                    };
                    for item in files.iter().rev() {
                        let Some(file) = item["file"].as_str() else {
                            continue;
                        };
                        let path = Path::new(file);
                        let path = path
                            .strip_prefix(dir)
                            .unwrap_or(path)
                            .to_str()
                            .unwrap_or("");
                        let Some(history) = all.get_mut(path.trim_start_matches("./")) else {
                            continue;
                        };
                        if matches!(history, History::Done(_))
                            || matches!(history, History::Blocks(edits) if edits.len() >= 1024)
                        {
                            continue;
                        }
                        if let Some(patch) = item["patch"].as_str() {
                            let Ok(parts) = blocks(patch) else {
                                all.clear();
                                scope = Scope::HistoryUnavailable;
                                break 'pages;
                            };
                            let time = tool.payload.summary().ran().unwrap_or(step.created);
                            history.patch(item["status"].as_str(), &parts, time);
                        } else if !matches!(history, History::Blocks(_)) {
                            *history = History::Done(Origin::Review);
                        }
                    }
                }
            }
            let Some(cursor) = page.next_cursor else {
                break;
            };
            query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("cursor", &cursor)
                .finish();
        }
    }
    let origins: Vec<_> = changes
        .iter()
        .map(|file| {
            let fallback = if file.unsupported {
                Origin::Review
            } else {
                Origin::Other
            };
            all.remove(file.path.as_str())
                .filter(|_| !file.unsupported)
                .unwrap_or(History::Done(fallback))
                .origins(file)
        })
        .collect();
    drop(all);
    let mut files: Vec<Pick> = changes
        .into_iter()
        .zip(origins)
        .map(|(file, origins)| {
            let checked = origins.iter().map(|o| *o == Origin::Session).collect();
            Pick {
                file,
                origins,
                checked,
                expanded: false,
            }
        })
        .collect();
    if let Some(first) = files.iter_mut().find(|pick| {
        !pick.file.unsupported && pick.origins.iter().any(|origin| scope.includes(*origin))
    }) {
        first.expanded = true;
    }
    Ok((scope, files))
}
