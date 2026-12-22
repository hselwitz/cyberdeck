//! The box that starts work: what to do, and whether it's a task of its own or a project's.

use super::*;
use crate::popup::{self, Item, Menu, MenuButton as _};

const ASK: TextStyle = TextStyle::new(18.0, 440.0).lh(26.0);
const INPUT: &str = "desk-input";
const TO: &str = "desk-to";

/// A session about to open from the box: its first words, and what happens once it's there.
#[derive(Clone)]
pub(crate) struct Opening {
    text: String,
    then: Then,
}

#[derive(Clone)]
pub(super) enum Then {
    Send,
    /// Leave it in the full composer, where the model, agent and worktree are chosen.
    Write,
    /// Open the file picker over it.
    Choose,
    Attach(Vec<PathBuf>),
}

pub(super) fn go(s: &mut App, then: Then, tx: &mut Tx) {
    let desk = s.kernel.slots.untracked(&DESK);
    let text = desk.text.text.trim().to_owned();
    if matches!(then, Then::Send) && text.is_empty() {
        return;
    }
    let to = desk.to.clone();
    let opening = Opening { text, then };
    match to {
        To::Project(dir) if crate::projects::home::is_verifying(s) || dir.is_empty() => {}
        To::Project(dir) => begin(s, &dir, opening, tx),
        To::Task => s.start_scratch(crate::start_location::Scratch::Open(opening), tx),
    }
}

/// Opens a new session in `dir` with the box's words, which the box then lets go.
pub(crate) fn begin(s: &mut App, dir: &str, opening: Opening, tx: &mut Tx) {
    s.new_session_in(dir, tx);
    let desk = s.kernel.slots.get_mut(&DESK);
    desk.text = rune::TextEdit::new("");
    desk.to = To::Task;
    s.composer.replace_text(opening.text);
    match opening.then {
        Then::Send => s.submit(false, tx),
        Then::Write => {}
        Then::Choose => s.pick_attachment(tx),
        Then::Attach(paths) => paths.iter().for_each(|path| s.attach_path(path)),
    }
}

pub(super) fn focus(s: &mut App, tx: &mut Tx) {
    if s.fixture_run.stage.is_none() && crate::auto_focus_composer(tx) {
        s.kernel.slots.get_mut(&DESK).text.focused = true;
        tx.focus(INPUT, false);
    }
}

pub(super) fn view(s: &App, p: &Pal) -> El {
    let desk = s.kernel.slots.get(&DESK);
    let project = match &desk.to {
        To::Project(dir) => s.used_projects().into_iter().find(|project| project.directory == *dir),
        To::Task => None,
    };
    let placeholder = project.map_or_else(
        || "Ask for anything, or drop in files".to_owned(),
        |project| format!("Start a session in {}", project.name),
    );
    let input = rune::auto_grow(
        session_view::style::field(&desk.text, ASK)
            .key(INPUT)
            .label("What do you want done?")
            .w_full()
            .wrap_anywhere()
            .color(p.text)
            .placeholder(placeholder, p.faint)
            .caret(p.text, p.selection)
            .selection_style(p.field_selection)
            .spellcheck(s.settings.spellcheck)
            .dir(rune::Direction::Auto)
            .on_edit(|s: &mut App| &mut s.kernel.slots.get_mut(&DESK).text)
            .on_submit(|s: &mut App, tx: &mut Tx| go(s, Then::Send, tx))
            // The window's command keys first, as from the composer.
            .on_input_key(|s: &mut App, ev, tx| {
                crate::tab_hints::key_down(s, ev, tx);
                crate::keys::global(s, ev, tx) || crate::knobs::open_key(s, ev, tx)
            }),
        1,
        8,
    );
    let to = row().key(TO).role("button")
        .label(format!("Start in: {}", project.map_or("a new task", |project| project.name.as_str())))
        .help("Where this starts")
        .h(30.0).px(11.0).gap(8.0).center_y().fill(p.layer2).focus_inset(p).hover(p.hover).press(p.pressed)
        .max_w(260.0)
        .child(match project {
            Some(project) => crate::icons::badge(s, p, Some(project), &project.name),
            None => icon(&graphite::TASK, 16.0).color(p.icon_muted),
        })
        .child(text(project.map_or("New task", |project| project.name.as_str()).to_owned()).font(WORD).color(p.text).shrink().min_w(0.0).truncate_fade())
        .child(icon(&ic::CHEVRON_DOWN, 12.0).color(p.icon_muted))
        .menu_button(TO, open_menu);
    let ready = !desk.text.text.trim().is_empty();
    let ink = if ready { p.q.submit_text } else { p.icon_faint };
    let send = el().key("desk-send").role("button").label_static(t!("ui.promptInput.send"))
        .size(40.0, 32.0).center().focus_inset(p).fill(if ready { p.q.submit } else { p.layer2 })
        .child(icon(&opencode_ui::brand::SEND, 16.0).color(ink))
        .child(opencode_ui::chassis::chamfer(p.layer1, None, 0.0));
    let send = if ready {
        send.help(t!("ui.promptInput.send")).on_press(|s: &mut App, tx: &mut Tx| go(s, Then::Send, tx))
    } else {
        send.disabled(true)
    };
    let keys = row().w_full().gap(8.0).center_y()
        .child(to)
        .child(quiet_button(p, "desk-files", "Add files").on_press(|s: &mut App, tx: &mut Tx| go(s, Then::Choose, tx)))
        .child(quiet_button(p, "desk-options", "Options")
            .help("Choose the model, agent and worktree")
            .on_press(|s: &mut App, tx: &mut Tx| go(s, Then::Write, tx)))
        .child(spacer())
        .child(send);
    let edge = if desk.drag == Drag::Over { p.signal } else { p.border };
    col().key("desk-start").role("form").label("Start something").w_full()
        .pt(18.0).pr(14.0).pb(12.0).pl(20.0).gap(26.0)
        .fill(p.layer1).border(1.0, edge)
        .child(input)
        .child(keys)
        .child(opencode_ui::chassis::chamfer_weighted(p.bg_base, Some((edge, 1.0)), 0.0))
}

fn open_menu(s: &mut App, tx: &mut Tx) {
    let projects = project_rows::fixed(s).into_iter().map(|project| {
        Item::new(format!("in:{}", project.directory), project.name.clone()).project(project.directory.clone())
    });
    let menu = Menu::new("Start in").min_width(230.0).gap(6.0)
        .item(Item::new("task", "New task").icon(&graphite::TASK))
        .separator()
        .items(projects);
    popup::open_drawn(s, menu, TO, tx, |s: &mut App, picked, tx| {
        let to = match picked {
            Some("task") => To::Task,
            Some(other) => match other.strip_prefix("in:") {
                Some(dir) => To::Project(dir.to_owned()),
                None => return,
            },
            None => return,
        };
        s.kernel.slots.get_mut(&DESK).to = to;
        tx.focus(INPUT, false);
    });
}
