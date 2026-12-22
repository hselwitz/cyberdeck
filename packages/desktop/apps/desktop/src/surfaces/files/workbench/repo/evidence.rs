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
use std::{
    collections::{HashMap, HashSet},
    io::Result,
    path::Path,
};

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
    /// A tool's patch, rather than a save from the editor. Only saves are stored.
    #[serde(skip)]
    agent: bool,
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
            agent: true,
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
        agent: false,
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
    /// The blocks a tool touched last, rather than the editor.
    pub agent: Vec<bool>,
    pub checked: Vec<bool>,
    ids: Vec<Hash>,
}
impl Pick {
    pub fn counts(&self, scope: &Scope) -> (usize, usize) {
        if self.file.unsupported {
            return (0, 0);
        }
        self.checked
            .iter()
            .zip(&self.origins)
            .filter(|(_, origin)| scope.includes(**origin))
            .fold((0, 0), |(n, total), (checked, _)| {
                (n + usize::from(*checked), total + 1)
            })
    }

    pub fn selected(&self, scope: &Scope) -> Option<Change> {
        if self.counts(scope).0 == 0 {
            return None;
        }
        let mut file = self.file.clone();
        file.parts = file
            .parts
            .into_iter()
            .zip(self.checked.iter().zip(&self.origins))
            .filter_map(|(p, (yes, origin))| (*yes && scope.includes(*origin)).then_some(p))
            .collect();
        Some(file)
    }
}

// Keep only the checked identities when leaving a session. An empty set
// records a deliberate "clear all", distinct from a first review.
pub(super) struct Checks(HashSet<(Hash, bool)>);

impl Checks {
    pub(super) fn capture(files: &[Pick], scope: &Scope) -> Self {
        Self(
            files
                .iter()
                .flat_map(|pick| {
                    pick.ids.iter().enumerate().filter_map(move |(i, id)| {
                        pick.checked[i].then_some((*id, scope.includes(pick.origins[i])))
                    })
                })
                .collect(),
        )
    }

    // Reconcile a live refresh and a resumed review identically. A previously
    // hidden check must never turn into a visible one on an attribution change.
    pub(super) fn restore(mut self, files: &mut [Pick], scope: &Scope) -> bool {
        for pick in files {
            for (i, yes) in pick.checked.iter_mut().enumerate() {
                *yes = !pick.file.unsupported
                    && self
                        .0
                        .remove(&(pick.ids[i], scope.includes(pick.origins[i])));
            }
        }
        !self.0.is_empty()
    }
}

/// The newest of the edits that made `part`, when together they account for all of it.
fn matches<'a>(edits: &'a [Edit], part: &Block) -> Option<&'a Edit> {
    let expected = hash(&part.old);
    let mut newest = None;
    let mut after = hash(&part.new);
    let mut line = part.at;
    for edit in edits.iter().rev() {
        if edit.to != line && edit.line != part.start {
            continue;
        }
        if edit.after != after {
            return None;
        }
        newest = newest.or(Some(edit));
        if edit.before == expected {
            return newest;
        }
        // Empty text has no identity to chain a deletion to an unrelated insertion.
        if edit.before == hash("") {
            return None;
        }
        after = edit.before;
        line = edit.line;
    }
    None
}

// Git represents a new file as one insertion. Starting with that exact file,
// undo only this session's changes, newest first, until its creation is reached.
// Line fingerprints let us include editor saves without storing source text.
enum History<'a> {
    Blocks(Vec<Edit>),
    Added {
        text: &'a str,
        added: &'a super::additions::Added,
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
    fn creation(&mut self, sha256: &str) {
        if let Self::Added { added, lines, .. } = self {
            *self = Self::Done(if lines.is_none() && added.sha256 == sha256 {
                Origin::Session
            } else {
                Origin::Review
            });
        }
    }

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
            Self::Added { added, .. } if added.opaque => *self = Self::Done(Origin::Review),
            Self::Added {
                text, saves, lines, ..
            } => {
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

    /// Where each block came from, and whether a tool touched it last.
    fn origins(self, file: &Change) -> Vec<(Origin, bool)> {
        let mut edits = match self {
            Self::Done(origin) => return vec![(origin, false); file.parts.len()],
            Self::Added { added, .. } if added.opaque => return vec![(Origin::Review, false)],
            Self::Added { lines: Some(_), .. } => return vec![(Origin::Review, false)],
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
                    return (Origin::Other, false);
                }
                matches(&edits, part).map_or((Origin::Review, false), |edit| (Origin::Session, edit.agent))
            })
            .collect()
    }
}

pub(super) enum Matches {
    Available(Vec<Pick>),
    Unavailable(Vec<Pick>),
}

pub(super) async fn collect(
    server: &Server,
    session: &str,
    dir: &str,
    changes: Vec<Change>,
) -> Result<Matches> {
    let mut all = HashMap::new();
    let mut available = true;
    if !session.starts_with('/') && !changes.is_empty() {
        for file in &changes {
            let mut saves = saved(&key(session, dir, &file.path));
            let history = match (file.parts.as_slice(), &file.added) {
                ([part], Some(added)) => History::Added {
                    added,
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
        let media = changes.iter().any(|file| file.added.is_some());
        let mut query = "order=desc".to_owned();
        'pages: loop {
            let url = format!("/api/session/{session}/message?limit=50&{query}");
            let result = if media {
                server
                    .read_message_page_within(
                        &url,
                        true,
                        false,
                        std::time::Duration::from_secs(30),
                        media_page,
                    )
                    .await
                    .map(|(page, _)| page)
            } else {
                server
                    .read_message_page(&url, true, false)
                    .await
                    .map(|(page, _)| (page, HashMap::new()))
            };
            let Ok((page, mut created)) = result else {
                // Partial history cannot establish attribution. Offer the full patch for manual review.
                all.clear();
                available = false;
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
                if let Message::Notice(notice) = &msg
                    && let Some(files) = created.remove(&notice.id)
                {
                    for item in files {
                        let path = Path::new(&item.file);
                        let path = path.strip_prefix(dir).unwrap_or(path);
                        if let Some(history) = path.to_str().and_then(|path| all.get_mut(path)) {
                            history.creation(&item.sha256);
                        }
                    }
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
                        if item["status"] == "added"
                            && let Some(digest) = item["sha256"].as_str()
                        {
                            history.creation(digest);
                        } else if let Some(patch) = item["patch"].as_str() {
                            let Ok(parts) = blocks(patch) else {
                                all.clear();
                                available = false;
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
    let files = changes
        .into_iter()
        .zip(origins)
        .map(|(file, origins)| {
            let (origins, agent): (Vec<_>, Vec<_>) = origins.into_iter().unzip();
            let checked = origins.iter().map(|o| *o == Origin::Session).collect();
            // Compute identities off the UI thread. Use the HEAD position:
            // an unrelated insertion can shift the working-tree line.
            let prefix = Sha256::new()
                .chain_update(&file.before)
                .chain_update(&file.after)
                .chain_update(&file.path)
                .chain_update(file.added.as_ref().map_or("", |f| f.sha256.as_str()))
                .chain_update([0]);
            let ids = file
                .parts
                .iter()
                .map(|part| {
                    let hash = prefix
                        .clone()
                        .chain_update(part.start.to_le_bytes())
                        .chain_update(part.old.len().to_le_bytes())
                        .chain_update(&part.old)
                        .chain_update(&part.new)
                        .finalize();
                    hash[..16].try_into().unwrap()
                })
                .collect();
            Pick {
                file,
                origins,
                agent,
                checked,
                ids,
            }
        })
        .collect();
    Ok(if available {
        Matches::Available(files)
    } else {
        Matches::Unavailable(files)
    })
}

// The timeline reduces media job notices to their titles. Extract just the
// output fingerprints from the same response before that projection.
#[derive(Deserialize)]
struct Created {
    file: String,
    sha256: String,
}
type Creations = HashMap<String, Vec<Created>>;

fn media_page(
    bytes: &[u8],
) -> std::result::Result<(opencode_kit::model::WireMessagePage, Creations), serde_json::Error> {
    #[derive(Deserialize)]
    struct Page {
        data: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        id: String,
        r#type: String,
        metadata: Option<serde_json::Value>,
    }
    let messages = opencode_kit::model::parse_wire_page(bytes)?;
    let mut created = HashMap::new();
    if messages
        .messages
        .iter()
        .any(|m| matches!(m,Message::Notice(n) if matches!(n.kind,NoticeKind::Job{..})))
    {
        if let Ok(page) = serde_json::from_slice::<Page>(bytes) {
            for item in page.data {
                if item.r#type == "synthetic"
                    && let Some(mut meta) = item.metadata
                    && matches!(
                        meta["source"].as_str(),
                        Some("generate_image" | "generate_video")
                    )
                    && meta["state"] == "completed"
                    && let Some(files) = meta.get_mut("created")
                    && let Ok(files) = serde_json::from_value(files.take())
                {
                    created.insert(item.id, files);
                }
            }
        }
    }
    Ok((messages, created))
}
