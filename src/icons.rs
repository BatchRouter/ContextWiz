//! Fourteen-point line symbols leave the menu usable with a custom host font.
use egui::{Pos2, Rect, Response, Stroke, StrokeKind, Ui, vec2};

pub(super) fn paint(ui: &Ui, response: &Response, label: &str) {
    let painter = ui.painter();
    let mut color = ui.style().interact(response).fg_stroke.color;
    if !response.enabled() {
        color = color.gamma_multiply(ui.visuals().disabled_alpha());
    }
    let pen = Stroke::new(1.3_f32, color);
    let at = response.rect.left_center() + vec2(ui.spacing().button_padding.x + 7.5, 0.0);
    let p = |x, y| at + vec2(x, y);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], pen);
    };
    let frame = |a, b| {
        painter.rect_stroke(Rect::from_two_pos(a, b), 1.5, pen, StrokeKind::Middle);
    };
    match label {
        "Open" | "Open in new tab" | "Open in TermWiz" | "Show in Finder" => {
            line(p(-5., 5.), p(5., -5.));
            line(p(5., -5.), p(5., 2.));
            line(p(5., -5.), p(-2., -5.));
        }
        "Copy" | "Copy path" => {
            frame(p(-2., -2.), p(6., 6.));
            line(p(-5., 2.), p(-5., -5.));
            line(p(-5., -5.), p(2., -5.));
        }
        "Cut" => {
            for sign in [-1., 1.] {
                painter.circle_stroke(p(-4., 3.5 * sign), 2., pen);
                line(p(-2., 2.5 * sign), p(6., -5. * sign));
            }
        }
        "Paste" | "Paste into this folder" => {
            frame(p(-5., -4.), p(5., 6.));
            painter.rect_filled(Rect::from_two_pos(p(-2., -6.), p(2., -3.)), 1.0, color);
            line(p(-2., 0.), p(2., 0.));
            line(p(-2., 3.), p(1., 3.));
        }
        "Recycle" | "Move to Trash" | "Delete forever" | "Empty Trash" | "Delete" => {
            line(p(-6., -4.), p(6., -4.));
            line(p(-2., -6.), p(2., -6.));
            line(p(-4., -2.), p(-3., 6.));
            line(p(4., -2.), p(3., 6.));
            line(p(-3., 6.), p(3., 6.));
        }
        "Properties" | "Get Info" => {
            painter.circle_stroke(at, 6., pen);
            painter.circle_filled(p(0., -3.), 0.9, color);
            line(p(0., 0.), p(0., 3.));
        }
        "Rename" | "Batch rename…" => {
            line(p(-5., 3.), p(4., -6.));
            line(p(-3., 5.), p(6., -4.));
            line(p(4., -6.), p(6., -4.));
            line(p(-5., 3.), p(-5., 5.));
            line(p(-5., 5.), p(-3., 5.));
        }
        "Quick look" | "View" | "Search files…" => {
            painter.circle_stroke(p(-1.5, -1.5), 4.5, pen);
            line(p(2., 2.), p(6., 6.));
        }
        "New folder" | "New" => {
            line(p(-5., 0.), p(5., 0.));
            line(p(0., -5.), p(0., 5.));
        }
        "More actions…" | "Commands…" => {
            for x in [-5., 0., 5.] {
                painter.circle_filled(p(x, 0.), 1.2, color);
            }
        }
        _ => {}
    }
}
