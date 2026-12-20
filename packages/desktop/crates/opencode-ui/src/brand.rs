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

pub fn mark(p: &Pal, size: f32) -> El {
    el().size(size, size)
        .a11y_hidden()
        .child(icon(&PLATE, size).color(p.text))
        .child(icon(&RETURN, size).color(p.accent).absolute(0.0, 0.0))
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
