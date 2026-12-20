//! Read-only Git queries. Reverts operate on verified working text and never write to the index.
use super::File;
use std::io::{Error, Read, Result};
use std::process::{Command, Stdio};

fn git(dir: &str, args: &[&str]) -> Result<String> {
    let mut child = Command::new("/usr/bin/git")
        .current_dir(dir)
        .args([
            "--no-pager",
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()?;
    let mut data = Vec::new();
    const MAX: u64 = 2 * 1024 * 1024;
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(MAX)
        .read_to_end(&mut data);
    let status = child.wait()?;
    if read? as u64 >= MAX {
        return Err(Error::other("Too much data to display"));
    }
    if !status.success() {
        return Err(Error::other("Git could not read this checkout"));
    }
    String::from_utf8(data).map_err(|_| Error::other("Only UTF-8 content can be reviewed"))
}

use rune_kit::diff::{FileDiff, LineKind, Side, parse};
use std::ops::Range;

#[derive(Clone, PartialEq)]
pub(super) struct Block {
    pub old: Range<usize>,
    pub new: Range<usize>,
    lines: Vec<(LineKind, String, bool)>,
}

// A Git hunk can contain several independent edits separated by context.
pub(super) fn blocks(diff: &FileDiff) -> Vec<Block> {
    let mut result = Vec::new();
    for h in &diff.hunks {
        let mut old = h.first(Side::Old).saturating_sub(1) as usize;
        let mut new = h.first(Side::New).saturating_sub(1) as usize;
        for lines in h.lines.split(|l| l.kind == LineKind::Context) {
            if !lines.is_empty() {
                let start = (old, new);
                let lines = lines
                    .iter()
                    .map(|line| {
                        old += usize::from(line.kind == LineKind::Removed);
                        new += usize::from(line.kind == LineKind::Added);
                        (line.kind, line.text.clone(), line.no_newline)
                    })
                    .collect();
                result.push(Block {
                    old: start.0..old,
                    new: start.1..new,
                    lines,
                });
            }
            old += 1;
            new += 1;
        }
    }
    result
}

pub(super) struct Replacement {
    pub prior: Option<String>,
    pub next: String,
    pub executable: bool,
}

fn offsets(text: &str) -> Vec<usize> {
    let mut offsets = vec![0];
    for line in text.split_inclusive('\n') {
        offsets.push(offsets.last().unwrap() + line.len());
    }
    offsets
}

impl Block {
    // The Git scan and server diff arrive independently. Never bind a
    // checkbox to a different edit that happened to land on the same line.
    pub(super) fn matches_patch(&self, at: usize, old: &str, new: &str) -> bool {
        if self.new.start != at {
            return false;
        }
        let matches = |kind, text: &str| {
            let mut expected = text.split_inclusive('\n');
            self.lines
                .iter()
                .filter(|(k, _, _)| *k == kind)
                .all(|(_, line, no_newline)| {
                    expected.next().is_some_and(|part| {
                        let body = part.strip_suffix('\n').unwrap_or(part);
                        *no_newline != part.ends_with('\n')
                            && (body == line || body.strip_suffix('\r') == Some(line))
                    })
                })
                && expected.next().is_none()
        };
        matches(LineKind::Removed, old) && matches(LineKind::Added, new)
    }

    pub(super) fn present_in(&self, blocks: &[Self]) -> bool {
        blocks
            .binary_search_by_key(&self.new.start, |other| other.new.start)
            .is_ok_and(|i| self.matches(&blocks[i]))
    }

    fn matches(&self, other: &Self) -> bool {
        self.new == other.new && self.lines == other.lines
    }
}

impl File {
    pub(super) fn unstaged(&self) -> Result<Vec<Block>> {
        self.target()?;
        let raw = git(
            &self.dir,
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--no-renames",
                "--unified=3",
                "--",
                &self.path,
            ],
        )?;
        Ok(parse(&raw).first().map(blocks).unwrap_or_default())
    }

    pub(super) fn undo(&self, shown: &[Block], selected: Option<usize>) -> Result<Replacement> {
        self.target()?;
        let run = |args: &[&str]| git(&self.dir, args);
        let entry = run(&["ls-files", "-s", "-z", "--", &self.path])?;
        if !entry.starts_with("100")
            || !entry
                .split_once('\t')
                .is_some_and(|(meta, _)| meta.ends_with(" 0"))
            || entry.matches('\0').count() != 1
        {
            return Err(Error::other(
                "Only tracked, unconflicted text files can be restored.",
            ));
        }
        let index = run(&["show", &format!(":./{}", self.path)])?;
        let prior = match self.read() {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mismatch =
            || Error::other("This change is staged or out of date. Check the latest diff.");
        let fresh = self.unstaged()?;
        let mut next = prior.clone().unwrap_or_default();
        let old = offsets(&index);
        let new = offsets(&next);
        let mut rebuilt = String::with_capacity(index.len());
        let mut pos = 0;
        let mut partial = None;
        for b in &fresh {
            if b.old.end >= old.len() || b.new.end >= new.len() || new[b.new.start] < pos {
                return Err(mismatch());
            }
            let restore = &index[old[b.old.start]..old[b.old.end]];
            let range = new[b.new.start]..new[b.new.end];
            rebuilt.push_str(&next[pos..range.start]);
            rebuilt.push_str(restore);
            pos = range.end;
            // Earlier staged lines can shift old-side numbers. The working-tree
            // position and both sides' text must still match the visible edit.
            if let Some(i) = selected
                && let Some(target) = shown.get(i)
                && target.matches(b)
            {
                partial = Some((range, restore));
            }
        }
        rebuilt.push_str(&next[pos..]);
        if rebuilt != index
            || fresh.is_empty()
            || run(&["ls-files", "-s", "-z", "--", &self.path])? != entry
        {
            return Err(mismatch());
        }
        if selected.is_some() {
            let (range, text) = partial.ok_or_else(mismatch)?;
            next.replace_range(range, text);
        } else {
            if shown != fresh {
                return Err(mismatch());
            }
            next = index;
        }
        Ok(Replacement {
            prior,
            next,
            executable: entry.starts_with("100755"),
        })
    }
}
