//! New files are indivisible. Review their disk bytes, let Git apply clean
//! filters when staging, and compare the resulting object with any prior stage.
use super::super::File;
use super::{
    driver::{Status, command, fail, run},
    selection::{Block, Change, Scratch, base, index_path},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Result},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub(in super::super) struct Added {
    pub path: String,
    pub mode: String,
    pub sha256: String,
    pub size: u64,
    pub opaque: bool,
    pub staged: Option<String>,
}

fn target(dir: &str, path: &str) -> Result<PathBuf> {
    File {
        dir: dir.into(),
        path: path.into(),
    }
    .target()
}

fn fingerprint(path: &Path, limit: usize) -> Result<(String, u64, Option<String>)> {
    let mut source = fs::File::open(path)?;
    let size = source.metadata()?.len();
    let mut digest = Sha256::new();
    let text = if size <= limit as u64 {
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes)?;
        digest.update(&bytes);
        if bytes.contains(&0) {
            None
        } else {
            String::from_utf8(bytes).ok()
        }
    } else {
        io::copy(&mut source, &mut digest)?;
        None
    };
    Ok((format!("{:x}", digest.finalize()), size, text))
}

// Raw records are NUL-delimited, even for paths with spaces or non-ASCII names.
fn entries(
    dir: &str,
    index: Option<&Path>,
    base: &str,
    staged: bool,
) -> Result<Vec<(String, String, String, bool)>> {
    let mut args = vec![
        "diff",
        "--relative",
        "--no-renames",
        "--diff-filter=A",
        "--raw",
        "--no-abbrev",
        "-z",
    ];
    if staged {
        args.push("--cached");
    } else {
        args.extend(["--numstat", "--no-textconv"]);
    }
    args.extend([base, "--", "."]);
    let raw = command(dir, index, &args, None)?;
    let mut fields = raw.split_terminator('\0').peekable();
    let mut out = Vec::new();
    let invalid = || fail(opencode_i18n::t!("ui.git.error.invalidNewFileList"));
    while fields.peek().is_some_and(|s| s.starts_with(':')) {
        let header = fields.next().ok_or_else(invalid)?;
        let mut meta = header.split_whitespace();
        let mode = meta.nth(1).ok_or_else(invalid)?;
        let oid = meta.nth(1).ok_or_else(invalid)?;
        let path = fields.next().ok_or_else(invalid)?;
        out.push((path.to_owned(), mode.to_owned(), oid.to_owned(), false));
    }
    // Git appends numstat after all raw records. Respect .gitattributes even
    // when the raw bytes would also happen to decode as UTF-8.
    if !staged {
        for (path, _, _, binary) in &mut out {
            let stat = fields.next().ok_or_else(invalid)?;
            if stat.splitn(3, '\t').nth(2) != Some(path.as_str()) {
                return Err(invalid());
            }
            *binary = stat.starts_with("-\t-\t");
        }
    }
    Ok(out)
}

pub(super) fn scan(dir: &str, index: &Path, base: &str, files: &mut Vec<Change>) -> Result<()> {
    let staged: HashMap<_, _> = entries(dir, None, base, true)?
        .into_iter()
        .map(|(path, mode, oid, _)| (path, format!("{mode} {oid}")))
        .collect();
    let mut budget = 8 * 1024 * 1024;
    for (path, mode, _, binary) in entries(dir, Some(index), base, false)? {
        if !matches!(mode.as_str(), "100644" | "100755") || path.contains(char::is_control) {
            continue;
        }
        let full = target(dir, &path)?;
        if !full.is_file() {
            continue;
        }
        let (sha256, size, text) =
            fingerprint(&full, if binary { 0 } else { budget.min(1024 * 1024) })?;
        let opaque = binary || text.is_none();
        let new = text.unwrap_or_default();
        budget -= new.len();
        let added = Added {
            path: path.clone(),
            mode: mode.clone(),
            sha256,
            size,
            opaque,
            staged: staged.get(&path).cloned(),
        };
        files.push(Change {
            path,
            before: "000000".into(),
            after: mode,
            parts: vec![Block {
                start: 0,
                at: 0,
                old: String::new(),
                new,
            }],
            unsupported: false,
            added: Some(added),
        });
    }
    Ok(())
}

fn entry(dir: &str, index: &Path, path: &str) -> Result<Option<String>> {
    let raw = command(
        dir,
        Some(index),
        &["ls-files", "--stage", "-z", "--", path],
        None,
    )?;
    if raw.is_empty() {
        return Ok(None);
    }
    let (meta, name) = raw
        .split_once('\t')
        .ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.invalidGitIndexEntry")))?;
    if name.strip_suffix('\0') != Some(path) {
        return Err(fail(opencode_i18n::t!("ui.git.error.fileChangedReviewChanges")));
    }
    Ok(Some(
        meta.strip_suffix(" 0")
            .ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.resolveConflictsFirst")))?
            .to_owned(),
    ))
}

impl Added {
    pub(super) fn image(&self, dir: &str, cache: &rune::ImageCache) -> Option<rune::Image> {
        let path = target(dir, &self.path).ok()?;
        let bytes = fs::read(path).ok()?;
        if format!("{:x}", Sha256::digest(&bytes)) != self.sha256 {
            return None;
        }
        let image = cache.load_scaled(bytes, 1024.0, 2.0);
        image.wait().ok()?;
        Some(image)
    }

    fn verify(&self, dir: &str) -> Result<PathBuf> {
        let path = target(dir, &self.path)?;
        if !path.is_file() || fingerprint(&path, 0)?.0 != self.sha256 {
            return Err(fail(opencode_i18n::t!("ui.git.error.newFileChangedReview")));
        }
        Ok(path)
    }

    pub(super) fn stage(&self, dir: &str, proposed: &Path, restored: &Path) -> Result<()> {
        self.verify(dir)?;
        command(dir, Some(proposed), &["add", "--", &self.path], None)?;
        let got =
            entry(dir, proposed, &self.path)?.ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.unableToStageThe")))?;
        if got.split_whitespace().next() != Some(&self.mode)
            || self.staged.as_ref().is_some_and(|old| *old != got)
        {
            return Err(fail(
                opencode_i18n::t!("ui.git.error.theStagedCopyDiffers"),
            ));
        }
        self.verify(dir)?;
        if entry(dir, restored, &self.path)? != self.staged {
            return Err(fail(opencode_i18n::t!("ui.git.error.stagingChangedReviewChanges")));
        }
        if self.staged.is_none() {
            command(dir, Some(restored), &["add", "--", &self.path], None)?;
            if entry(dir, restored, &self.path)?.as_ref() != Some(&got) {
                return Err(fail(opencode_i18n::t!("ui.git.error.newFileChangedWhile")));
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(super) enum Operation {
    Stage(Added),
    Unstage(Added),
    Trash(Added),
    Restore(Trashed),
}

#[derive(Clone)]
pub(super) struct Trashed {
    pub file: Added,
    location: PathBuf,
}

#[derive(Clone)]
pub(super) enum Notice {
    Confirm(Added),
    Restore(Trashed),
}

impl Operation {
    pub fn perform(self, dir: &str, status: &Status) -> Result<(String, Option<Notice>)> {
        status.verify(dir)?;
        let index = index_path(dir)?;
        let lock = Scratch::lock(&index)?;
        let scratch = Scratch::new(&index);
        let base = base(dir, status)?;
        if index.exists() {
            fs::copy(&index, &scratch.0)?;
        } else {
            command(dir, Some(&scratch.0), &["read-tree", &base], None)?;
        }
        let file = match &self {
            Self::Stage(file) | Self::Unstage(file) | Self::Trash(file) => file,
            Self::Restore(saved) => &saved.file,
        };
        let path = &file.path;
        if !run(dir, &["ls-tree", "-z", &base, "--", path])?.is_empty() {
            return Err(fail(
                opencode_i18n::t!("ui.git.error.thisPathIsAlready"),
            ));
        }
        let previous = entry(dir, &scratch.0, path)?;
        let restoring = matches!(self, Self::Restore(_));
        if (restoring && previous.is_some()) || (!restoring && previous != file.staged) {
            return Err(fail(opencode_i18n::t!("ui.git.error.stagingChangedReviewChanges")));
        }
        let full = if restoring {
            target(dir, path)?
        } else {
            file.verify(dir)?
        };
        let mut notice = None;
        let verb = match &self {
            Self::Stage(_) => {
                command(dir, Some(&scratch.0), &["add", "--", path], None)?;
                file.verify(dir)?;
                opencode_i18n::t!("ui.git.done.staged")
            }
            Self::Unstage(_) | Self::Trash(_) => {
                if let Some(expected) = &previous {
                    command(dir, Some(&scratch.0), &["add", "--", path], None)?;
                    if entry(dir, &scratch.0, path)?.as_ref() != Some(expected) {
                        return Err(fail(
                            opencode_i18n::t!("ui.git.error.stagedCopyDiffersFrom"),
                        ));
                    }
                    command(
                        dir,
                        Some(&scratch.0),
                        &["update-index", "--force-remove", "--", path],
                        None,
                    )?;
                }
                if matches!(self, Self::Trash(_)) {
                    file.verify(dir)?;
                    let location = trash(&full, None)?;
                    notice = Some(Notice::Restore(Trashed {
                        file: file.clone(),
                        location,
                    }));
                    opencode_i18n::t!("ui.git.done.trashed")
                } else {
                    opencode_i18n::t!("ui.git.done.unstaged")
                }
            }
            Self::Restore(saved) => {
                if full.try_exists()? {
                    return Err(fail("A file exists at this path. Move it first."));
                }
                trash(&saved.location, Some(&full))?;
                if file.staged.is_some() {
                    file.verify(dir)?;
                    command(dir, Some(&scratch.0), &["add", "--", path], None)?;
                    if entry(dir, &scratch.0, path)? != file.staged {
                        return Err(fail(
                            opencode_i18n::t!("ui.git.error.fileRestoredOnDisk"),
                        ));
                    }
                }
                opencode_i18n::t!("ui.git.done.restored")
            }
        };
        if file.staged.is_some() || matches!(self, Self::Stage(_)) {
            fs::rename(&scratch.0, &lock.0)?;
            fs::rename(&lock.0, &index)?;
        }
        Ok((format!("{verb} · {path}"), notice))
    }
}

#[cfg(target_os = "macos")]
fn trash(path: &Path, restore: Option<&Path>) -> Result<PathBuf> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = |p: &Path| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
    let manager = NSFileManager::defaultManager();
    let source = url(path);
    if let Some(dest) = restore {
        manager
            .moveItemAtURL_toURL_error(&source, &url(dest))
            .map_err(|e| fail(&e.to_string()))?;
        return Ok(dest.to_owned());
    }
    let mut result = None;
    manager
        .trashItemAtURL_resultingItemURL_error(&source, Some(&mut result))
        .map_err(|e| fail(&e.to_string()))?;
    result
        .and_then(|u| u.path())
        .map(|p| PathBuf::from(p.to_string()))
        .ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.openTrashInFinder")))
}
#[cfg(not(target_os = "macos"))]
fn trash(_: &Path, _: Option<&Path>) -> Result<PathBuf> {
    Err(fail(opencode_i18n::t!("ui.git.error.trashRequiresMacos")))
}
