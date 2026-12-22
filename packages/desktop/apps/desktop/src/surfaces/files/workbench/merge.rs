//! Two sets of edits to one text, combined line by line. Pure: it reads and changes nothing else.
use rune_kit::diff::{FileDiff, Side};
use std::ops::Range;

/// What it takes to bring `theirs` into `mine`.
pub(super) struct Merged {
    /// Lines only they changed: the bytes of `mine` to replace, in order, and with what.
    pub edits: Vec<(Range<usize>, String)>,
    /// `theirs`, with the old lines still in place at each spot. Merging again from here finds
    /// the same spots, and none once they are settled.
    pub base: String,
    /// Lines both changed, and not to the same thing.
    pub spots: Vec<Spot>,
}

pub(super) struct Spot {
    /// Its bytes in `mine` once the edits are in.
    pub mine: Range<usize>,
    /// Its bytes in [`Merged::base`].
    pub base: Range<usize>,
    pub theirs: String,
}

pub(super) fn merge(base: &str, mine: &str, theirs: &str) -> Merged {
    let (ours, others) = (hunks(base, mine), hunks(base, theirs));
    let (base_at, mine_at, theirs_at) = (starts(base), starts(mine), starts(theirs));
    let mut out = Merged { edits: vec![], base: String::with_capacity(theirs.len()), spots: vec![] };
    let (mut i, mut j) = (0, 0);
    // How far each side has moved from the old text's line numbers, and the edits from `mine`'s bytes.
    let (mut our_shift, mut their_shift, mut grown) = (0, 0, 0);
    let mut done = 0;
    loop {
        let (our_first, their_first) = (i, j);
        let ours_next = match (ours.get(i), others.get(j)) {
            (None, None) => break,
            (Some(a), Some(b)) => (a.0.start, a.0.end) <= (b.0.start, b.0.end),
            (a, _) => a.is_some(),
        };
        let mut span = if ours_next { i += 1; ours[i - 1].0.clone() } else { j += 1; others[j - 1].0.clone() };
        loop {
            if let Some((lines, _)) = ours.get(i).filter(|h| meet(&span, &h.0)) {
                span.end = span.end.max(lines.end);
                i += 1;
            } else if let Some((lines, _)) = others.get(j).filter(|h| meet(&span, &h.0)) {
                span.end = span.end.max(lines.end);
                j += 1;
            } else {
                break;
            }
        }
        let m = bytes(&mine_at, &span, &mut our_shift, &ours[our_first..i]);
        let t = bytes(&theirs_at, &span, &mut their_shift, &others[their_first..j]);
        let old = base_at[span.start]..base_at[span.end];
        out.base.push_str(&base[done..old.start]);
        done = old.end;
        let (old, theirs) = (&base[old], &theirs[t]);
        if i == our_first {
            grown += theirs.len() as isize - m.len() as isize;
            out.base.push_str(theirs);
            out.edits.push((m, theirs.to_owned()));
        } else if j == their_first || mine[m.clone()] == *theirs {
            out.base.push_str(if j == their_first { old } else { theirs });
        } else {
            let at = out.base.len();
            out.base.push_str(old);
            let moved = |b: usize| b.saturating_add_signed(grown);
            out.spots.push(Spot { mine: moved(m.start)..moved(m.end), base: at..out.base.len(), theirs: theirs.to_owned() });
        }
    }
    out.base.push_str(&base[done..]);
    out
}

/// Whether two runs of old lines have a line in common. A run without lines is a place between
/// two, and new text there has no certain order beside other changes that touch it.
fn meet(a: &Range<usize>, b: &Range<usize>) -> bool {
    if a.is_empty() || b.is_empty() {
        return a.start <= b.end && b.start <= a.end;
    }
    a.start < b.end && b.start < a.end
}

/// The bytes that stand for old lines `span` in a text changed by `hunks`.
fn bytes(starts: &[usize], span: &Range<usize>, shift: &mut isize, hunks: &[(Range<usize>, Range<usize>)]) -> Range<usize> {
    let start = span.start.saturating_add_signed(*shift);
    *shift += hunks.iter().map(|(old, new)| new.len() as isize - old.len() as isize).sum::<isize>();
    starts[start]..starts[span.end.saturating_add_signed(*shift)]
}

/// Where each line of `text` starts, and its end.
fn starts(text: &str) -> Vec<usize> {
    let mut at = 0;
    let mut all = vec![0];
    all.extend(text.split_inclusive('\n').map(|line| {
        at += line.len();
        at
    }));
    all
}

/// The lines of `old` that changed, from 0, and what they are in `new`.
fn hunks(old: &str, new: &str) -> Vec<(Range<usize>, Range<usize>)> {
    if old == new {
        return vec![];
    }
    // The differ takes these for binary files.
    if old.contains('\0') || new.contains('\0') {
        return vec![(0..starts(old).len() - 1, 0..starts(new).len() - 1)];
    }
    let lines = |h: &rune_kit::diff::Hunk, side| h.first(side) as usize - 1..h.end_u64(side) as usize - 1;
    let diff = FileDiff::from_texts_with_context("", old, new, 0);
    diff.hunks.iter().map(|h| (lines(h, Side::Old), lines(h, Side::New))).collect()
}
