use super::super::{Origin, Page, Pick, Scope};
use super::{
    Action, App, El, LABEL, META, Pal, Tx, band, chip, command, edit, list, note, patch, rule,
    state,
};
use opencode_ui::focus::FocusExt;
use rune::{col, icon, row, spacer, text};
use rune_theme_opencode::icons;

fn sources(s: &mut App, scope: Scope, tx: &mut Tx) {
    let repo = edit(s);
    if let Page::Compose { scope: mode, files } = &mut repo.page {
        if *mode == scope {
            return;
        }
        *mode = scope;
        if scope == Scope::Session {
            for pick in files {
                for (checked, origin) in pick.checked.iter_mut().zip(&pick.origins) {
                    if *origin != Origin::Session {
                        *checked = false
                    }
                }
            }
            repo.selection_changed();
        }
        tx.instant();
    }
}

fn toggle(s: &mut App, index: usize, part: Option<usize>, tx: &mut Tx) {
    let repo = edit(s);
    let Page::Compose { scope, files } = &mut repo.page else {
        return;
    };
    let Some(pick) = files.get_mut(index) else {
        return;
    };
    if pick.file.unsupported {
        return;
    }
    let eligible = |i: usize| {
        (*scope == Scope::All || pick.origins[i] == Origin::Session) && part.is_none_or(|k| k == i)
    };
    let next = (0..pick.checked.len()).any(|i| eligible(i) && !pick.checked[i]);
    for (i, checked) in pick.checked.iter_mut().enumerate() {
        if eligible(i) {
            *checked = next
        }
    }
    repo.selection_changed();
    tx.instant()
}

pub(super) fn compose(s: &App, p: &Pal, scope: Scope, files: &[Pick]) -> El {
    let repo = state(s);
    let mut bar = band(p);
    if !repo.session.starts_with('/') {
        bar = bar.child(
            chip(p, "deck-this", "This session", scope == Scope::Session)
                .on_press(|s: &mut App, tx: &mut Tx| sources(s, Scope::Session, tx)),
        )
    }
    bar = bar.child(
        chip(p, "deck-all", "All changes", scope == Scope::All)
            .on_press(|s: &mut App, tx: &mut Tx| sources(s, Scope::All, tx)),
    );
    let visible = |o: &Origin| scope == Scope::All || *o == Origin::Session;
    let mut rows = col().px(5.0);
    let mut count = 0;
    let mut eligible = 0;
    let mut excluded = 0;
    let mut review = 0;
    for (idx, pick) in files.iter().enumerate() {
        let file = &pick.file;
        let shown = pick.origins.iter().filter(|o| visible(o)).count();
        let selected = pick.checked.iter().filter(|c| **c).count();
        if !file.unsupported {
            eligible += shown
        }
        count += selected;
        excluded += pick.origins.len() - shown;
        review += pick
            .origins
            .iter()
            .filter(|o| **o == Origin::Review)
            .count();
        if shown == 0 {
            continue;
        }
        let mark = if selected == 0 {
            "○"
        } else if selected == shown {
            "✓"
        } else {
            "−"
        };
        let mut line = row()
            .key(format!("deck-pick-{idx}"))
            .w_full()
            .center_y()
            .h(32.0)
            .gap(2.0);
        if !file.unsupported {
            line = line.child(
                chip(p, &format!("deck-check-{idx}"), mark, selected > 0)
                    .help("Toggle visible changes in this file")
                    .on_press(move |s: &mut App, tx: &mut Tx| toggle(s, idx, None, tx)),
            );
        }
        line = line.child(
            row()
                .key(format!("deck-diff-{idx}"))
                .role("button")
                .label(file.path.clone())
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
                        .truncate_fade(),
                )
                .child(
                    text(if file.unsupported {
                        "Terminal".into()
                    } else if shown < file.parts.len() {
                        format!("{shown} of {}", file.parts.len())
                    } else {
                        shown.to_string()
                    })
                    .font(META)
                    .color(p.muted),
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
            .filter(|(i, _)| visible(&pick.origins[*i]))
        {
            let title = match pick.origins[i] {
                Origin::Session => "This session",
                Origin::Review => "Needs review",
                Origin::Other => "Other changes",
            };
            rows = rows
                .child(
                    band(p)
                        .child(
                            chip(
                                p,
                                &format!("deck-select-{idx}-{i}"),
                                if pick.checked[i] { "✓" } else { "○" },
                                pick.checked[i],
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
                if let Page::Compose { scope, files } = &mut repo.page {
                    for pick in files.iter_mut().filter(|p| !p.file.unsupported) {
                        for (checked, origin) in pick.checked.iter_mut().zip(&pick.origins) {
                            *checked = next && (*scope == Scope::All || *origin == Origin::Session);
                        }
                    }
                    repo.selection_changed();
                    tx.instant()
                }
            }),
        );
    }
    if files.is_empty() {
        rows = rows.child(note(p, "Working tree clean."))
    }
    if excluded > 0 {
        let label = if review == 1 {
            format!("{excluded} excluded · 1 needs review")
        } else if review > 0 {
            format!("{excluded} excluded · {review} need review")
        } else if excluded == 1 {
            "1 other change excluded".to_owned()
        } else {
            format!("{excluded} other changes excluded")
        };
        rows = rows.child(
            chip(p, "deck-excluded", &label, false)
                .on_press(|s: &mut App, tx: &mut Tx| sources(s, Scope::All, tx)),
        );
    }
    let auto = repo.message.text.trim().is_empty();
    let field = session_view::style::field(&repo.message, LABEL)
        .key("deck-subject")
        .label("Commit message")
        .placeholder("Auto-generate or type a message", p.muted)
        .color(p.text)
        .selection_style(p.field_selection)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(|s: &mut App| &mut edit(s).message)
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            edit(s).source = super::super::Subject::Manual;
            tx.instant()
        });
    let mut actions = band(p)
        .child(
            text(format!("{count} selected"))
                .font(META)
                .color(p.muted)
                .min_w(0.0)
                .truncate_fade(),
        )
        .child(spacer());
    if count > 0 {
        let preview = command(
            p,
            "deck-generate",
            if auto { "Preview" } else { "Regenerate" },
            false,
            Action::Generate(false),
        );
        let commit = command(
            p,
            "deck-commit",
            if auto { "Auto commit" } else { "Commit" },
            true,
            if auto {
                Action::Generate(true)
            } else {
                Action::Commit
            },
        );
        actions = actions
            .child(preview.help("Generate a subject from selected edits using the current model"))
            .child(commit.help(
                "Commit selected changes locally. Leave the message blank to generate it first.",
            ));
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(bar)
        .child(list(p, "deck-picks", rows))
        .child(rule(p))
        .child(
            row()
                .w_full()
                .px(11.0)
                .h(39.0)
                .center_y()
                .fill(p.layer1)
                .child(field),
        )
        .child(actions)
}
