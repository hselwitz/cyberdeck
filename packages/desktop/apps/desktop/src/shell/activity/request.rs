//! What a waiting run asks, shown whole and answered where it stands. A request too long to show
//! whole can be refused or opened here, never allowed: nobody should approve what they can't read.
use super::center;
use crate::App;
use crate::palette::Pal;
use crate::question::reply::Action;
use opencode_i18n::t;
use opencode_kit::model::{FieldKind, FieldOption, Pending};
use opencode_ui::focus::FocusExt;
use rune::{Color, Direction, El, TextStyle, Tx, col, el, row, text};

/// The most of a request Activity shows before it sends you to the session to read it.
const LINES: usize = 12;
const CHARS: usize = 900;
/// The choices that have a number key.
const CHOICES: usize = 9;
/// A key can't answer a request that arrived, or was moved to, less than this long ago (ms), so
/// pressing one twice never answers a second request unread.
const SETTLE: i64 = 600;
const CODE: TextStyle = TextStyle::new(12.0, 450.0).mono().lh(18.0);
const WORDS: TextStyle = TextStyle::new(12.5, 460.0).lh(18.0);
const KEY: TextStyle = TextStyle::new(11.0, 450.0).mono().lh(16.0);

pub(super) struct Request<'a> {
    pub(super) id: &'a str,
    /// The subagent asking, when it isn't the run itself.
    from: Option<&'a str>,
    ask: Ask<'a>,
}

enum Ask<'a> {
    /// A permission: its message, then what it would run or touch.
    Permission { message: &'a str, body: String },
    /// One question with a few answers; `own` also takes one in your own words.
    Choice { field: &'a str, question: &'a str, options: &'a [FieldOption], own: bool },
    /// Answered in the session: a longer form, a secret, or an automation's standing approval.
    Session { question: &'a str },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Allow,
    Deny,
    Pick(usize),
}

/// The request run `root` is waiting on.
pub(super) fn of<'a>(s: &'a App, root: &str) -> Option<Request<'a>> {
    let (permission, form) = s.family_requests(root);
    let id = permission.or(form)?;
    let pending = s.pending.iter().find(|pending| pending.id() == id)?;
    let ask = match pending {
        Pending::Permission { automation: Some(job), .. } => Ask::Session { question: &job.name },
        Pending::Permission { action, resources, message, input, .. } => {
            let shell = matches!(action.as_str(), "shell" | "bash");
            // Tool-wide requests name "*" in place of a target; the dock leaves those out too.
            let everything = !shell && action != "external_directory" && resources.as_slice() == ["*"] && !input.is_empty();
            let targets = if everything { &[][..] } else { resources.as_slice() };
            let body = input.iter().chain(targets).map(String::as_str).collect::<Vec<_>>().join("\n");
            Ask::Permission { message, body: if body.is_empty() { action.clone() } else { body } }
        }
        Pending::Form { title, fields, secret, .. } => {
            let first = fields.first();
            let question = first
                .and_then(|field| [&field.description, &field.title].into_iter().find(|words| !words.is_empty()))
                .unwrap_or(title);
            match fields.as_slice() {
                [field]
                    if secret.is_none()
                        && field.kind == FieldKind::Text
                        && (1..=CHOICES).contains(&field.options.len())
                        && whole(question) =>
                {
                    Ask::Choice { field: &field.key, question, options: &field.options, own: field.custom }
                }
                _ => Ask::Session { question },
            }
        }
    };
    let asker = pending.session();
    let from = (asker != root).then(|| s.session_untracked(asker).map_or("Subagent", |info| &*info.title));
    Some(Request { id, from, ask })
}

fn whole(words: &str) -> bool {
    words.len() <= CHARS && words.lines().count() <= LINES
}

/// As much of `words` as Activity shows.
fn head(words: &str) -> String {
    let mut out = words.lines().take(LINES).collect::<Vec<_>>().join("\n");
    if out.len() > CHARS {
        out.truncate(out.floor_char_boundary(CHARS));
    }
    out
}

impl Request<'_> {
    pub(super) fn takes(&self, answer: Answer) -> bool {
        match (&self.ask, answer) {
            (Ask::Permission { message, body }, Answer::Allow) => whole(body) && whole(message),
            (Ask::Permission { .. }, Answer::Deny) => true,
            (Ask::Choice { options, .. }, Answer::Pick(at)) => at < options.len(),
            _ => false,
        }
    }

    /// The keys that answer it, for the footer.
    pub(super) fn keys(&self) -> Vec<(String, &'static str)> {
        match &self.ask {
            Ask::Permission { .. } => [(Answer::Allow, "A", "ALLOW ONCE"), (Answer::Deny, "D", "DENY")]
                .into_iter()
                .filter(|&(answer, ..)| self.takes(answer))
                .map(|(_, key, word)| (key.to_owned(), word))
                .collect(),
            Ask::Choice { options, .. } if options.len() > 1 => vec![(format!("1–{}", options.len()), "ANSWER")],
            Ask::Choice { .. } => vec![("1".to_owned(), "ANSWER")],
            Ask::Session { .. } => Vec::new(),
        }
    }
}

pub(super) fn answer_for(key: &str) -> Option<Answer> {
    match key {
        "a" | "A" => Some(Answer::Allow),
        "d" | "D" => Some(Answer::Deny),
        _ => key.parse::<usize>().ok().filter(|n| (1..=CHOICES).contains(n)).map(|n| Answer::Pick(n - 1)),
    }
}

/// Whether request `id` has been in front of you, since `moved`, long enough for a key to answer.
pub(super) fn settled(s: &App, id: &str, moved: i64) -> bool {
    let asked = s.sidebar_inbox.asked.get(id).copied().unwrap_or(0);
    *s.now_ms - asked.max(moved) >= SETTLE
}

/// Sends `answer` to request `id` if run `root` is still waiting on that very request.
pub(super) fn send(s: &mut App, root: &str, id: &str, answer: Answer) -> bool {
    let Some(request) = of(s, root).filter(|request| request.id == id && request.takes(answer)) else { return false };
    if busy(s, id) {
        return false;
    }
    let choice = match (&request.ask, answer) {
        (Ask::Choice { field, options, .. }, Answer::Pick(at)) => {
            let mut answers = serde_json::Map::new();
            answers.insert((*field).to_owned(), options[at].value.clone().into());
            Some(answers)
        }
        _ => None,
    };
    match choice {
        Some(answers) => s.send_form(id, Action::Reply(answers.into())),
        None => s.reply_permission(id, if answer == Answer::Allow { "once" } else { "reject" }),
    }
    true
}

fn busy(s: &App, id: &str) -> bool {
    s.kernel.slots.get(&crate::permission::PERMISSION_SENT).for_server(s.checkout.active_untracked()).busy(id)
}

/// The request under its row's title: what is asked, then the keys that answer it. `selected`
/// shows each key's cap, since the keyboard answers the selected row.
pub(super) fn view(s: &App, p: &Pal, root: &str, request: &Request<'_>, selected: bool) -> El {
    let live = !busy(s, request.id);
    let cap = |key: &'static str| selected.then_some(key);
    let mut out = col().key(format!("activity-request-{}", request.id)).w_full().pt(7.0).pb(3.0).gap(9.0);
    if let Some(from) = request.from {
        out = out.child(text(format!("From {from}")).font(WORDS).color(p.muted).w_full().truncate_fade());
    }
    let open = |label: &str| {
        let root = root.to_owned();
        let face = key_face(p, format!("activity-open-{root}"), label, cap("⏎"), true);
        face.on_press(move |s: &mut App, tx: &mut Tx| center::open(s, &root, tx))
    };
    match &request.ask {
        Ask::Permission { message, body } => {
            let shown = head(body);
            let cut = !request.takes(Answer::Allow);
            let block = col()
                .w_full()
                .px(10.0)
                .py(7.0)
                .fill(p.bg_deep)
                .border(1.0, p.border)
                .child(text(shown).font(CODE).color(p.text).wrap_anywhere().dir(Direction::Ltr));
            let deny = act(p, root, request.id, t!("ui.permission.deny"), cap("D"), Answer::Deny, live);
            let mut keys = row().w_full().gap(8.0).center_y().flex_wrap();
            if cut {
                let note = "Too long to show here. Open the session to read all of it.";
                out = out.children((!message.is_empty()).then(|| words(p, &head(message)))).child(block).child(
                    text(note).font(WORDS).color(p.warning).w_full().wrap_anywhere(),
                );
            } else {
                out = out.children((!message.is_empty()).then(|| words(p, message))).child(block);
                keys = keys.child(act(p, root, request.id, t!("ui.permission.allowOnce"), cap("A"), Answer::Allow, live));
            }
            out.child(keys.child(deny).child(open("Open")))
        }
        Ask::Choice { question, options, own, .. } => {
            let list = options.iter().enumerate().map(|(at, option)| choice(p, root, request.id, at, option, live));
            out.child(words(p, question))
                .child(col().w_full().gap(4.0).children(list))
                .child(row().w_full().child(open(if *own { "Write an answer" } else { "Open" })))
        }
        Ask::Session { question } => out
            .children((!question.is_empty()).then(|| words(p, &head(question))))
            .child(row().w_full().child(open("Answer in session"))),
    }
}

fn words(p: &Pal, words: &str) -> El {
    text(words.to_owned()).font(WORDS).color(p.text).w_full().wrap_anywhere().dir(Direction::Auto)
}

fn press(el: El, root: &str, id: &str, answer: Answer) -> El {
    let (root, id) = (root.to_owned(), id.to_owned());
    el.on_press(move |s: &mut App, tx: &mut Tx| {
        center::answer(s, &root, &id, answer);
        tx.instant();
    })
}

/// Allow is lit and cut as the permission dock's own approving key is; the rest are outlined.
fn act(p: &Pal, root: &str, id: &str, label: &str, cap: Option<&'static str>, answer: Answer, live: bool) -> El {
    let allow = answer == Answer::Allow;
    let face = key_face(p, format!("activity-{}-{id}", if allow { "allow" } else { "deny" }), label, cap, !allow);
    if live { press(face, root, id, answer) } else { face.disabled(true).focusable(false).opacity(0.45) }
}

fn key_face(p: &Pal, key: String, label: &str, cap: Option<&'static str>, quiet: bool) -> El {
    let ink = if quiet { p.text } else { p.q.submit_text };
    let face = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .h(26.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .focus_inset(p)
        .preserve_focus_on_press(true)
        .child(text(label.to_owned()).font(KEY).color(ink))
        .children(cap.map(|cap| text(cap).font(KEY).color(ink.alpha(0.6)).a11y_hidden()));
    if quiet { face.border(1.0, p.border).hover(p.hover).press(p.pressed) } else { face.fill(p.q.submit) }
}

fn choice(p: &Pal, root: &str, id: &str, at: usize, option: &FieldOption, live: bool) -> El {
    let label = if option.label.is_empty() { &option.value } else { &option.label };
    let face = row()
        .key(format!("activity-pick-{id}-{at}"))
        .role("button")
        .label(label.clone())
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(12.0)
        .items_start()
        .border(1.0, p.border)
        .fill(Color::TRANSPARENT)
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .preserve_focus_on_press(true)
        .child(el().h(18.0).center().child(text((at + 1).to_string()).font(KEY).color(p.warning)))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(label.clone()).font(WORDS).color(p.text).wrap_anywhere())
                .children((!option.description.is_empty()).then(|| {
                    text(option.description.clone()).font(WORDS).color(p.muted).wrap_anywhere()
                })),
        );
    if live { press(face, root, id, Answer::Pick(at)) } else { face.disabled(true).focusable(false).opacity(0.45) }
}
