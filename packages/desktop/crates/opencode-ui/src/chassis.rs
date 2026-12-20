//! Cyberdeck's chassis: panels set flush, split by 1 pt seams instead of floating cards.

use crate::palette::Pal;
use rune::{El, el};

/// The seams on a flush panel's `[top, right, bottom, left]` sides, drawn over its contents
/// (which fill the panel and would cover a border). Pin it last among the panel's children; the
/// pointer and keyboard pass through it.
pub fn seams(p: &Pal, sides: [f32; 4]) -> El {
    el().key("chassis-seams")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .border_sides(sides, p.border_muted)
        .inert()
        .a11y_hidden()
}
