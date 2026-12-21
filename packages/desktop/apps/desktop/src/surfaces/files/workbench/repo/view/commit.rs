use super::super::{Origin, Pick, Scope, Selection, Subject, filter};
use super::{
    Action, App, El, LABEL, META, Pal, Tx, band, command, edit, note, primary, rule, start,
    state,
};
use crate::pickers::PickerHost;
use opencode_i18n::{plural, t};
use opencode_ui::focus::FocusExt;
use rune::{col, el, icon, row, spacer, text};
use rune_theme_opencode::icons;

pub(super) fn filter_button(p: &Pal, files: &[Pick], scope: &Scope) -> El {
    let active = matches!(scope, Scope::Session(_));
    let count = files
        .iter()
        .filter(|pick| pick.origins.contains(&Origin::Session))
        .count();
    let outside = files.iter().any(|pick| {
        pick.checked
            .iter()
            .zip(&pick.origins)
            .any(|(checked, origin)| *checked && *origin != Origin::Session)
    });
    let hint = if active && outside {
        t!("ui.git.filter.restore")
    } else if active {
        t!("ui.git.showAll")
    } else if outside {
        t!("ui.git.filter.limit")
    } else {
        t!("ui.git.filter.only")
    };
    row()
        .key("deck-this")
        .role("button")
        .checked(active)
        .label(t!(
            "ui.git.filter.label",
            files = plural!("ui.git.files", count)
        ))
        .help(hint)
        .h(26.0)
        .px(7.0)
        .center_y()
        .gap(5.0)
        .radius(5.0)
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .fill(if active {
            p.row_active
        } else {
            rune::Color::TRANSPARENT
        })
        .child(icon(&icons::SLIDERS, 14.0).color(if active { p.action } else { p.muted }))
        .child(
            text(t!("ui.git.thisSession"))
                .font(LABEL)
                .color(if active { p.text } else { p.muted }),
        )
        .children((!active).then(|| text(count.to_string()).font(META).color(p.muted)))
        .children(active.then(|| icon(&icons::CLOSE_SMALL, 13.0).color(p.action)))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            filter::set_scope(s, !active);
            tx.instant();
        })
}

pub(in super::super::super) fn file_checkbox(
    s: &App,
    p: &Pal,
    path: &str,
    prefix: &str,
) -> Option<El> {
    let Selection::Ready { scope, files, .. } = &state(s).selection else {
        return None;
    };
    let idx = files.iter().position(|pick| pick.file.path == path)?;
    let pick = &files[idx];
    let (count, total) = pick.counts(scope);
    if total == 0 {
        return None;
    }
    Some(
        checkbox(
            p,
            &format!("{prefix}-{idx}"),
            t!(
                "ui.git.fileCheck",
                path = path,
                count = count,
                blocks = plural!("ui.git.blocks", total)
            ),
            count,
            total,
        )
        .help(t!("ui.git.fileCheckHelp"))
        .on_press(move |s: &mut App, tx: &mut Tx| toggle(s, idx, None, tx)),
    )
}

/// In a checkbox's place, why `path` has none: this panel stages text, block by block.
pub(in super::super) fn uncommittable(s: &App, p: &Pal, path: &str) -> Option<El> {
    let Selection::Ready { files, .. } = &state(s).selection else {
        return None;
    };
    files.iter().find(|pick| pick.file.path == path && pick.file.unsupported)?;
    let why = t!("ui.git.unsupported");
    Some(
        el().key("deck-unsupported")
            .size(22.0, 22.0)
            .center()
            .label(why)
            .help(why)
            .child(el().size(9.0, 1.5).fill(p.icon_faint)),
    )
}

pub(in super::super::super) fn block_checkbox(
    s: &App,
    p: &Pal,
    path: &str,
    block: &super::super::super::git::Block,
) -> Option<El> {
    let Selection::Ready { scope, files, .. } = &state(s).selection else {
        return None;
    };
    let idx = files.iter().position(|pick| pick.file.path == path)?;
    let pick = &files[idx];
    let i = pick
        .file
        .parts
        .binary_search_by_key(&block.old.start, |b| b.start)
        .ok()?;
    let part = &pick.file.parts[i];
    if pick.file.unsupported
        || !scope.includes(pick.origins[i])
        || !block.matches_patch(part.at, &part.old, &part.new)
    {
        return None;
    }
    let origin = match pick.origins[i] {
        Origin::Session => t!("ui.git.thisSession"),
        Origin::Review => t!("ui.git.origin.review"),
        Origin::Other => t!("ui.git.origin.other"),
    };
    let label = t!(
        "ui.git.blockCheck",
        origin = origin,
        path = path,
        line = part.at + 1
    );
    Some(
        checkbox(
            p,
            &format!("deck-select-{idx}-{i}"),
            label.clone(),
            usize::from(pick.checked[i]),
            1,
        )
        .help(label)
        .on_press(move |s: &mut App, tx: &mut Tx| toggle(s, idx, Some(i), tx)),
    )
}

/// Space in the review: include or leave out every visible block of `path`.
pub(crate) fn toggle_path(s: &mut App, path: &str, tx: &mut Tx) -> bool {
    let Selection::Ready { files, .. } = &state(s).selection else {
        return false;
    };
    let Some(index) = files.iter().position(|pick| pick.file.path == path) else {
        return false;
    };
    toggle(s, index, None, tx);
    true
}

fn toggle(s: &mut App, index: usize, part: Option<usize>, tx: &mut Tx) {
    let repo = edit(s);
    let Selection::Ready { scope, files, .. } = &mut repo.selection else {
        return;
    };
    let Some(pick) = files.get_mut(index) else {
        return;
    };
    if pick.file.unsupported {
        return;
    }
    let eligible = |i: usize| scope.includes(pick.origins[i]) && part.is_none_or(|k| k == i);
    let next = (0..pick.checked.len()).any(|i| eligible(i) && !pick.checked[i]);
    for (i, checked) in pick.checked.iter_mut().enumerate() {
        if eligible(i) {
            *checked = next
        }
    }
    repo.selection_changed();
    filter::redraw(s);
    tx.instant()
}

fn checkbox(p: &Pal, key: &str, label: String, selected: usize, total: usize) -> El {
    row()
        .key(key)
        .role("checkbox")
        .label(label)
        .checked(selected == total)
        .focusable(true)
        .focus_inset(p)
        .size(22.0, 22.0)
        .center()
        .radius(5.0)
        .hover(p.hover)
        .press(p.pressed)
        .child(mark(p, selected, total))
}

fn mark(p: &Pal, selected: usize, total: usize) -> El {
    let checked = selected == total;
    el().size(15.0, 15.0)
        .radius(4.0)
        .center()
        .border(
            1.0,
            if selected > 0 {
                p.q.submit
            } else {
                p.icon_muted
            },
        )
        .fill(if selected > 0 { p.q.submit } else { p.layer1 })
        .children((selected > 0).then(|| {
            if checked {
                icon(&icons::CHECK_SMALL, 13.0).color(p.q.submit_text)
            } else {
                el().w(8.0).h(2.0).fill(p.q.submit_text)
            }
        }))
}

// The commit bar stays in place while blocks are picked, so the message,
// the count and the Commit key are always in view together.
pub(super) fn footer(s: &App, p: &Pal, files: &[Pick], scope: &Scope) -> El {
    let repo = state(s);
    let mut panel = col()
        .key("deck-commit-footer")
        .w_full()
        .fill(p.layer1)
        .child(rule(p));
    let (selected_files, count, eligible) = files.iter().map(|pick| pick.counts(scope)).fold(
        (0, 0, 0),
        |(n, count, total), (picked, available)| {
            (
                n + usize::from(picked > 0),
                count + picked,
                total + available,
            )
        },
    );
    if eligible == 0 {
        return panel.child(note(p, t!("ui.git.terminalOnly")));
    }
    if matches!(scope, Scope::HistoryUnavailable) {
        panel = panel.child(note(p, t!("ui.git.historyUnavailable")));
    }
    let next = count != eligible;
    let toggle = if next {
        t!("ui.git.selectAll")
    } else {
        t!("ui.git.clearSelection")
    };
    let select = checkbox(p, "deck-select-visible", toggle.to_owned(), count, eligible)
        .help(toggle)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            let repo = edit(s);
            if let Selection::Ready { scope, files } = &mut repo.selection {
                for pick in files.iter_mut().filter(|p| !p.file.unsupported) {
                    for (checked, origin) in pick.checked.iter_mut().zip(&pick.origins) {
                        if scope.includes(*origin) {
                            *checked = next;
                        }
                    }
                }
                repo.selection_changed();
                filter::redraw(s);
                tx.instant()
            }
        });
    let total = text(if count == 0 {
        t!("ui.git.selectBlocks").to_owned()
    } else {
        t!(
            "ui.git.selected",
            blocks = plural!("ui.git.blocks", count),
            files = plural!("ui.git.files", selected_files)
        )
    })
    .font(META)
    .color(if count == 0 { p.muted } else { p.text })
    .min_w(0.0)
    .truncate_fade();
    let field = session_view::style::field(&repo.message, LABEL)
        .key("deck-subject")
        .label(t!("ui.git.message"))
        .placeholder(t!("ui.git.messagePlaceholder"), p.muted)
        .color(p.text)
        .selection_style(p.field_selection)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(|s: &mut App| &mut edit(s).message)
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            edit(s).source = Subject::Manual;
            tx.instant()
        })
        .on_submit(|s: &mut App, tx: &mut Tx| {
            if ready(s) {
                start(s, Action::Commit, tx)
            }
        });
    let model = s.selection().model;
    let target = if model.provider.is_empty() || model.id.is_empty() {
        t!("ui.git.defaultModel").to_owned()
    } else {
        format!("{}/{}", model.provider, model.id)
    };
    let blank = repo.message.text.trim().is_empty();
    let generate = command(
        p,
        "deck-generate",
        if matches!(repo.source, Subject::Generated) {
            t!("ui.git.regenerate")
        } else {
            t!("ui.git.generate")
        },
        false,
        Action::Generate(false),
    )
    .help(t!("ui.git.generateHelp", model = target));
    let deck = opencode_ui::style::cyberdeck(p);
    let message = row()
        .w_full()
        .h(36.0)
        .pl(9.0)
        .pr(5.0)
        .gap(6.0)
        .radius(if deck { 0.0 } else { 6.0 })
        .border(1.0, p.border_muted)
        .center_y()
        .fill(p.bg_base)
        .child(field)
        .children((count > 0).then_some(generate));
    // Cut at 45° over the bar's `layer1`, as the composer's send key is. With nothing to commit
    // it goes quiet (a `layer2` key with muted words) rather than fading the bright key, which
    // in dark still reads as lit.
    let can_commit = count > 0 && !blank;
    let commit = if can_commit {
        primary(p, "deck-commit", t!("ui.git.commit"))
    } else {
        row().key("deck-commit").role("button").label(t!("ui.git.commit")).h(28.0).px(11.0).center().radius(6.0)
            .fill(p.layer2).child(text(t!("ui.git.commit")).font(LABEL).color(p.faint))
    }
    .corners([0.0, 6.0, 6.0, 6.0])
    .child(opencode_ui::chassis::chamfer(p.layer1, None, 0.0))
    .help(t!("ui.git.commitHelp"));
    let commit = if can_commit {
        commit.on_press(|s: &mut App, tx: &mut Tx| start(s, Action::Commit, tx))
    } else {
        commit.disabled(true)
    };
    let mut foot = band(p)
        .h(42.0)
        .px(10.0)
        .gap(6.0)
        .child(select)
        .child(total)
        .child(spacer());
    if count > 0 && blank {
        foot = foot.child(
            command(
                p,
                "deck-auto-commit",
                t!("ui.git.autoCommit"),
                false,
                Action::Generate(true),
            )
            .help(t!("ui.git.autoCommitHelp")),
        );
    }
    panel
        .child(col().w_full().px(10.0).pt(10.0).child(message))
        .child(foot.child(commit))
}

fn ready(s: &App) -> bool {
    let repo = state(s);
    !repo.message.text.trim().is_empty()
        && matches!(&repo.selection, Selection::Ready { files, scope }
            if files.iter().any(|pick| pick.counts(scope).0 > 0))
}
