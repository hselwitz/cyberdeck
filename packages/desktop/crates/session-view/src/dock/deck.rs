//! Cyberdeck's frame for a request that waits on you (a permission, a question): outlined in the
//! warning ink with its top-left corner cut, under a tinted strip that says what is asked. It sits
//! flat, with no shadow to trace the corner the cut takes away.

use rune::{El, el, row, text};

use crate::palette::Pal;

/// The strip across a request card's head: a warning square, `label` as a caption, and `trailing`
/// (a queue count, say) at the far end.
pub(crate) fn strip(p: &Pal, key: &'static str, fill: rune::Color, label: &str, trailing: Option<El>) -> El {
    row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(crate::palette::over(fill, p.warning, 0.08))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.warning.alpha(0.3))
        .child(el().size(7.0, 7.0).fill(p.warning).a11y_hidden())
        .child(text(label.to_uppercase()).font(opencode_ui::style::CAPTION).color(p.warning))
        .child(rune::spacer())
        .children(trailing)
}

/// `card` outlined and cut: it takes a 1 pt inset for the outline, and the cut goes last so it
/// paints over the corner.
pub(crate) fn frame(p: &Pal, card: El, fill: rune::Color) -> El {
    let r = crate::composer::RADIUS;
    card.padding(1.0)
        .corners([0.0, r, r, r])
        .fill(fill)
        .border(1.0, p.warning)
        .child(opencode_ui::chassis::chamfer_weighted(p.bg_base, Some((p.warning, 1.0)), 0.0))
}
