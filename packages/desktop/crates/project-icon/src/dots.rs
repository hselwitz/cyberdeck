//! A project's icon as a square drawing for a page's dot grid: its shape in one or two
//! colours, without the tile behind it.

use std::collections::HashMap;

use rune::Color;

use crate::funky::{self, Cell};
use crate::pixels::RgbaImage;
use crate::styles::hash;
use crate::{Icons, Project, Shown};

/// A block of the drawing, in dots.
#[derive(Clone, Copy, Debug)]
pub struct DotRun {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// None for an icon without a colour of its own (black, white or gray).
    pub color: Option<Color>,
}

impl Icons {
    /// `project`'s icon, `side` dots each way (a multiple of 5, the generated sprite's cells).
    /// None for an image with no shape to draw, such as a photo.
    pub fn dots<'a>(&self, project: impl Into<Project<'a>>, side: u32) -> Option<Vec<DotRun>> {
        let project = project.into();
        match self.found(&project) {
            Some(Shown::Tile(_, src) | Shown::Mark(_, src) | Shown::Vector(_, _, src)) => image(&src, side),
            None => Some(sprite(if project.name.is_empty() { project.id } else { project.name }, side / 5)),
        }
    }
}

fn sprite(seed: &str, cell: u32) -> Vec<DotRun> {
    let h = hash(seed);
    (0..25).filter_map(|i| {
        let (x, y) = (i % 5, i / 5);
        let hue = match funky::sprite(h, x, y) {
            Cell::Off => return None,
            Cell::On => funky::sprite_hue(h),
            Cell::Eye(hue) => hue,
        };
        Some(DotRun { x: x * cell, y: y * cell, w: cell, h: cell, color: Some(funky::color(hue)) })
    }).collect()
}

/// The image's shape: what's opaque, or on a filled tile what stands out from its commonest colour.
fn image(src: &RgbaImage, side: u32) -> Option<Vec<DotRun>> {
    let (w, h) = src.dimensions();
    if w < side || h < side {
        return None;
    }
    let at = |x: u32, y: u32| src.get_pixel((x * 2 + 1) * w / (side * 2), (y * 2 + 1) * h / (side * 2)).0;
    let all: Vec<[u8; 4]> = (0..side * side).map(|i| at(i % side, i / side)).collect();
    let opaque = |c: &[u8; 4]| c[3] >= 128;
    let ground = (all.iter().filter(|c| opaque(c)).count() * 10 > all.len() * 7).then(|| commonest(&all));
    let on: Vec<bool> = all.iter().map(|c| opaque(c) && ground.is_none_or(|g| far(*c, g))).collect();
    let count = on.iter().filter(|on| **on).count();
    if count * 25 < all.len() || count * 10 > all.len() * 7 {
        return None;
    }
    let ink = all.iter().zip(&on).filter(|(_, on)| **on).fold([0u32; 3], |sum, (c, _)| std::array::from_fn(|i| sum[i] + u32::from(c[i])));
    let ink = ink.map(|v| (v / count as u32) as u8);
    // A white logo on a coloured tile is known by the tile's colour.
    let color = [Some(ink), ground.map(|[r, g, b, _]| [r, g, b])].into_iter().flatten().max_by_key(|c| spread(*c))
        .filter(|c| spread(*c) > 40).map(|[r, g, b]| Color::srgb_u8(r, g, b));
    let runs = (0..side).flat_map(|y| {
        let row = &on[(y * side) as usize..][..side as usize];
        let mut x = 0;
        row.chunk_by(|a, b| a == b).filter_map(move |run| {
            let (start, w) = (x, run.len() as u32);
            x += w;
            run[0].then_some(DotRun { x: start, y, w, h: 1, color })
        }).collect::<Vec<_>>()
    });
    Some(runs.collect())
}

/// One of the commonest colours, matched to the nearest sixteenth of each channel.
fn commonest(all: &[[u8; 4]]) -> [u8; 4] {
    let mut seen: HashMap<[u8; 4], (usize, [u8; 4])> = HashMap::new();
    for c in all {
        seen.entry(c.map(|v| v >> 4)).or_insert((0, *c)).0 += 1;
    }
    seen.into_values().max().map_or([0; 4], |(_, c)| c)
}

fn far(a: [u8; 4], b: [u8; 4]) -> bool {
    (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum::<u32>() > 120
}

/// How far a colour is from gray.
fn spread(c: [u8; 3]) -> u8 {
    c.iter().max().zip(c.iter().min()).map_or(0, |(hi, lo)| hi - lo)
}
