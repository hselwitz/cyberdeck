mod added;
pub(crate) use added::preview;
pub(in super::super) use added::{actions, added};
mod commit;
use super::super::{LABEL, META, changes, chip, primary};
use super::{
    Action, App, El, Entry, Page, Pal, Phase, Scope, Selection, Status, TextEdit, Tx,
    driver::{Branch, Kind},
    edit, start, state,
};
pub(in super::super) use commit::{block_checkbox, file_checkbox};
pub(crate) use commit::toggle_path;
pub(super) use commit::uncommittable;
use opencode_feature_panels::PanelViewCtx;
use opencode_i18n::{plural, t};
use opencode_ui::{focus::FocusExt, panel_chrome};
use rune::{col, el, icon, row, spacer, text};
use rune_theme_opencode::icons;
use session_view::scroller::scroller;

fn command(p: &Pal, key: &str, title: &str, prominent: bool, action: Action) -> El {
    let button = if prominent {
        primary(p, key, title)
    } else {
        chip(p, key, title, false)
    };
    button.on_press(move |s: &mut App, tx: &mut Tx| start(s, action.clone(), tx))
}

fn tab(p: &Pal, key: &str, title: &str, selected: bool) -> El {
    row()
        .key(key)
        .role("tab")
        .checked(selected)
        .label(title)
        .focus_inset(p)
        .h(34.0)
        .px(9.0)
        .center_y()
        .hover(p.hover)
        .press(p.pressed)
        .child(
            text(title.to_owned())
                .font(LABEL)
                .color(if selected { p.text } else { p.muted }),
        )
        .children(selected.then(|| {
            crate::view::graphite::return_bar(p)
                .pin(Some(9.0), None, None, Some(-5.0))
                .inert()
        }))
}

fn band(p: &Pal) -> El {
    row()
        .w_full()
        .h(34.0)
        .center_y()
        .gap(3.0)
        .px(6.0)
        .fill(p.layer1)
}
fn rule(p: &Pal) -> El {
    el().h(1.0).w_full().fill(p.border_muted)
}
fn note(p: &Pal, title: &str) -> El {
    text(title.to_string())
        .font(LABEL)
        .color(p.muted)
        .wrap()
        .w_full()
        .padding(9.0)
}
fn list(p: &Pal, key: &str, rows: El) -> El {
    scroller(key).build::<App>(
        p,
        col().w_full().grow(1.0).min_h(0.0),
        rows.w_full().pb(10.0),
    )
}

fn branch(p: &Pal, status: &Status) -> El {
    let name = if status.branch.is_empty() {
        t!(
            "ui.git.detached",
            head = status.head.chars().take(8).collect::<String>()
        )
    } else {
        status.branch.clone()
    };
    let upstream = if status.upstream.is_empty() {
        t!("ui.git.noUpstream")
    } else {
        &status.upstream
    };
    row()
        .key("deck-branch")
        .role("button")
        .label(t!("ui.git.branches", name = name))
        .help(t!(
            "ui.git.branchHelp",
            name = name,
            upstream = upstream,
            ahead = status.ahead,
            behind = status.behind
        ))
        .shrink()
        .min_w(0.0)
        .max_w(220.0)
        .h(27.0)
        .px(6.0)
        .center_y()
        .gap(6.0)
        .radius(5.0)
        .focus_inset(p)
        .hover(p.hover)
        .child(icon(&icons::BRANCH, 15.0).color(p.icon_muted))
        .child(
            text(name)
                .font(LABEL)
                .color(p.text)
                .shrink()
                .min_w(0.0)
                .truncate_fade(),
        )
        .child(icon(&icons::CHEVRON_DOWN, 12.0).color(p.icon_muted))
}

// Only the sync steps that would do something: pull when the upstream is
// ahead, push when there is something to send, publish when there is no
// upstream yet. Fetch is always there to learn what changed.
fn sync(p: &Pal, status: &Status, head: El) -> El {
    let mut head = head.child(command(p, "deck-fetch", t!("ui.git.fetch"), false, Action::Fetch));
    if !status.upstream.is_empty() && status.behind > 0 {
        head = head.child(
            command(
                p,
                "deck-pull",
                &t!("ui.git.pull", count = status.behind),
                false,
                Action::Pull,
            )
            .help(t!("ui.git.pullHelp")),
        );
    }
    if status.upstream.is_empty() || status.ahead > 0 {
        head = head.child(
            command(
                p,
                "deck-push",
                &if status.upstream.is_empty() {
                    t!("ui.git.publish").to_owned()
                } else {
                    t!("ui.git.push", count = status.ahead)
                },
                false,
                Action::Preview,
            )
            .help(t!("ui.git.pushHelp")),
        );
    }
    head
}

pub(in super::super) fn panel(s: &App, p: &Pal, ctx: &PanelViewCtx<'_>, dir: &str) -> El {
    let repo = state(s);
    if repo.dir == dir
        && repo.session == ctx.session_id
        && let Phase::Running(_, label) = repo.phase
    {
        return col().grow(1.0).w_full().center().child(
            row()
                .role("status")
                .label(label)
                .center_y()
                .gap(8.0)
                .child(crate::view::graphite::return_bar(p))
                .child(text(label).font(LABEL).color(p.muted)),
        );
    }
    let Some(status) = repo
        .status
        .as_ref()
        .filter(|_| repo.dir == dir && repo.session == ctx.session_id)
    else {
        return changes::panel(s, p, ctx, dir);
    };
    let mut panel = col().w_full().grow(1.0).min_h(0.0);
    let review = matches!(repo.page, Page::Review);
    let git = review
        && s.kernel
            .slots
            .get(&crate::review::REVIEW)
            .sessions
            .get(ctx.session_id)
            .is_some_and(|sr| sr.mode == crate::review::ChangeMode::Git);
    let title = match &repo.selection {
        Selection::Ready {
            scope: Scope::Session(view),
            ..
        } if git => t!(
            "ui.git.changesOf",
            shown = view.root_count,
            count = status.changed
        ),
        _ => t!("ui.git.changes", count = status.changed),
    };
    // One band: what you are looking at on the left, where it goes on the right.
    let mut tabs = band(p)
        .key("deck-git-tabs")
        .child(tab(p, "deck-git-review", &title, review).on_press(
            move |s: &mut App, tx: &mut Tx| {
                if !review {
                    super::review(s);
                    super::refresh(s);
                    tx.instant();
                }
            },
        ))
        .child(
            tab(
                p,
                "deck-history",
                t!("ui.git.history"),
                matches!(repo.page, Page::History { .. } | Page::Detail { .. }),
            )
            .on_press(|s: &mut App, tx: &mut Tx| start(s, Action::History(0), tx)),
        );
    if git && !repo.session.starts_with('/') {
        match &repo.selection {
            Selection::Ready { files, scope, .. }
                if !matches!(scope, Scope::HistoryUnavailable) =>
            {
                tabs = tabs.child(commit::filter_button(p, files, scope));
            }
            Selection::Pending if matches!(repo.phase, Phase::Matching(_)) => {
                tabs = tabs.child(text(t!("ui.git.matching")).font(META).color(p.muted));
            }
            _ => {}
        }
    }
    // The window's header names the branch and opens this same list.
    let named = crate::view::chrome().workspace_header();
    let tabs = tabs.child(spacer()).children((!named).then(|| {
        branch(p, status).on_press(|s: &mut App, tx: &mut Tx| start(s, Action::Branches, tx))
    }));
    panel = panel.child(sync(p, status, tabs)).child(rule(p));
    if let Some(label) = &repo.error {
        panel = panel.child(
            row()
                .w_full()
                .px(8.0)
                .center_y()
                .child(
                    text(label.clone())
                        .font(LABEL)
                        .color(p.warning)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .py(6.0),
                )
                .child(chip(p, "deck-git-dismiss", t!("common.dismiss"), false).on_press(
                    |s: &mut App, tx: &mut Tx| {
                        edit(s).error = None;
                        tx.instant()
                    },
                )),
        );
    }
    if git
        && matches!(repo.page, Page::Review)
        && let Some(notice) = &repo.notice
    {
        panel = panel.child(added::notice(p, notice));
    }
    let body = match &repo.page {
        Page::Review => {
            if git
                && let Selection::Ready {
                    scope,
                    files,
                } = &repo.selection
            {
                if matches!(scope, Scope::Session(sr) if sr.listed.is_empty()) {
                    return panel.child(
                        col()
                            .grow(1.0)
                            .w_full()
                            .center()
                            .child(
                                text(t!("ui.git.noSessionEdits"))
                                    .font(LABEL)
                                    .color(p.muted),
                            )
                            .child(chip(p, "deck-all", t!("ui.git.showAll"), true).on_press(
                                |s: &mut App, tx: &mut Tx| {
                                    super::filter::set_scope(s, false);
                                    tx.instant();
                                },
                            )),
                    );
                }
                return panel.child(changes::panel(s, p, ctx, dir)).children(
                    (!files.is_empty()).then(|| commit::footer(s, p, files, scope)),
                );
            }
            changes::panel(s, p, ctx, dir)
        }
        Page::Branches(items) => branches(s, p, items, status),
        Page::History { entries, offset } => {
            let mut foot = band(p);
            if *offset > 0 {
                foot = foot.child(command(
                    p,
                    "deck-newer",
                    t!("ui.git.newer"),
                    false,
                    Action::History(offset.saturating_sub(50)),
                ))
            }
            foot = foot.child(spacer());
            if entries.len() == 50 {
                foot = foot.child(command(
                    p,
                    "deck-older",
                    t!("ui.git.older"),
                    false,
                    Action::History(offset + 50),
                ))
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(list(p, "deck-log", entries_view(p, entries)))
                .child(foot)
        }
        Page::Outgoing(preview, offset) => {
            let len = preview.commits.len();
            let target = format!("{}/{}", preview.remote, preview.target);
            let mut foot = band(p);
            if *offset > 0 {
                foot = foot.child(page_button(p, "previous", t!("ui.git.previous"), offset - 50))
            }
            if offset + 50 < len {
                foot = foot.child(page_button(p, "next", t!("ui.git.next"), offset + 50))
            }
            foot = foot.child(spacer());
            if len > 0 || preview.old.is_empty() {
                foot = foot.child(command(
                    p,
                    "deck-send",
                    if preview.old.is_empty() {
                        t!("ui.git.publishBranch")
                    } else {
                        t!("ui.git.pushCommits")
                    },
                    true,
                    Action::Send(preview.clone()),
                ))
            }
            let heading = if preview.old.is_empty() {
                t!(
                    "ui.git.newBranch",
                    target = target,
                    commits = plural!("ui.git.newCommits", len)
                )
            } else {
                t!(
                    "ui.git.outgoing",
                    branch = status.branch,
                    target = target,
                    count = len
                )
            };
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .child(note(p, &heading))
                .child(list(
                    p,
                    "deck-outgoing",
                    entries_view(p, &preview.commits[*offset..len.min(offset + 50)]),
                ))
                .child(foot)
        }
        Page::Detail { entry, body, .. } => col()
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .child(
                band(p)
                    .child(chip(p, "deck-back", t!("ui.git.back"), false).on_press(
                        |s: &mut App, tx: &mut Tx| {
                            let repo = edit(s);
                            if let Page::Detail { previous, .. } = std::mem::take(&mut repo.page) {
                                repo.page = *previous
                            }
                            tx.instant()
                        },
                    ))
                    .child(
                        text(format!("{}  {}", &entry.id[..8], entry.by))
                            .font(META)
                            .color(p.muted)
                            .truncate_fade(),
                    ),
            )
            .child(list(p, "deck-detail", patch(p, body))),
    };
    panel.child(body)
}

fn page_button(p: &Pal, key: &str, label: &str, offset: usize) -> El {
    chip(p, &format!("deck-{key}"), label, false).on_press(move |s: &mut App, tx: &mut Tx| {
        if let Page::Outgoing(_, page) = &mut edit(s).page {
            *page = offset;
        }
        tx.scroll_to_instant("deck-outgoing", 0.0, 0.0);
        tx.instant()
    })
}

fn entries_view(p: &Pal, entries: &[Entry]) -> El {
    if entries.is_empty() {
        return col().child(note(p, t!("ui.git.noCommits")));
    }
    col().px(6.0).children(entries.iter().map(|entry| {
        let item = entry.clone();
        col()
            .key(format!("deck-log-{}", entry.id))
            .role("button")
            .label(entry.subject.clone())
            .help(entry.subject.clone())
            .w_full()
            .h(49.0)
            .pt(6.0)
            .px(7.0)
            .radius(5.0)
            .hover(p.hover)
            .focus_inset(p)
            .child(
                text(entry.subject.clone())
                    .font(LABEL)
                    .color(p.text)
                    .truncate_fade(),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text(entry.id.chars().take(8).collect::<String>())
                            .font(META)
                            .color(p.muted),
                    )
                    .child(
                        text(entry.by.clone())
                            .font(META)
                            .color(p.muted)
                            .min_w(0.0)
                            .truncate_fade(),
                    ),
            )
            .on_press(move |s: &mut App, tx: &mut Tx| start(s, Action::Show(item.clone()), tx))
    }))
}

fn branches(s: &App, p: &Pal, items: &[Branch], status: &Status) -> El {
    let repo = state(s);
    let name = repo.query.text.trim().to_string();
    let query = name.to_lowercase();
    let field = panel_chrome::filter_field(
        p,
        "deck-branch-name",
        &repo.query,
        "deck-branch-search",
        t!("ui.git.findBranch"),
        |s: &mut App| &mut edit(s).query,
        |_, _| {},
        |s, tx| {
            edit(s).query = TextEdit::new("");
            tx.instant()
        },
        false,
        |_, _, _| false,
    );
    let mut content = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pt(7.0)
        .child(row().w_full().px(8.0).child(field));
    if !name.is_empty()
        && !items
            .iter()
            .any(|b| b.name == name && b.kind == Kind::Local)
    {
        content = content.child(
            band(p)
                .child(command(
                    p,
                    "deck-create",
                    t!("ui.git.createBranch"),
                    true,
                    Action::Switch(Branch {
                        name,
                        kind: Kind::New,
                    }),
                ))
                .child(
                    text(t!("ui.git.from", branch = status.branch))
                        .font(META)
                        .color(p.muted)
                        .truncate_fade(),
                ),
        )
    }
    let mut rows = col().px(7.0);
    for kind in [Kind::Local, Kind::Remote] {
        let mut found = items
            .iter()
            .filter(|b| b.kind == kind && b.name.to_lowercase().contains(&query))
            .peekable();
        if found.peek().is_none() {
            continue;
        }
        rows = rows.child(note(
            p,
            if kind == Kind::Local {
                t!("ui.git.local")
            } else {
                t!("ui.git.remote")
            },
        ));
        for b in found.by_ref().take(100) {
            let active = b.name == status.branch && kind == Kind::Local;
            let item = b.clone();
            let line = row()
                .key(format!("deck-ref-{}-{}", kind == Kind::Remote, b.name))
                .w_full()
                .h(30.0)
                .px(8.0)
                .radius(5.0)
                .gap(8.0)
                .center_y()
                .hover(p.hover)
                .focus_inset(p)
                .role("button")
                .label(b.name.clone())
                .help(b.name.clone())
                .child(
                    icon(
                        if active {
                            &icons::CHECK
                        } else {
                            &icons::BRANCH
                        },
                        14.0,
                    )
                    .color(if active { p.action } else { p.icon_muted }),
                )
                .child(
                    text(b.name.clone())
                        .font(LABEL)
                        .color(if active { p.action } else { p.text })
                        .truncate_fade(),
                );
            rows = rows.child(line.on_press(move |s: &mut App, tx: &mut Tx| {
                if active {
                    super::review(s);
                    tx.instant()
                } else {
                    start(s, Action::Switch(item.clone()), tx)
                }
            }));
        }
        if found.next().is_some() {
            rows = rows.child(note(p, t!("ui.git.branchLimit")))
        }
    }
    content.child(list(p, "deck-branch-list", rows))
}

fn patch(p: &Pal, body: &str) -> El {
    let mut lines = body.lines();
    let mut rows = col()
        .w_full()
        .py(3.0)
        .children(lines.by_ref().take(400).map(|line| {
            let ink = if line.starts_with('+') {
                p.diff_add
            } else if line.starts_with('-') {
                p.diff_del
            } else if line.starts_with("@@") || line.starts_with("diff --git") {
                p.accent
            } else {
                p.muted
            };
            let tint = if line.starts_with(['+', '-']) {
                ink.alpha(0.085)
            } else {
                rune::Color::TRANSPARENT
            };
            text(if line.is_empty() {
                " ".to_string()
            } else {
                line.to_string()
            })
            .font(META)
            .color(ink)
            .fill(tint)
            .w_full()
            .px(9.0)
            .wrap()
        }));
    if lines.next().is_some() {
        rows = rows.child(note(p, t!("ui.git.patchLimit")))
    }
    rows
}
