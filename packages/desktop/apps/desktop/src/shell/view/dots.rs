//! The faint 16 pt dot grid: texture behind Home, the new-session page and a conversation,
//! and what draws a project's icon in it.

use rune::{El, el, row};

use crate::App;
use crate::palette::Pal;

/// The grid's cell, in pt.
const CELL: f32 = 16.0;
/// How far a margin's dots take to fade towards the text, and how much of them the page then hides.
const FADE: f32 = 120.0;
const VEIL: f32 = 0.6;
/// The project icon's sides in dots, the largest that fits first, and its least distance in pt
/// from the page's right and bottom.
const ICON: [u32; 2] = [25, 20];
const ICON_INSET: [f32; 2] = [52.0, 40.0];

thread_local! {
    /// One cell at 2×: a 2 px dot in its top-left corner, alpha only.
    static GRID: rune::Pixels = tile(|x, y| if x < 2 && y < 2 { 1.0 } else { 0.0 });
    /// One cell at 2× with a larger dot, centred [`BIG_AT`] in from its top-left corner.
    static BIG: rune::Pixels = tile(|x, y| {
        let from = |v: usize| v as f32 + 0.5 - BIG_AT * 2.0;
        (3.0 - from(x).hypot(from(y))).clamp(0.0, 1.0)
    });
}
const BIG_AT: f32 = 8.0;

fn tile(alpha: impl Fn(usize, usize) -> f32) -> rune::Pixels {
    let rgba = (0..32 * 32).flat_map(|i| [255, 255, 255, (alpha(i % 32, i / 32) * 255.0) as u8]).collect();
    rune::Pixels::from_rgba(32, 32, rgba)
}

/// The grid, behind everything on its page.
pub(super) fn grid(p: &Pal) -> El { grid_at(p, if p.dark { 0.24 } else { 0.22 }) }

fn grid_at(p: &Pal, strength: f32) -> El {
    GRID.with(|tile| {
        el().key("deck-grid").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .pixels_tile(tile, [CELL, CELL])
            .pixels_tint(p.text.alpha(strength))
            .inert().a11y_hidden()
    })
}

/// The grid beside a `column` pt wide conversation: whole at the panel's edges and faint under
/// the text, which it would crowd at full strength. The fade shortens to fit a narrow margin, so
/// a small window keeps the texture.
pub(super) fn margins(p: &Pal, column: f32) -> El {
    let (clear, veil) = (p.bg_base.alpha(0.0), p.bg_base.alpha(VEIL));
    let fade = |angle: f32| el().w_full().max_w(FADE).h_full().linear_gradient(angle, [(0.0, clear), (1.0, veil)]);
    let side = || row().grow(1.0).w(0.0).h_full();
    let quarter = std::f32::consts::FRAC_PI_2;
    el().key("deck-margins").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).paint_order(-1).clip_soft(0.0)
        .inert().a11y_hidden()
        .child(grid_at(p, if p.dark { 0.26 } else { 0.36 }))
        .child(row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .child(side().justify_end().child(fade(quarter)))
            .child(el().w(column).shrink().h_full().fill(veil))
            .child(side().child(fade(-quarter))))
}

/// The project's icon, drawn by the grid itself: the dots inside it are larger and take its
/// colour. It sits low in the right half of a `page` with room for it below `above`.
pub(super) fn icon(s: &App, p: &Pal, project: &opencode_kit::model::Project, page: (f32, f32), above: f32) -> Option<El> {
    let at = |dots: u32, length: f32, inset: f32| ((length - inset) / CELL - dots as f32).floor() * CELL;
    let (dots, x, y) = ICON.into_iter().map(|dots| (dots, at(dots, page.0, ICON_INSET[0]), at(dots, page.1, ICON_INSET[1])))
        .find(|(_, x, y)| *x >= page.0 / 2.0 && *y >= above)?;
    let art = s.appearance_state.icons.dots(project, dots)?;
    let side = dots as f32 * CELL;
    // The grid's own dots are centred half a point into their cells.
    let nudge = 0.5 - BIG_AT;
    Some(BIG.with(|tile| {
        el().key("deck-project").absolute(x + nudge, y + nudge).size(side, side).inert().a11y_hidden()
            .children(art.into_iter().map(|run| {
                el().absolute(run.x as f32 * CELL, run.y as f32 * CELL).size(run.w as f32 * CELL, run.h as f32 * CELL)
                    .pixels_tile(tile, [CELL, CELL])
                    .pixels_tint(run.color.map_or(p.text, |c| c.mix(p.text, 0.25)).alpha(0.55))
            }))
    }))
}
