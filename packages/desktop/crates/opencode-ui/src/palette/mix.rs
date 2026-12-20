//! Colour mixing as browsers do it, for the palette and the widgets built on it.
use rune::Color;

/// `c` at opacity `a` laid over the opaque `bg` as Chromium paints it, in sRGB: Skia
/// premultiplies the colour into 8 bits, adds the backdrop's share and rounds, so 6% accent
/// over `#151515` comes out `#181a23` where exact arithmetic gives `#171922`. Opaque, so it
/// paints alike in either blend mode.
pub fn over(bg: Color, c: Color, a: f32) -> Color {
    use rune::color::{srgb_decode, srgb_encode};
    let m = |b: f32, f: f32| srgb_decode(((a * srgb_encode(f) * 255.0).round() + (1.0 - a) * srgb_encode(b) * 255.0).round() / 255.0);
    Color { r: m(bg.r, c.r), g: m(bg.g, c.g), b: m(bg.b, c.b), a: 1.0 }
}

/// `top` over the opaque `bottom`, blended in sRGB as a browser does, as one opaque colour.
pub fn flat(top: Color, bottom: Color) -> Color {
    let srgb = |c: Color| {
        let h = c.hex();
        [1, 3, 5].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32)
    };
    let (t, b) = (srgb(top), srgb(bottom));
    let m = |i: usize| (t[i] * top.a + b[i] * (1.0 - top.a)).round() as u8;
    rune::color::hex(&format!("#{:02x}{:02x}{:02x}", m(0), m(1), m(2))).unwrap_or(bottom)
}

/// `t` of the way from `a` to `b` in CIE Lab, as CSS `color-mix(in lab, a, b t)` mixes:
/// session-ui's `--diffs-bg-separator-override`.
pub(crate) fn mix_lab(a: Color, b: Color, t: f32) -> Color {
    const M: [[f32; 3]; 3] = [[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]];
    const INV: [[f32; 3]; 3] = [[3.2406, -1.5372, -0.4986], [-0.9689, 1.8758, 0.0415], [0.0557, -0.2040, 1.0570]];
    const WHITE: [f32; 3] = [0.9505, 1.0, 1.089];
    let f = |v: f32| if v > 0.008856 { v.cbrt() } else { 7.787 * v + 16.0 / 116.0 };
    let finv = |v: f32| {
        let v3 = v * v * v;
        if v3 > 0.008856 { v3 } else { (v - 16.0 / 116.0) / 7.787 }
    };
    let lab = |c: Color| {
        let xyz = M.map(|r| r[0] * c.r + r[1] * c.g + r[2] * c.b);
        let [x, y, z] = [0, 1, 2].map(|i| f(xyz[i] / WHITE[i]));
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    };
    let (la, lb) = (lab(a), lab(b));
    let [l, aa, bb] = [0, 1, 2].map(|i| la[i] + (lb[i] - la[i]) * t);
    let y = (l + 16.0) / 116.0;
    let xyz = [finv(y + aa / 500.0) * WHITE[0], finv(y) * WHITE[1], finv(y - bb / 200.0) * WHITE[2]];
    let [r, g, b2] = INV.map(|r| (r[0] * xyz[0] + r[1] * xyz[1] + r[2] * xyz[2]).clamp(0.0, 1.0));
    Color { r, g, b: b2, a: a.a + (b.a - a.a) * t }
}
