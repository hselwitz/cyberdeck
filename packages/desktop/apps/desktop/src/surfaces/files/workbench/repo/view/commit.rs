use super::super::{Origin, Pick, Scope, Selection, Stage, Subject, filter};
use super::{
    Action, App, El, LABEL, META, Pal, Tx, band, chip, command, edit, note, primary, rule, state,
};
use crate::pickers::PickerHost;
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
        "Show all changes and restore selections outside this session"
    } else if active {
        "Show all changes"
    } else if outside {
        "Limit this commit to this session. Other selections are kept for when you clear the filter."
    } else {
        "Show only changes matched to this session’s tools and editor saves"
    };
    row()
        .key("deck-this")
        .role("button")
        .checked(active)
        .label(format!(
            "This session, {count} {}",
            if count == 1 { "file" } else { "files" }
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
            text("This session")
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
            format!(
                "{path}, {count} of {total} {} selected for commit",
                if total == 1 { "block" } else { "blocks" }
            ),
            count,
            total,
        )
        .help("Toggle all visible changes in this file")
        .on_press(move |s: &mut App, tx: &mut Tx| toggle(s, idx, None, tx)),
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
        Origin::Session => "This session",
        Origin::Review => "Needs review",
        Origin::Other => "Change",
    };
    let label = format!(
        "{origin} · {path}, line {} · Include in commit",
        part.at + 1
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

fn stage(s: &mut App, next: Stage, tx: &mut Tx) {
    if let Selection::Ready { stage, .. } = &mut edit(s).selection {
        *stage = next;
        tx.focus_when_shown(
            if next == Stage::Message {
                "deck-subject"
            } else {
                "deck-prepare"
            },
            tx.focus_visible(),
        );
        tx.instant()
    }
}

pub(super) fn footer(s: &App, p: &Pal, files: &[Pick], scope: &Scope, step: Stage) -> El {
    let repo = state(s);
    let mut panel = col().key("deck-commit-footer").w_full().child(rule(p));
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
        return panel.child(note(p, "These changes require Terminal."));
    }
    if matches!(scope, Scope::HistoryUnavailable) {
        panel = panel.child(note(
            p,
            "Session history unavailable. Select changes manually.",
        ));
    }
    let next = count != eligible;
    let select = checkbox(
        p,
        "deck-select-visible",
        if next {
            "Select all blocks in this scope"
        } else {
            "Clear selection"
        }
        .to_owned(),
        count,
        eligible,
    )
    .help(if next {
        "Select all blocks in this scope"
    } else {
        "Clear selection"
    })
    .on_press(move |s: &mut App, tx: &mut Tx| {
        let repo = edit(s);
        if let Selection::Ready { scope, files, .. } = &mut repo.selection {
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
    let summary = format!(
        "{count} {} in {selected_files} {}",
        if count == 1 { "block" } else { "blocks" },
        if selected_files == 1 { "file" } else { "files" }
    );
    let total = text(if count == 0 {
        "Select blocks to commit".into()
    } else {
        summary
    })
    .font(META)
    .color(p.text)
    .min_w(0.0)
    .truncate_fade();
    if step == Stage::Review {
        let mut foot = band(p)
            .h(42.0)
            .px(10.0)
            .child(select)
            .child(total)
            .child(spacer());
        if count > 0 {
            foot = foot.child(
                // Cut at 45° over the band's `layer1`, as the composer's send key is.
                primary(p, "deck-prepare", "Prepare commit…")
                    .corners([0.0, 6.0, 6.0, 6.0])
                    .child(opencode_ui::chassis::chamfer(p.layer1, None, 0.0))
                    .on_press(|s: &mut App, tx: &mut Tx| stage(s, Stage::Message, tx)),
            );
        }
        return panel.child(foot);
    }
    let field = session_view::style::field(&repo.message, LABEL)
        .key("deck-subject")
        .label("Commit message")
        .placeholder("Enter a commit message", p.muted)
        .color(p.text)
        .selection_style(p.field_selection)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(|s: &mut App| &mut edit(s).message)
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            edit(s).source = Subject::Manual;
            tx.instant()
        });
    let model = s.selection().model;
    let target = if model.provider.is_empty() || model.id.is_empty() {
        "the default model".to_owned()
    } else {
        format!("{}/{}", model.provider, model.id)
    };
    let blank = repo.message.text.trim().is_empty();
    let mut actions = band(p).h(40.0).px(10.0).child(spacer());
    if blank {
        actions = actions
            .child(
                command(
                    p,
                    "deck-auto-commit",
                    "Auto commit",
                    false,
                    Action::Generate(true),
                )
                .help("Generate a message and commit locally in one step"),
            )
            .child(command(
                p,
                "deck-generate",
                "Generate message",
                true,
                Action::Generate(false),
            ));
    } else {
        actions = actions
            .child(
                command(
                    p,
                    "deck-generate",
                    if matches!(repo.source, Subject::Generated) {
                        "Regenerate"
                    } else {
                        "Generate message"
                    },
                    false,
                    Action::Generate(false),
                )
                .help("Replace this message with a generated one"),
            )
            .child(command(
                p,
                "deck-commit",
                "Commit locally",
                true,
                Action::Commit,
            ));
    }
    panel
        .child(
            band(p)
                .px(10.0)
                .child(
                    chip(p, "deck-back", "Back", false)
                        .on_press(|s: &mut App, tx: &mut Tx| stage(s, Stage::Review, tx)),
                )
                .child(spacer())
                .child(total),
        )
        .child(
            col().w_full().px(10.0).child(
                row()
                    .w_full()
                    .px(9.0)
                    .h(36.0)
                    .radius(6.0)
                    .border(1.0, p.border_muted)
                    .center_y()
                    .fill(p.layer1)
                    .child(field),
            ),
        )
        .child(note(
            p,
            &format!("Generating a message sends selected file paths and patch text to {target}."),
        ))
        .child(actions)
}
