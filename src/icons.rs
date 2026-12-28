//! Small, font-independent outlines in the host's foreground color.
use egui::{Color32, Painter, Pos2, Rect, Response, Shape, Stroke, StrokeKind, Ui, vec2};

pub(super) fn paint(ui: &Ui, response: &Response, center: Pos2, label: &str) {
    let color = ui.style().interact(response).fg_stroke.color;
    draw(ui.painter(), center, color, label);
}

// The 15-point slot leaves a margin around the 12-point drawing and its stroke.
// Match complete commands only. App names and custom host labels use the same
// text column even when there is no corresponding command icon.
fn draw(painter: &Painter, at: Pos2, color: Color32, label: &str) {
    let pen = Stroke::new(1.3_f32, color);
    let p = |x, y| at + vec2(x, y);
    let line = |a, b| {
        painter.line_segment([a, b], pen);
    };
    let path = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| p(x, y)).collect(),
            pen,
        ));
    };
    let frame = |a, b| {
        painter.rect_stroke(Rect::from_two_pos(a, b), 1.5, pen, StrokeKind::Middle);
    };
    let dot = |x, y| {
        painter.circle_filled(p(x, y), 1.1, color);
    };
    let folder = || {
        path(&[
            (-6., 5.),
            (-6., -5.),
            (-2., -5.),
            (0., -3.),
            (6., -3.),
            (6., 5.),
            (-6., 5.),
        ]);
    };
    match label {
        "Open" | "Open with" | "Open in new tab" | "Open in new window" => {
            path(&[(-1., -5.), (-5., -5.), (-5., 5.), (5., 5.), (5., 1.)]);
            path(&[(1., -6.), (6., -6.), (6., -1.)]);
            line(p(6., -6.), p(-1., 1.));
        }
        "Open in TermWiz"
        | "Open TermWiz here"
        | "Copy shell-safe path"
        | "Open in Terminal"
        | "Open a terminal here" => {
            frame(p(-6., -5.), p(6., 5.));
            path(&[(-3., -2.), (-1., 0.), (-3., 2.)]);
            line(p(1., 2.), p(3., 2.));
        }
        "Open as administrator" | "Review installer in ExeWiz…" => {
            path(&[
                (0., -6.),
                (5., -4.),
                (5., 0.),
                (3., 4.),
                (0., 6.),
                (-3., 4.),
                (-5., 0.),
                (-5., -4.),
                (0., -6.),
            ]);
            path(&[(-2., 0.), (0., 2.), (3., -2.)]);
        }
        "Show in Finder"
        | "Show in folder"
        | "Open as a folder"
        | "Open containing folder"
        | "Open Markdown folder in NoteWiz" => folder(),
        "Copy" | "Copy path" | "Copy the path" | "Copy relative path…" | "Duplicate…" => {
            frame(p(-2., -2.), p(6., 6.));
            path(&[(-5., 2.), (-5., -5.), (2., -5.)]);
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
        "Recycle" | "Trash" | "Move to Trash" | "Delete forever" | "Empty Trash" | "Delete"
        | "Clear history" | "Uninstall" => {
            line(p(-6., -4.), p(6., -4.));
            path(&[(-2., -4.), (-2., -6.), (2., -6.), (2., -4.)]);
            path(&[(-4., -4.), (-3., 6.), (3., 6.), (4., -4.)]);
            line(p(0., -1.), p(0., 3.));
        }
        "Properties" | "Get Info" => {
            painter.circle_stroke(at, 6., pen);
            dot(0., -3.);
            line(p(0., 0.), p(0., 3.));
        }
        "Rename" | "Batch rename…" | "Customize favorite…" => {
            path(&[
                (-5., 3.),
                (4., -6.),
                (6., -4.),
                (-3., 5.),
                (-5., 5.),
                (-5., 3.),
            ]);
            line(p(2., -4.), p(4., -2.));
        }
        "Quick look" | "Quick preview" | "View" => {
            path(&[
                (-6., 0.),
                (-3., -3.),
                (0., -4.),
                (3., -3.),
                (6., 0.),
                (3., 3.),
                (0., 4.),
                (-3., 3.),
                (-6., 0.),
            ]);
            painter.circle_stroke(at, 1.5, pen);
        }
        "Search files…"
        | "Find similar names with SearchWiz"
        | "Search inside with GrepWiz…"
        | "Used by…" => {
            painter.circle_stroke(p(-1.5, -1.5), 4.5, pen);
            line(p(2., 2.), p(6., 6.));
        }
        "New folder" => {
            folder();
            line(p(-2., 1.), p(2., 1.));
            line(p(0., -1.), p(0., 3.));
        }
        "New text file" => {
            path(&[
                (-5., -6.),
                (1., -6.),
                (5., -2.),
                (5., 6.),
                (-5., 6.),
                (-5., -6.),
            ]);
            path(&[(1., -6.), (1., -2.), (5., -2.)]);
            line(p(-2., 1.), p(2., 1.));
            line(p(-2., 3.5), p(1., 3.5));
        }
        "New" => {
            line(p(-5., 0.), p(5., 0.));
            line(p(0., -5.), p(0., 5.));
        }
        "More actions…" | "More actions" | "Commands…" => {
            for x in [-5., 0., 5.] {
                dot(x, 0.);
            }
        }
        "Tag selection…" | "Filter by tag…" => {
            path(&[
                (-6., -6.),
                (0., -6.),
                (6., 0.),
                (0., 6.),
                (-6., 0.),
                (-6., -6.),
            ]);
            dot(-3., -3.);
        }
        "Transfers" | "Advanced copy or move in CopyWiz…" => {
            for sign in [-1., 1.] {
                line(p(-6. * sign, -3. * sign), p(6. * sign, -3. * sign));
                path(&[
                    (3. * sign, -6. * sign),
                    (6. * sign, -3. * sign),
                    (3. * sign, 0.),
                ]);
            }
        }
        "Put back" | "Restore last deleted" | "Undo" => {
            path(&[(-2., -6.), (-6., -2.), (-2., 2.)]);
            path(&[
                (-6., -2.),
                (2., -2.),
                (5., 0.),
                (5., 3.),
                (3., 5.),
                (-1., 5.),
            ]);
        }
        "Refresh" | "Reconnect" => {
            path(&[
                (5., -1.),
                (3., -4.),
                (0., -5.),
                (-4., -4.),
                (-6., 0.),
                (-4., 4.),
                (0., 6.),
                (4., 4.),
                (5., 2.),
            ]);
            path(&[(5., -6.), (5., -1.), (0., -1.)]);
        }
        "Folder sizes" | "Analyze with SpaceWiz" => {
            for (x, height) in [(-5., 4.), (0., 8.), (5., 11.)] {
                frame(p(x - 1., 5. - height), p(x + 1., 5.));
            }
        }
        "Pause history" => {
            for x in [-2.5, 2.5] {
                line(p(x, -5.), p(x, 5.));
            }
        }
        "Resume history" => path(&[(-4., -5.), (5., 0.), (-4., 5.), (-4., -5.)]),
        "Move up" | "Move down" => {
            let sign = if label == "Move up" { -1. } else { 1. };
            line(p(0., -6. * sign), p(0., 6. * sign));
            path(&[(-5., sign), (0., 6. * sign), (5., sign)]);
        }
        "Eject" | "Eject safely…" => {
            path(&[(-6., 1.), (0., -6.), (6., 1.), (-6., 1.)]);
            line(p(-6., 5.), p(6., 5.));
        }
        "Pin folder" | "Pin to Start" | "Keep at the top" => {
            path(&[
                (0., -6.),
                (6., 0.),
                (4., 0.),
                (1., 3.),
                (1., 6.),
                (-6., -1.),
                (-3., -1.),
                (0., -4.),
                (0., -6.),
            ]);
            line(p(-2.5, 2.5), p(-6., 6.));
        }
        "Close"
        | "Remove from favorites"
        | "Remove from this list"
        | "Forget share"
        | "Unpin from Start"
        | "Stop keeping at the top"
        | "Leave out this folder" => {
            line(p(-4., -4.), p(4., 4.));
            line(p(4., -4.), p(-4., 4.));
        }
        "Arrange the icons" | "Organize with SortWiz…" | "Edit widgets" => {
            for x in [-6., 1.] {
                for y in [-6., 1.] {
                    frame(p(x, y), p(x + 5., y + 5.));
                }
            }
        }
        "Background and widgets" => {
            frame(p(-6., -5.), p(6., 5.));
            dot(2., -2.);
            path(&[(-6., 3.), (-2., -1.), (1., 2.), (3., 0.), (6., 3.)]);
        }
        "Settings" => {
            for (x, y) in [(-2., -3.), (2., 3.)] {
                line(p(-6., y), p(x - 2., y));
                line(p(x + 2., y), p(6., y));
                painter.circle_stroke(p(x, y), 2., pen);
            }
        }
        "Copy Markdown link" | "Create symbolic link…" | "Create hard link…" => {
            path(&[
                (-2., -3.),
                (-4., -3.),
                (-6., -1.),
                (-6., 1.),
                (-4., 3.),
                (-2., 3.),
            ]);
            path(&[
                (2., -3.),
                (4., -3.),
                (6., -1.),
                (6., 1.),
                (4., 3.),
                (2., 3.),
            ]);
            line(p(-3., 0.), p(3., 0.));
        }
        "Compare two files" => {
            frame(p(-6., -5.), p(-1., 5.));
            frame(p(1., -5.), p(6., 5.));
            line(p(-4., -2.), p(-3., -2.));
            line(p(3., 1.), p(4., 1.));
        }
        "Share…" => {
            for (x, y) in [(-4., 0.), (4., -4.), (4., 4.)] {
                painter.circle_stroke(p(x, y), 1.8, pen);
            }
            for sign in [-1., 1.] {
                line(p(-2., sign), p(2., 3. * sign));
            }
        }
        "Extract here"
        | "Extract to named folder"
        | "Extract to…"
        | "Extract with ZipWiz…"
        | "Compress to a ZIP"
        | "Compress with ZipWiz…" => {
            frame(p(-5., -6.), p(5., 6.));
            for i in 0..4 {
                let x = if i % 2 == 0 { -1.5 } else { 0. };
                let y = -4. + 2. * i as f32;
                line(p(x, y), p(x + 1.5, y));
            }
            line(p(-1., 4.), p(1., 4.));
        }
        "Calculate hashes with HashWiz" => {
            for d in [-2.5, 2.5] {
                line(p(d + 1., -6.), p(d - 1., 6.));
                line(p(-6., d), p(6., d));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Id, LayerId, Order, pos2};

    #[test]
    fn file_and_desktop_commands_fit_the_icon_slot() {
        let ctx = Context::default();
        let center = pos2(20., 20.);
        let slot = Rect::from_center_size(center, vec2(15., 15.));
        let layer = LayerId::new(Order::Foreground, Id::new("symbols"));
        let catalog = crate::catalog();
        for label in [
            "Open",
            "Open with",
            "Open in new tab",
            "Open in TermWiz",
            "Open a terminal here",
            "Show in folder",
            "Copy the path",
            "Cut",
            "Paste into this folder",
            "Recycle",
            "Trash",
            "Move to Trash",
            "Delete forever",
            "Properties",
            "Batch rename…",
            "Quick look",
            "Search files…",
            "New folder",
            "New text file",
            "More actions…",
            "Tag selection…",
            "Transfers",
            "Put back",
            "Restore last deleted",
            "Refresh",
            "Folder sizes",
            "Pause history",
            "Resume history",
            "Move up",
            "Move down",
            "Eject safely…",
            "Pin to Start",
            "Remove from favorites",
            "Arrange the icons",
            "Background and widgets",
            "Settings",
        ]
        .into_iter()
        .chain(catalog.iter().map(|command| command.label.as_str()))
        {
            let output = ctx.run_ui(Default::default(), |ui| {
                draw(
                    &ui.ctx().layer_painter(layer),
                    center,
                    Color32::WHITE,
                    label,
                );
            });
            let mut bounds = Rect::NOTHING;
            for shape in output.shapes {
                bounds = bounds.union(shape.shape.visual_bounding_rect());
            }
            assert!(bounds.is_positive(), "Missing icon for {label}");
            assert!(
                slot.contains_rect(bounds),
                "{label} overflowed its slot {bounds:?}"
            );
        }
    }

    #[test]
    fn disabled_icons_follow_the_button_opacity() {
        let ctx = Context::default();
        let output = ctx.run_ui(Default::default(), |ui| {
            crate::menu(ui, |ui| {
                crate::button(ui, "Properties", "Alt+Enter", true);
                crate::button(ui, "Properties", "", false);
                crate::button(ui, "Properties of the project", "", true);
                crate::submenu(ui, "More actions", |_| {});
            });
        });
        let circles: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Circle(circle) if circle.radius == 6. => Some(circle),
                _ => None,
            })
            .collect();
        assert_eq!(circles.len(), 2);
        assert_eq!(circles[0].center.x, circles[1].center.x);
        assert!(circles[1].stroke.color.a() < circles[0].stroke.color.a());
    }
}
