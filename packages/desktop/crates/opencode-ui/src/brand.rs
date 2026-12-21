//! Cyberdeck's open C and return, in the same coordinates as cyberdeck/icon.swift.
use crate::palette::Pal;
use rune::{El, Icon, TextStyle, el, icon, row, text};

static PLATE: Icon = Icon {
    name: "cyberdeck-c",
    view: 536.0,
    body: r#"<path d="M0 398V138L130 8H536V129H185L125 189V347L185 407H536V528H130Z" fill="currentColor"/>"#,
};
static RETURN: Icon = Icon {
    name: "cyberdeck-return",
    view: 536.0,
    body: r#"<path d="M216 320 320 216H536V320Z" fill="currentColor"/>"#,
};
/// The mark's return on its own, at icon size: the angled bar beside a page's title.
pub static RETURN_KEY: Icon = Icon {
    name: "cyberdeck-return-key",
    view: 16.0,
    body: r#"<path d="M0 10.5 4.5 6H16v4.5Z" fill="currentColor"/>"#,
};
/// The send key's glyph: a return arrow with the mark's 45° cuts.
pub static SEND: Icon = Icon {
    name: "cyberdeck-send",
    view: 16.0,
    body: r#"<path d="M11.5 3h2v7.5H6v3l-4-4 4-4v3h5.5Z" fill="currentColor"/>"#,
};

pub fn mark(p: &Pal, size: f32) -> El {
    el().size(size, size)
        .a11y_hidden()
        .child(icon(&PLATE, size).color(p.text))
        .child(icon(&RETURN, size).color(p.signal).absolute(0.0, 0.0))
}

pub fn wordmark(p: &Pal, size: f32) -> El {
    row()
        .gap(size * 0.46)
        .center_y()
        .child(mark(p, size * 1.12))
        .child(
            text("CYBERDECK")
                .font(
                    TextStyle::new(size, 650.0)
                        .lh(size * 1.45)
                        .tracking(size * 0.095),
                )
                .color(p.text),
        )
}
