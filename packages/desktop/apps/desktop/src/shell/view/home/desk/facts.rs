//! What Home's front page reads beyond the session list: the last thing each task said, the file
//! it left, and how many files wait uncommitted in each project's checkout. It reads while Home
//! shows, a few at a time, keeping what it knew until the new answer lands.

use super::*;
use rune::Tracked;
use rustc_hash::FxHashMap;
use std::cell::Cell;

/// The most reads out at once, so a long list never floods the server or the disk.
const READS: usize = 4;
/// The longest line kept of what a task said.
const SAID_CHARS: usize = 240;
/// The most entries looked at in a task's folder.
const FOLDER_ENTRIES: usize = 256;

#[derive(Default)]
pub(super) struct Facts {
    tasks: FxHashMap<String, Fact<Left>>,
    checkouts: FxHashMap<String, Fact<Option<usize>>>,
    visit: Visit,
    /// Reads answered so far. How many are out can't tell two polls apart: a whole batch may go out
    /// and land between them.
    landed: u64,
    /// What the last poll read, so one that would find the same does nothing.
    polled: Cell<Option<Stamp>>,
}

type Stamp = ([u64; 5], bool, Listed);

/// Checkouts are counted again each time Home comes on screen.
#[derive(Clone, Copy, Default)]
enum Visit {
    #[default]
    Away,
    Home { since: i64 },
}

/// A read's answer, as of the moment `at` names, and the one before it while it's out.
enum Fact<T> {
    Asked { at: i64, was: T },
    Known { at: i64, now: T },
}

impl<T: Default> Fact<T> {
    fn at(&self) -> i64 {
        match self {
            Self::Asked { at, .. } | Self::Known { at, .. } => *at,
        }
    }

    fn value(&self) -> &T {
        match self {
            Self::Asked { was, .. } => was,
            Self::Known { now, .. } => now,
        }
    }

    fn asked(&self) -> bool {
        matches!(self, Self::Asked { .. })
    }

    fn ask(facts: &mut FxHashMap<String, Self>, key: &str, at: i64) {
        let was = match facts.remove(key) {
            Some(Self::Asked { was, .. } | Self::Known { now: was, .. }) => was,
            None => T::default(),
        };
        facts.insert(key.to_owned(), Self::Asked { at, was });
    }

    /// Lands the answer to the read asked `at`; a failed one keeps what was known.
    fn land(facts: &mut FxHashMap<String, Self>, key: &str, at: i64, answer: Option<T>) {
        let Some(fact) = facts.get_mut(key).filter(|fact| fact.asked() && fact.at() == at) else { return };
        let Self::Asked { was, .. } = fact else { return };
        let now = answer.unwrap_or_else(|| std::mem::take(was));
        *fact = Self::Known { at, now };
    }
}

/// What a task came back with.
#[derive(Default)]
struct Left {
    said: Option<String>,
    file: Option<String>,
}

impl Facts {
    pub(super) fn said(&self, id: &str) -> Option<&str> {
        self.tasks.get(id)?.value().said.as_deref()
    }

    pub(super) fn file(&self, id: &str) -> Option<&str> {
        self.tasks.get(id)?.value().file.as_deref()
    }

    pub(super) fn uncommitted(&self, dir: &str) -> Option<usize> {
        *self.checkouts.get(dir)?.value()
    }

    /// What the cache holds, for the memory report.
    fn heap_bytes(&self) -> usize {
        let entry = size_of::<(String, Fact<Left>)>().max(size_of::<(String, Fact<Option<usize>>)>()) + 1;
        let words = |text: &Option<String>| text.as_ref().map_or(0, String::capacity);
        (self.tasks.capacity() + self.checkouts.capacity()) * entry
            + self.tasks.iter().map(|(id, fact)| id.capacity() + words(&fact.value().said) + words(&fact.value().file)).sum::<usize>()
            + self.checkouts.keys().map(String::capacity).sum::<usize>()
    }

    fn out(&self) -> usize {
        self.tasks.values().filter(|fact| fact.asked()).count() + self.checkouts.values().filter(|fact| fact.asked()).count()
    }
}

pub(crate) fn heap_bytes(s: &App) -> usize {
    s.kernel.slots.try_untracked(&DESK).map_or(0, |desk| desk.facts.heap_bytes())
}

pub(crate) fn poll(s: &mut App, _: f64, tx: &mut Tx) -> bool {
    let shown = s.home_shown();
    let desk = s.kernel.slots.untracked(&DESK);
    match (shown, desk.facts.visit) {
        (false, Visit::Away) => return false,
        (false, Visit::Home { .. }) => {
            let desk = s.kernel.slots.get_mut(&DESK);
            desk.ask.step(AskEvent::Leave);
            desk.listed = Listed::Latest;
            desk.drag = Drag::Away;
            // A read left out when its server went away would otherwise hold its place for good.
            desk.facts = Facts {
                tasks: std::mem::take(&mut desk.facts.tasks).into_iter().filter(|(_, fact)| !fact.asked()).collect(),
                checkouts: std::mem::take(&mut desk.facts.checkouts).into_iter().filter(|(_, fact)| !fact.asked()).collect(),
                ..Facts::default()
            };
            return false;
        }
        (true, Visit::Away) => {
            let since = *s.now_ms;
            s.kernel.slots.get_mut(&DESK).facts.visit = Visit::Home { since };
            start::focus(s, tx);
        }
        (true, Visit::Home { .. }) => {}
    }
    let ready = matches!(crate::projects::home::list_view(s), opencode_servers::home_load::ListView::Ready { .. });
    let desk = s.kernel.slots.untracked(&DESK);
    let out = desk.facts.out();
    let stamp = (
        [
            Tracked::version(&s.sessions),
            Tracked::version(&s.projects),
            Tracked::version(&s.pending),
            Tracked::version(&s.running),
            desk.facts.landed,
        ],
        ready,
        desk.listed,
    );
    if desk.facts.polled.replace(Some(stamp)) == Some(stamp) || !ready {
        return false;
    }
    let mut changed = settle_ask(s);
    if s.live() && out < READS {
        changed |= read(s, READS - out);
    }
    changed
}

/// Opens the first waiting request on arriving, and shuts one that's been answered.
fn settle_ask(s: &mut App) -> bool {
    let event = match &s.kernel.slots.untracked(&DESK).ask {
        Ask::Arriving => AskEvent::Arrive { first: project_rows::first_waiting(s) },
        Ask::Open(run) if !s.marks_snapshot().marks_for_root(run).attention => AskEvent::Toggle(run.clone()),
        Ask::Open(_) | Ask::Shut => return false,
    };
    s.kernel.slots.get_mut(&DESK).ask.step(event);
    true
}

/// Starts up to `room` of the reads the page is missing. True when any went out.
fn read(s: &mut App, room: usize) -> bool {
    let facts = &s.kernel.slots.untracked(&DESK).facts;
    let Visit::Home { since } = facts.visit else { return false };
    let here = crate::servers::runtime::is_local_sidecar(crate::servers::runtime::active(s));
    let listed: Vec<&SessionInfo> = task_rows::all(s).into_iter().take(task_rows::limit(s)).collect();
    let tasks: Vec<(String, String, i64)> = listed.iter()
        .filter(|info| facts.tasks.get(info.id.as_str()).is_none_or(|fact| fact.at() != info.updated) && !s.busy(&info.id))
        .take(room)
        .map(|info| (info.id.to_string(), info.directory.as_str().to_owned(), info.updated))
        .collect();
    let mut checkouts: Vec<(String, i64)> = Vec::new();
    if here && cfg!(target_os = "macos") && tasks.len() < room {
        // Again after each run that ends in the checkout.
        let mut ended: FxHashMap<&str, i64> = FxHashMap::default();
        for info in s.sessions.iter() {
            let idle = info.idle.get().unwrap_or(0);
            let last = ended.entry(info.directory.as_str()).or_default();
            *last = idle.max(*last);
        }
        checkouts = project_rows::fixed(s).into_iter()
            .map(|project| (project.directory.clone(), since.max(ended.get(project.directory.as_str()).copied().unwrap_or(0))))
            .filter(|(dir, at)| facts.checkouts.get(dir).is_none_or(|fact| fact.at() != *at))
            .take(room - tasks.len())
            .collect();
    }
    if tasks.is_empty() && checkouts.is_empty() {
        return false;
    }
    let keep: rustc_hash::FxHashSet<String> = listed.iter().map(|info| info.id.to_string())
        .chain(project_rows::fixed(s).into_iter().map(|project| project.directory.clone()))
        .collect();
    let facts = &mut s.kernel.slots.get_mut(&DESK).facts;
    facts.tasks.retain(|id, _| keep.contains(id));
    facts.checkouts.retain(|dir, _| keep.contains(dir));
    for (id, _, at) in &tasks {
        Fact::ask(&mut facts.tasks, id, *at);
    }
    for (dir, at) in &checkouts {
        Fact::ask(&mut facts.checkouts, dir, *at);
    }
    for (id, dir, at) in tasks {
        s.job_async(move |server| async move {
            let page = server.read_message_page(&format!("/api/session/{id}/message?limit=12&order=desc"), false, false).await;
            let left = page.ok().map(|(page, _)| Left { said: last_words(&page.messages), file: here.then(|| newest_file(&dir)).flatten() });
            Box::new(move |s: &mut App, tx: &mut Tx| {
                let facts = &mut s.kernel.slots.get_mut(&DESK).facts;
                facts.landed += 1;
                Fact::land(&mut facts.tasks, &id, at, left);
                tx.instant();
            }) as crate::jobs::Apply
        });
    }
    for (dir, at) in checkouts {
        s.job_after(std::time::Duration::ZERO, move |_| {
            let files = crate::files::workbench::count_changed(&dir);
            Box::new(move |s: &mut App, tx: &mut Tx| {
                let facts = &mut s.kernel.slots.get_mut(&DESK).facts;
                facts.landed += 1;
                Fact::land(&mut facts.checkouts, &dir, at, Some(files));
                tx.instant();
            })
        });
    }
    true
}

/// The first line of the newest reply with words in it.
fn last_words(messages: &[model::Message]) -> Option<String> {
    messages.iter()
        .filter_map(|message| match message {
            model::Message::Assistant(step) => Some(step),
            _ => None,
        })
        .filter_map(|step| {
            let said = step.parts.iter().rev().find_map(|part| match part {
                model::Part::Text { text } => plain_line(&text.as_cow()),
                _ => None,
            })?;
            Some((step.created, said))
        })
        .max_by_key(|(created, _)| *created)
        .map(|(_, said)| said)
}

/// `markdown`'s first line of prose, without its marks.
fn plain_line(markdown: &str) -> Option<String> {
    let line = markdown.lines().map(str::trim)
        .find(|line| line.chars().any(char::is_alphanumeric) && !line.starts_with("```") && !line.starts_with('|'))?;
    let mut rest = line.trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let mut plain = String::with_capacity(rest.len().min(SAID_CHARS));
    while let Some(at) = rest.find(['*', '`', '[']) {
        plain.push_str(&rest[..at]);
        let mark = &rest[at..];
        // A link says its label.
        let link = mark.strip_prefix('[')
            .and_then(|label| label.split_once("]("))
            .and_then(|(label, target)| Some((label, target.split_once(')')?.1)));
        rest = match link {
            Some((label, after)) => {
                plain.extend(label.chars().filter(|c| !matches!(c, '*' | '`')));
                after
            }
            None => {
                if mark.starts_with('[') {
                    plain.push('[');
                }
                &mark[1..]
            }
        };
    }
    plain.push_str(rest);
    Some(plain.chars().take(SAID_CHARS).collect())
}

/// The newest file a task left at the top of its folder.
fn newest_file(dir: &str) -> Option<String> {
    std::fs::read_dir(dir).ok()?
        .take(FOLDER_ENTRIES)
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok().filter(|name| !name.starts_with('.'))?;
            Some((entry.metadata().ok()?.modified().ok()?, name))
        })
        .max()
        .map(|(_, name)| name)
}

/// The demo's task results, which a live window reads from its server.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn seed(desk: &mut Desk, id: &str, said: &str, file: Option<&str>) {
    let now = Left { said: Some(said.to_owned()), file: file.map(str::to_owned) };
    desk.facts.tasks.insert(id.to_owned(), Fact::Known { at: 0, now });
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn seed_checkout(desk: &mut Desk, dir: &str, files: usize) {
    desk.facts.checkouts.insert(dir.to_owned(), Fact::Known { at: 0, now: Some(files) });
}
