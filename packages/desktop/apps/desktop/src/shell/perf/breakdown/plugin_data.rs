//! Plugin host read dependencies and Psychoscript values, by the heap they hold.
use rune_psychoscript::Data;

pub(super) fn deps_bytes(deps: &Vec<crate::plugin_host::cx::Dep>) -> usize {
    use crate::plugin_host::cx::Dep;
    deps.iter().fold(deps.capacity().saturating_mul(size_of::<Dep>()), |acc, d| {
        let extra = match d {
            Dep::Session(s)
            | Dep::StoredPanels(s)
            | Dep::SplitPane(s)
            | Dep::Tooltip(s)
            | Dep::Contract(s)
            | Dep::Dev(s)
            | Dep::Diff(s)
            | Dep::DiffView(s)
            | Dep::DiffTotals(s)
            | Dep::DiffTree(s)
            | Dep::DiffMeta(s)
            | Dep::NarrowReview(s)
            | Dep::Files(s)
            | Dep::FilesTree(s)
            | Dep::Terminals(s)
            | Dep::TerminalScreen(s)
            | Dep::TimelineTurns(s)
            | Dep::Comments(s)
            | Dep::Resource(_, s)
            | Dep::Popover(_, s)
            | Dep::Dialog(_, s)
            | Dep::Panel(_, s)
            | Dep::LayoutScroll(_, s)
            | Dep::Embed(_, s)
            | Dep::AuxWindow(_, s)
            | Dep::Video(_, s) => s.capacity(),
            Dep::Model(a, b) | Dep::FilesMissing(a, b) | Dep::FilesDoc(a, b) => {
                a.capacity().saturating_add(b.capacity())
            }
            Dep::Routed
            | Dep::Sessions
            | Dep::Models
            | Dep::Store(_, _)
            | Dep::MemoryStore(_, _)
            | Dep::Editor(_, _)
            | Dep::Flyout(_)
            | Dep::AnyDialog
            | Dep::SideWidth
            | Dep::Narrow
            | Dep::Locale
            | Dep::ReducedMotion
            | Dep::HostWindowCount
            | Dep::Server
            | Dep::Servers
            | Dep::Console
            | Dep::Perf
            | Dep::DiffMode
            | Dep::Sidebar
            | Dep::Plugin(_)
            | Dep::Office(_)
            | Dep::Updater
            | Dep::Browser
            | Dep::EmbedEngine
            | Dep::AuxWindows(_)
            | Dep::Image(_, _)
            | Dep::VideoHandle(_, _)
            | Dep::VideoControls(_, _)
            | Dep::Composer
            | Dep::ComposerText
            | Dep::Tabs
            | Dep::PeerSessions(_)
            | Dep::AllSessions
            | Dep::TimelineActive
            | Dep::ComposerFocus
            | Dep::CustomDiff(_) | Dep::Route | Dep::Shaders | Dep::ComposerAgent | Dep::ComposerSelection | Dep::ComposerEmpty => 0,
            Dep::Registry(id) => id.capacity(),
        };
        acc.saturating_add(extra)
    })
}

pub(super) fn data_bytes(root: &Data) -> usize {
    if matches!(root, Data::Nil | Data::Bool(_) | Data::Integer(_) | Data::Number(_)) {
        return 0;
    }
    const MAX_NODES: usize = 16_384;
    let mut total = 0usize;
    let mut visited = 0usize;
    let mut stack = vec![root];
    while let Some(v) = stack.pop() {
        visited += 1;
        if visited > MAX_NODES {
            break;
        }
        let room = MAX_NODES.saturating_sub(visited.saturating_add(stack.len()));
        match v {
            Data::String(s) => total = total.saturating_add(s.capacity()),
            Data::Bytes(b) => total = total.saturating_add(b.capacity()),
            Data::List(items) => {
                total = total.saturating_add(items.capacity().saturating_mul(size_of::<Data>()));
                stack.extend(items.iter().take(room));
            }
            Data::Map(map) => {
                total = total.saturating_add(map.len().saturating_mul(size_of::<(String, Data)>()));
                for (k, val) in map.iter().take(room) {
                    total = total.saturating_add(k.capacity());
                    stack.push(val);
                }
            }
            Data::Nil | Data::Bool(_) | Data::Integer(_) | Data::Number(_) => {}
        }
    }
    total
}
