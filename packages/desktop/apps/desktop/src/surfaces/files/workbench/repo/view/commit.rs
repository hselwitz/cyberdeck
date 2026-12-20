use super::super::{Origin, Page, Pick, Scope, Stage, Subject};
use super::{
    Action, App, El, LABEL, META, Pal, Tx, band, chip, command, edit, list, note, patch, primary,
    rule, state,
};
use crate::pickers::PickerHost;
use opencode_ui::focus::FocusExt;
use rune::{col, el, icon, row, spacer, text};
use rune_theme_opencode::icons;

fn sources(s: &mut App, scope: Scope, tx: &mut Tx) {
    let repo = edit(s);
    if let Page::Compose {
        scope: mode, files, ..
    } = &mut repo.page
    {
        if *mode == scope {
            return;
        }
        *mode = scope;
        if scope == Scope::Session {
            let mut changed = false;
            for pick in files {
                for (checked, origin) in pick.checked.iter_mut().zip(&pick.origins) {
                    if *checked && !scope.includes(*origin) {
                        changed = true;
                        *checked = false
                    }
                }
            }
            if changed {
                repo.selection_changed();
            }
        } else {
            let review = files
                .iter()
                .position(|pick| pick.origins.contains(&Origin::Review));
            if let Some(index) = review {
                files[index].expanded = true;
            } else if !files.iter().any(|pick| pick.expanded)
                && let Some(first) = files.first_mut()
            {
                first.expanded = true;
            }
        }
        tx.instant();
    }
}

fn toggle(s: &mut App, index: usize, part: Option<usize>, tx: &mut Tx) {
    let repo = edit(s);
    let Page::Compose { scope, files, .. } = &mut repo.page else {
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
    tx.instant()
}

fn checkbox(p: &Pal, key: &str, label: String, selected: usize, total: usize) -> El {
    let checked = selected == total;
    row()
        .key(key)
        .role("checkbox")
        .label(label)
        .checked(checked)
        .focusable(true)
        .focus_inset(p)
        .size(26.0, 26.0)
        .center()
        .radius(5.0)
        .hover(p.hover)
        .press(p.pressed)
        .child(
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
                })),
        )
}

fn stage(s: &mut App, next: Stage, tx: &mut Tx) {
    if let Page::Compose { stage, .. } = &mut edit(s).page {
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

pub(super) fn compose(s: &App, p: &Pal, scope: Scope, files: &[Pick], step: Stage) -> El {
    let repo = state(s);
    let session = !repo.session.starts_with('/') && scope != Scope::HistoryUnavailable;
    let mut bar = band(p);
    if session {
        bar = bar
            .child(
                chip(p, "deck-this", "This session", scope == Scope::Session)
                    .role("tab")
                    .checked(scope == Scope::Session)
                    .help("Exact matches to session tools and editor saves")
                    .on_press(|s: &mut App, tx: &mut Tx| sources(s, Scope::Session, tx)),
            )
            .child(
                chip(p, "deck-all", "All changes", scope == Scope::All)
                    .role("tab")
                    .checked(scope == Scope::All)
                    .on_press(|s: &mut App, tx: &mut Tx| sources(s, Scope::All, tx)),
            );
    } else {
        bar = bar.child(text("All changes").font(LABEL).color(p.text).px(6.0));
    }
    let mut selected_files = 0;
    let mut outside = 0;
    let mut rows = col().px(5.0);
    let mut count = 0;
    let mut eligible = 0;
    let mut excluded = 0;
    let mut review = 0;
    for (idx, pick) in files.iter().enumerate() {
        let file = &pick.file;
        let shown = pick.origins.iter().filter(|o| scope.includes(**o)).count();
        let selected = pick.checked.iter().filter(|c| **c).count();
        if !file.unsupported {
            eligible += shown
        }
        count += selected;
        selected_files += usize::from(selected > 0);
        outside += pick
            .checked
            .iter()
            .zip(&pick.origins)
            .filter(|(checked, origin)| **checked && **origin != Origin::Session)
            .count();
        excluded += pick.origins.len() - shown;
        review += pick
            .origins
            .iter()
            .filter(|o| **o == Origin::Review)
            .count();
        if shown == 0 {
            continue;
        }
        let mut line = row()
            .key(format!("deck-pick-{idx}"))
            .w_full()
            .center_y()
            .h(32.0)
            .gap(2.0);
        let (added, removed) = file
            .parts
            .iter()
            .zip(&pick.origins)
            .filter(|(_, origin)| scope.includes(**origin))
            .fold((0, 0), |(a, r), (part, _)| {
                (a + part.new.lines().count(), r + part.old.lines().count())
            });
        if !file.unsupported {
            line = line.child(
                checkbox(
                    p,
                    &format!("deck-check-{idx}"),
                    format!(
                        "{}, {selected} of {shown} visible blocks selected",
                        file.path
                    ),
                    selected,
                    shown,
                )
                .help("Toggle visible changes in this file")
                .on_press(move |s: &mut App, tx: &mut Tx| toggle(s, idx, None, tx)),
            );
        }
        line = line.child(
            row()
                .key(format!("deck-diff-{idx}"))
                .role("button")
                .label(format!(
                    "{} {}",
                    if pick.expanded { "Collapse" } else { "Expand" },
                    file.path
                ))
                .help(file.path.clone())
                .grow(1.0)
                .min_w(0.0)
                .center_y()
                .h(28.0)
                .radius(5.0)
                .px(4.0)
                .gap(6.0)
                .hover(p.hover)
                .focus_inset(p)
                .child(
                    icon(
                        if pick.expanded {
                            &icons::CHEVRON_DOWN
                        } else {
                            &icons::CHEVRON_RIGHT
                        },
                        13.0,
                    )
                    .color(p.icon_muted),
                )
                .child(text(file.label()).font(META).color(p.accent))
                .child(
                    text(file.path.clone())
                        .font(LABEL)
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate_head(),
                )
                .children(
                    file.unsupported
                        .then(|| text("Terminal").font(META).color(p.muted)),
                )
                .children(
                    (!file.unsupported && added > 0)
                        .then(|| text(format!("+{added}")).font(META).color(p.diff_add)),
                )
                .children(
                    (!file.unsupported && removed > 0)
                        .then(|| text(format!("−{removed}")).font(META).color(p.diff_del)),
                )
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Page::Compose { files, .. } = &mut edit(s).page
                        && let Some(file) = files.get_mut(idx)
                    {
                        file.expanded = !file.expanded
                    }
                    tx.instant()
                }),
        );
        rows = rows.child(line);
        if !pick.expanded {
            continue;
        }
        if file.unsupported {
            rows = rows.child(note(
                p,
                "Binary files, links and mode changes require Terminal.",
            ));
            continue;
        }
        for (i, part) in file
            .parts
            .iter()
            .enumerate()
            .filter(|(i, _)| scope.includes(pick.origins[*i]))
        {
            let title = match pick.origins[i] {
                Origin::Session => "This session",
                Origin::Review => "Needs review",
                Origin::Other if session => "Other changes",
                Origin::Other => "Change",
            };
            rows = rows
                .child(
                    band(p)
                        .child(
                            checkbox(
                                p,
                                &format!("deck-select-{idx}-{i}"),
                                format!("{title}, {}, line {}", file.path, part.at + 1),
                                usize::from(pick.checked[i]),
                                1,
                            )
                            .on_press(move |s: &mut App, tx: &mut Tx| toggle(s, idx, Some(i), tx)),
                        )
                        .child(
                            text(format!("{title} · L{}", part.at + 1))
                                .font(META)
                                .color(p.muted)
                                .truncate_fade(),
                        ),
                )
                .child(patch(p, &part.patch()));
        }
    }
    if eligible > 0 {
        let next = count != eligible;
        bar = bar.child(spacer()).child(
            chip(
                p,
                "deck-select-visible",
                if next { "Select all" } else { "Clear" },
                false,
            )
            .help("Only affects visible change blocks")
            .on_press(move |s: &mut App, tx: &mut Tx| {
                let repo = edit(s);
                if let Page::Compose { scope, files, .. } = &mut repo.page {
                    for pick in files.iter_mut().filter(|p| !p.file.unsupported) {
                        for (checked, origin) in pick.checked.iter_mut().zip(&pick.origins) {
                            *checked = next && scope.includes(*origin);
                        }
                    }
                    repo.selection_changed();
                    tx.instant()
                }
            }),
        );
    }
    let mut panel = col().w_full().grow(1.0).min_h(0.0).child(bar);
    if files.is_empty() {
        return panel.child(note(
            p,
            "No changes against HEAD to commit. Check staged changes in Terminal.",
        ));
    }
    if scope == Scope::HistoryUnavailable {
        panel = panel.child(note(
            p,
            "Session history unavailable. Select changes manually or refresh to retry.",
        ));
    }
    if scope == Scope::Session && eligible == 0 {
        panel = panel.child(note(
            p,
            "No edits matched this session. Use All changes to select blocks manually.",
        ));
    }
    if excluded > 0 {
        let label = match review {
            0 if excluded == 1 => "1 other block excluded".to_owned(),
            0 => format!("{excluded} other blocks excluded"),
            1 if excluded == 1 => "1 block needs review".to_owned(),
            1 => format!("{excluded} excluded · 1 needs review"),
            _ => format!("{excluded} excluded · {review} need review"),
        };
        panel = panel.child(
            chip(p, "deck-excluded", &label, false)
                .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(p.icon_muted))
                .help("Show all changes. Excluded blocks start unchecked.")
                .on_press(|s: &mut App, tx: &mut Tx| sources(s, Scope::All, tx)),
        );
    }
    if session && outside > 0 {
        panel = panel.child(note(
            p,
            "Switching to This session will deselect other blocks.",
        ));
    }
    panel = panel.child(list(p, "deck-picks", rows)).child(rule(p));
    let summary = format!(
        "{count} {} in {selected_files} {}",
        if count == 1 { "block" } else { "blocks" },
        if selected_files == 1 { "file" } else { "files" }
    );
    let total = text(summary)
        .font(META)
        .color(p.text)
        .min_w(0.0)
        .truncate_fade();
    if step == Stage::Review {
        let mut foot = band(p).h(42.0).px(10.0).child(total).child(spacer());
        if count > 0 {
            foot = foot.child(
                primary(p, "deck-prepare", "Prepare commit…")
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
