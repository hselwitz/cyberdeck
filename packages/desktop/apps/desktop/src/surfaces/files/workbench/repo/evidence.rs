//! A session snapshot spans all writers. Only actual completed tool patches
//! and successful editor saves can preselect a Git block.
use super::super::{File, STORE};
use super::{
    driver::fail,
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
}
impl Edit {
    fn from_part(part: &Block, time: i64) -> Self {
        Self {
            line: part.start,
            to: part.at,
            before: hash(&part.old),
            after: hash(&part.new),
            time,
        }
    }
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

// Keep hashes, never a second copy of the user's source in preferences. Consecutive
// keystrokes rewriting a line form one edit, scoped to the session at save time.
pub(in super::super) fn record(session: &str, file: &File, old: &str, new: &str) {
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
    };
    if let Some(last) = edits.last()
        && last.to == line
        && last.after == next.before
        && !before.is_empty()
    {
        next.before = last.before;
        edits.pop();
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

pub(super) async fn collect(
    server: &Server,
    session: &str,
    dir: &str,
    changes: Vec<Change>,
) -> Result<Vec<Pick>> {
    let mut all = HashMap::<String, Vec<Edit>>::new();
    if !session.starts_with('/') && !changes.is_empty() {
        for file in &changes {
            all.insert(file.path.clone(), saved(&key(session, dir, &file.path)));
        }
        let mut query = "order=desc".to_owned();
        'pages: loop {
            let url = format!("/api/session/{session}/message?limit=50&{query}");
            let (page, _) = server
                .read_message_page(&url, true, false)
                .await
                .map_err(|_| fail("Session history unavailable. Retry after reconnecting."))?;
            for msg in page.messages {
                if let Message::Notice(notice) = &msg
                    && matches!(notice.kind, NoticeKind::Moved { .. })
                {
                    break 'pages;
                }
                let Message::Assistant(step) = msg else {
                    continue;
                };
                for part in step.parts.iter() {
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
                    for item in files {
                        let Some(file) = item["file"].as_str() else {
                            continue;
                        };
                        let path = Path::new(file);
                        let path = path
                            .strip_prefix(dir)
                            .unwrap_or(path)
                            .to_str()
                            .unwrap_or("");
                        let Some(edits) = all.get_mut(path.trim_start_matches("./")) else {
                            continue;
                        };
                        if edits.len() >= 1024 {
                            continue;
                        }
                        if let Some(patch) = item["patch"].as_str() {
                            for part in blocks(patch)?.into_iter().take(1024 - edits.len()) {
                                edits.push(Edit::from_part(&part, step.created));
                            }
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
    Ok(changes
        .into_iter()
        .map(|file| {
            let mut edits = all.remove(&file.path).unwrap_or_default();
            edits.sort_by_key(|e| e.time);
            let origins: Vec<_> = file
                .parts
                .iter()
                .map(|block| {
                    if file.unsupported {
                        return Origin::Review;
                    }
                    if edits.is_empty() {
                        return Origin::Other;
                    }
                    if matches(&edits, block) {
                        Origin::Session
                    } else {
                        Origin::Review
                    }
                })
                .collect();
            let checked = origins.iter().map(|o| *o == Origin::Session).collect();
            Pick {
                file,
                origins,
                checked,
                expanded: false,
            }
        })
        .collect())
}
