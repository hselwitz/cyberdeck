//! One open file against its last commit, for the marks beside its line numbers.
use super::{evidence, selection, wait};
use opencode_kit::client::Server;
use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    io::Result,
};

#[derive(Clone)]
pub(in super::super) struct Block {
    /// The first line it covers now, from 0. For lines only taken out, the line after them.
    pub at: usize,
    pub old: String,
    pub new: String,
    pub agent: bool,
    /// Not staged, so putting the old lines back leaves the index alone.
    pub loose: bool,
}

pub(in super::super) struct Found {
    pub blocks: Vec<Block>,
    /// The blocks an agent wrote, by [`id`].
    pub agents: HashSet<u64>,
}

fn id(old: &str, new: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    (old, new).hash(&mut hash);
    hash.finish()
}

/// What changed in `path`. Without `agents`, `session`'s history says which blocks its agent wrote:
/// typing can only take blocks away from it, so a keystroke doesn't read the history again.
/// Nothing for a file Git doesn't have yet, which is all new.
pub(in super::super) fn changes(server: &Server, session: &str, dir: &str, path: &str, agents: Option<HashSet<u64>>) -> Result<Found> {
    let change = selection::read(dir, None, Some("HEAD"), path, false)?
        .into_iter()
        .find(|c| c.path == path && !c.unsupported && c.after != "000000");
    let Some(change) = change else {
        return Ok(Found { blocks: vec![], agents: agents.unwrap_or_default() });
    };
    let unstaged = selection::read(dir, None, None, path, false).unwrap_or_default();
    let agents = match agents {
        Some(agents) => agents,
        None => {
            let (evidence::Matches::Available(picks) | evidence::Matches::Unavailable(picks)) =
                wait(evidence::collect(server, session, dir, vec![change.clone()]))?;
            picks
                .iter()
                .flat_map(|pick| pick.file.parts.iter().zip(&pick.agent))
                .filter(|(_, agent)| **agent)
                .map(|(part, _)| id(&part.old, &part.new))
                .collect()
        }
    };
    let blocks = change
        .parts
        .into_iter()
        .filter(|part| !part.old.is_empty() || !part.new.is_empty())
        .map(|part| Block {
            agent: agents.contains(&id(&part.old, &part.new)),
            loose: unstaged.iter().flat_map(|c| &c.parts).any(|p| p.at == part.at && p.old == part.old && p.new == part.new),
            at: part.at,
            old: part.old,
            new: part.new,
        })
        .collect();
    Ok(Found { blocks, agents })
}
