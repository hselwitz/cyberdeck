//! Local Git operations. Every invocation is off the Rune thread, scoped to the checkout.
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{Error, Read, Result, Write},
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn fail(message: &str) -> Error {
    Error::other(message.to_owned())
}

pub(super) fn run(dir: &str, args: &[&str]) -> Result<String> {
    command(dir, None, args, None)
}

pub(super) fn command(
    dir: &str,
    index: Option<&Path>,
    args: &[&str],
    input: Option<&str>,
) -> Result<String> {
    let mut cmd = Command::new("/usr/bin/git");
    cmd.current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .args([
            "--no-pager",
            "--literal-pathspecs",
            "--no-optional-locks",
            "-c",
            "color.ui=false",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = index {
        cmd.env("GIT_INDEX_FILE", path);
    }
    let mut child = cmd.spawn()?;
    let mut data = Vec::new();
    let mut err = Vec::new();
    const LIMIT: u64 = 8 * 1024 * 1024;
    let stderr = child.stderr.take().unwrap();
    let output = child.stdout.take().unwrap();
    let status = std::thread::scope(|scope| -> Result<_> {
        let reader = scope.spawn(|| stderr.take(65536).read_to_end(&mut err));
        let write = child
            .stdin
            .take()
            .zip(input)
            .map(|(mut sink, body)| scope.spawn(move || sink.write_all(body.as_bytes())));
        let count = output.take(LIMIT).read_to_end(&mut data);
        let status = child.wait()?;
        reader.join().unwrap()?;
        if count? as u64 == LIMIT {
            return Err(fail(opencode_i18n::t!("ui.git.error.gitOutputExceedsThe")));
        }
        if status.success()
            && let Some(task) = write
        {
            task.join().unwrap()?;
        }
        Ok(status)
    })?;
    if !status.success() {
        let msg = String::from_utf8_lossy(&err);
        let detail = msg
            .lines()
            .filter(|line| !line.contains("://"))
            .take(6)
            .collect::<Vec<_>>()
            .join(" ");
        return Err(if detail.is_empty() {
            Error::other(opencode_i18n::t!("ui.git.error.commandFailed", command = args[0]))
        } else {
            Error::other(detail)
        });
    }
    String::from_utf8(data)
        .map_err(|_| fail(opencode_i18n::t!("ui.git.error.gitReturnedNonUtf")))
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Status {
    pub branch: String,
    pub head: String,
    pub upstream: String,
    pub ahead: usize,
    pub behind: usize,
    pub changed: usize,
    pub conflicts: bool,
    worktree: u64,
}

impl Status {
    pub fn read(dir: &str) -> Result<Self> {
        let raw = run(
            dir,
            &[
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=all",
                "--no-renames",
            ],
        )?;
        // A second edit to an already dirty file leaves porcelain unchanged.
        // Sample only the listed paths, off the UI thread, for missed watcher events.
        let root = Path::new(dir);
        let root = if root.join(".git").exists() {
            root.to_owned()
        } else {
            run(dir, &["rev-parse", "--show-toplevel"])?
                .trim_end_matches('\n')
                .into()
        };
        let mut worktree = DefaultHasher::new();
        raw.hash(&mut worktree);
        let mut s = Self::default();
        for line in raw.split('\0').filter(|l| !l.is_empty()) {
            if let Some(v) = line.strip_prefix("# branch.oid ") {
                if v != "(initial)" {
                    s.head = v.into()
                }
            } else if let Some(v) = line.strip_prefix("# branch.head ") {
                if v != "(detached)" {
                    s.branch = v.into()
                }
            } else if let Some(v) = line.strip_prefix("# branch.upstream ") {
                s.upstream = v.into()
            } else if let Some(v) = line.strip_prefix("# branch.ab ")
                && let Some((a, b)) = v.split_once(" -")
            {
                s.ahead = a.trim_start_matches('+').parse().unwrap_or_default();
                s.behind = b.parse().unwrap_or_default();
            } else if !line.starts_with('#') {
                s.changed += 1;
                s.conflicts |= line.starts_with("u ");
                // Porcelain v2 with --no-renames and -z leaves paths unquoted.
                let path = line
                    .strip_prefix("? ")
                    .or_else(|| line.strip_prefix("1 ")?.splitn(8, ' ').nth(7));
                if let Some(path) = path
                    && let Ok(meta) = root.join(path).symlink_metadata()
                {
                    meta.len().hash(&mut worktree);
                    meta.modified().ok().hash(&mut worktree);
                }
            }
        }
        s.worktree = worktree.finish();
        Ok(s)
    }

    pub fn verify(&self, dir: &str) -> Result<()> {
        let now = Self::read(dir)?;
        if (now.head, now.branch, now.upstream)
            != (
                self.head.clone(),
                self.branch.clone(),
                self.upstream.clone(),
            )
        {
            return Err(fail(
                opencode_i18n::t!("ui.git.error.branchOrHeadChanged"),
            ));
        }
        if now.conflicts {
            return Err(fail(opencode_i18n::t!("ui.git.error.resolveConflictsInThis")));
        }
        Ok(())
    }

    fn destination(&self, dir: &str) -> Result<(String, String)> {
        if self.branch.is_empty() {
            return Err(fail(opencode_i18n::t!("ui.git.error.switchToABranch")));
        }
        let names = run(dir, &["remote"])?;
        if self.upstream.is_empty() {
            let remote = names
                .lines()
                .find(|name| *name == "origin")
                .or_else(|| (names.lines().count() == 1).then(|| names.trim()))
                .filter(|name| !name.is_empty() && !name.starts_with('-'))
                .ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.setAnUpstreamIn")))?;
            return Ok((remote.into(), self.branch.clone()));
        }
        let info = run(
            dir,
            &[
                "for-each-ref",
                "--format=%(upstream:remotename)%00%(upstream:remoteref)",
                &format!("refs/heads/{}", self.branch),
            ],
        )?;
        let (remote, target) = info
            .trim_end()
            .split_once("\0refs/heads/")
            .ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.checkThisBranchsUpstream")))?;
        if remote.starts_with('-') || !names.lines().any(|r| r == remote) {
            return Err(fail(opencode_i18n::t!("ui.git.error.upstreamRemoteIsMissing")));
        }
        Ok((remote.into(), target.into()))
    }

    pub fn fetch(&self, dir: &str) -> Result<String> {
        let (remote, _) = self.destination(dir)?;
        run(dir, &["fetch", "--no-tags", &remote])?;
        Ok(format!("Fetched {remote}"))
    }

    pub fn pull(&self, dir: &str) -> Result<String> {
        self.verify(dir)?;
        if Self::read(dir)?.changed != 0 {
            return Err(fail(opencode_i18n::t!("ui.git.error.commitOrSetAside")));
        }
        if self.upstream.is_empty() {
            return Err(fail(opencode_i18n::t!("ui.git.error.publishThisBranchFirst")));
        }
        let (remote, target) = self.destination(dir)?;
        run(
            dir,
            &[
                "pull",
                "--ff-only",
                "--no-rebase",
                "--no-autostash",
                &remote,
                &format!("refs/heads/{target}"),
            ],
        )?;
        Ok(format!("Pulled {}", self.upstream))
    }

    pub fn switch(&self, dir: &str, branch: &Branch) -> Result<String> {
        self.verify(dir)?;
        if branch.name.starts_with('-') || branch.name.starts_with("@{") || branch.name.is_empty() {
            return Err(fail(opencode_i18n::t!("ui.git.error.chooseAValidBranch")));
        }
        run(
            dir,
            &["check-ref-format", &format!("refs/heads/{}", branch.name)],
        )?;
        if branch.kind != Kind::New && Self::read(dir)?.changed != 0 {
            return Err(fail(
                opencode_i18n::t!("ui.git.error.commitOrSetAside2"),
            ));
        }
        match branch.kind {
            Kind::New => run(dir, &["switch", "-c", &branch.name])?,
            Kind::Local => run(dir, &["switch", "--no-guess", &branch.name])?,
            Kind::Remote => run(
                dir,
                &[
                    "switch",
                    "--track",
                    &format!("refs/remotes/{}", branch.name),
                ],
            )?,
        };
        Ok(format!("Switched to {}", branch.name))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Local,
    Remote,
    New,
}
#[derive(Clone)]
pub(super) struct Branch {
    pub name: String,
    pub kind: Kind,
}
pub(super) fn branches(dir: &str) -> Result<Vec<Branch>> {
    let raw = run(
        dir,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%00%(symref)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    Ok(raw
        .lines()
        .filter_map(|line| {
            let r = line.strip_suffix('\0')?;
            if let Some(name) = r.strip_prefix("refs/heads/") {
                return Some(Branch {
                    name: name.into(),
                    kind: Kind::Local,
                });
            }
            Some(Branch {
                name: r.strip_prefix("refs/remotes/")?.into(),
                kind: Kind::Remote,
            })
        })
        .collect())
}

#[derive(Clone, PartialEq)]
pub(super) struct Entry {
    pub id: String,
    pub subject: String,
    pub by: String,
}
pub(super) fn log(dir: &str, rev: &str, offset: usize) -> Result<Vec<Entry>> {
    if rev.is_empty() {
        return Ok(vec![]);
    }
    let raw = run(
        dir,
        &[
            "log",
            "--no-show-signature",
            "--format=%H%x00%an · %as%x00%s",
            "-50",
            &format!("--skip={offset}"),
            rev,
            "--",
        ],
    )?;
    entries(&raw)
}
fn entries(raw: &str) -> Result<Vec<Entry>> {
    raw.lines()
        .map(|l| {
            let mut fields = l.splitn(3, '\0');
            let mut next = || {
                fields
                    .next()
                    .map(str::to_owned)
                    .ok_or_else(|| fail(opencode_i18n::t!("ui.git.error.cannotParseGitHistory")))
            };
            Ok(Entry {
                id: next()?,
                by: next()?,
                subject: next()?,
            })
        })
        .collect()
}
pub(super) fn show(dir: &str, id: &str) -> Result<String> {
    run(
        dir,
        &[
            "show",
            "--format=%B",
            "--first-parent",
            "--stat",
            "--patch",
            "--no-ext-diff",
            "--no-textconv",
            "--unified=2",
            id,
            "--",
        ],
    )
}

#[derive(Clone)]
pub(super) struct Push {
    pub remote: String,
    pub target: String,
    pub old: String,
    pub commits: Vec<Entry>,
}
impl Push {
    pub fn preview(dir: &str, s: &Status) -> Result<Self> {
        s.verify(dir)?;
        if s.head.is_empty() {
            return Err(fail(opencode_i18n::t!("ui.git.error.createACommitBefore")));
        }
        let (remote, target) = s.destination(dir)?;
        // An explicit target keeps push.default and additional configured refspecs out of the preview.
        let urls = run(dir, &["remote", "get-url", "--push", "--all", &remote])?;
        if urls.lines().count() != 1 || urls != run(dir, &["remote", "get-url", &remote])? {
            return Err(fail(
                opencode_i18n::t!("ui.git.error.thisRemoteUsesA"),
            ));
        }
        let old = remote_head(dir, &remote, &target)?;
        let format = "--format=%H%x00%an · %as%x00%s";
        let raw = if old.is_empty() {
            if !s.upstream.is_empty() {
                return Err(fail(
                    opencode_i18n::t!("ui.git.error.remoteBranchNoLonger"),
                ));
            }
            run(dir, &["fetch", "--no-tags", &remote])?;
            run(
                dir,
                &[
                    "log",
                    "--no-show-signature",
                    format,
                    &s.head,
                    "--not",
                    &format!("--remotes={remote}"),
                    "--",
                ],
            )?
        } else {
            if s.upstream.is_empty() {
                return Err(fail(
                    opencode_i18n::t!("ui.git.error.thatBranchAlreadyExists"),
                ));
            }
            run(
                dir,
                &[
                    "fetch",
                    "--no-tags",
                    &remote,
                    &format!("refs/heads/{target}"),
                ],
            )?;
            if run(dir, &["merge-base", "--is-ancestor", &old, &s.head]).is_err() {
                return Err(fail(
                    opencode_i18n::t!("ui.git.error.remoteIsAheadOr"),
                ));
            }
            run(
                dir,
                &[
                    "log",
                    "--no-show-signature",
                    format,
                    &format!("{old}..{}", &s.head),
                    "--",
                ],
            )?
        };
        Ok(Self {
            remote,
            target,
            old,
            commits: entries(&raw)?,
        })
    }
    pub fn send(&self, dir: &str, s: &Status) -> Result<String> {
        s.verify(dir)?;
        if s.destination(dir)? != (self.remote.clone(), self.target.clone())
            || remote_head(dir, &self.remote, &self.target)? != self.old
        {
            return Err(fail(
                opencode_i18n::t!("ui.git.error.pushDestinationChangedReview"),
            ));
        }
        let spec = format!("{}:refs/heads/{}", s.head, self.target);
        run(dir, &["push", "--no-follow-tags", &self.remote, &spec])?;
        if self.old.is_empty() {
            let reference = format!("{}/{}", self.remote, self.target);
            run(dir, &["branch", "--set-upstream-to", &reference, &s.branch])
                .map_err(|_| fail(opencode_i18n::t!("ui.git.error.publishedSetTheUpstream")))?;
        }
        Ok(format!("Pushed to {}/{}", self.remote, self.target))
    }
}

fn remote_head(dir: &str, remote: &str, target: &str) -> Result<String> {
    let line = run(
        dir,
        &[
            "ls-remote",
            "--heads",
            remote,
            &format!("refs/heads/{target}"),
        ],
    )?;
    Ok(line
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string())
}
