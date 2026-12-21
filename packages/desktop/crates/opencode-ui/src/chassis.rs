//! Cyberdeck's chassis: panels set flush, split by 1 pt seams instead of floating cards, and
//! the few elements that take an edge cut at 45°, as the mark is.

use crate::palette::Pal;
use rune::{Color, El, Shape, el};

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

/// How far along each edge the chassis cuts a corner.
pub const CHAMFER: f32 = 7.0;

/// A 45° cut across an element's top-left corner, [`CHAMFER`] pt along each edge, as the mark's
/// cuts are: the corner painted in `behind` (what the element sits on) and, for an element with a
/// 0.5 pt outline (`Pal::ring_in`), the cut's own edge in `edge`. Rune has no cut-corner primitive, so the cut is a
/// cap laid over the corner: pin it last among the element's children. `outset` pt reaches past
/// the element's edges, over an outer ring or shadow it would otherwise leave at the corner (the
/// element must not clip its children there).
pub fn chamfer(behind: Color, edge: Option<Color>, outset: f32) -> El {
    chamfer_weighted(behind, edge.map(|edge| (edge, 0.5)), outset)
}

/// [`chamfer`] for an element whose outline is `(color, weight pt)`, such as a 1 pt `border`.
pub fn chamfer_weighted(behind: Color, edge: Option<(Color, f32)>, outset: f32) -> El {
    let (c, o) = (CHAMFER + outset, outset);
    let cap = match edge {
        // The cut's edge is a band as wide across as the outline (√2 × its weight along each
        // side), laid where the cap has taken the outline away, so it matches the outline's
        // weight and nothing paints twice where they meet.
        Some((edge, weight)) => {
            let w = c + weight * std::f32::consts::SQRT_2;
            Shape::new()
                .fill(vec![[0.0, 0.0], [w, 0.0], [0.0, w]], behind)
                .fill(vec![[c, 0.0], [w, 0.0], [0.0, w], [0.0, c]], edge)
        }
        None => Shape::new().fill(vec![[0.0, 0.0], [c + 0.5, 0.0], [0.0, c + 0.5]], behind),
    };
    el().key("chamfer")
        .pin(Some(-o), Some(-o), None, None)
        .size(c + 2.0, c + 2.0)
        .shape(cap)
        .inert()
        .a11y_hidden()
}

/// A `size` (`[w, h]` pt) face in `fill` with its top-left corner cut at [`CHAMFER`] and its
/// other corners square, for an element to paint as its own [`El::shape`] in place of a fill.
pub fn chamfered(size: [f32; 2], fill: Color) -> Shape {
    let ([w, h], c) = (size, CHAMFER);
    Shape::new().fill(vec![[c, 0.0], [w, 0.0], [w, h], [0.0, h], [0.0, c]], fill)
}

/// [`chamfered`] with a 1 pt `edge` outline along its top, its sides and the cut, and its bottom
/// left open for a frame below to carry the outline on, for a floating surface with nothing solid
/// behind its corner for a [`chamfer`] cap to paint.
pub fn chamfered_ring(size: [f32; 2], fill: Color, edge: Color) -> Shape {
    let ([w, h], c) = (size, CHAMFER);
    // The cut's inner edge runs parallel to the outer one, 1 pt in.
    let i = c + std::f32::consts::SQRT_2 - 1.0;
    Shape::new()
        .fill(vec![[c, 0.0], [w, 0.0], [w, h], [0.0, h], [0.0, c]], edge)
        .fill(vec![[i, 1.0], [w - 1.0, 1.0], [w - 1.0, h], [1.0, h], [1.0, i]], fill)
}
