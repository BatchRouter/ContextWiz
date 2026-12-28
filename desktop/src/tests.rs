use crate::{PRODUCT, SIZE, Studio};
use contextwiz::engine::Profiles;
use eframe::egui::{self, Event, Pos2, Rect, Shape};

fn frame(ctx: &egui::Context, studio: &mut Studio, events: Vec<Event>) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE.into())),
        events,
        ..Default::default()
    };
    ctx.run_ui(input, |ui| studio.show(ui))
}

fn command_position(output: &egui::FullOutput, name: &str, preview: bool) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t)
                if t.galley.text() == name
                    && if preview {
                        t.pos.x > 800.
                    } else {
                        t.pos.x < 320.
                    } =>
            {
                Some(t.pos + t.galley.size() / 2.)
            }
            _ => None,
        })
        .expect("visible command")
}

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn dragging_the_first_row_below_the_third_updates_the_profile() {
    let ctx = egui::Context::default();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut studio = Studio::new(Ok(Profiles::default()));
    frame(&ctx, &mut studio, vec![]);
    let output = frame(&ctx, &mut studio, vec![]);
    let items = &studio.editor.draft.current().items;
    let id = items[0].id.clone();
    let from = command_position(&output, &items[0].label, false);
    let to = command_position(&output, &items[2].label, false);
    frame(
        &ctx,
        &mut studio,
        vec![Event::PointerMoved(from), pointer(from, true)],
    );
    frame(&ctx, &mut studio, vec![Event::PointerMoved(to)]);
    frame(&ctx, &mut studio, vec![pointer(to, false)]);
    assert_eq!(studio.editor.draft.current().items[2].id, id);
    assert_eq!(studio.editor.selected, 2);
}

#[test]
fn preview_click_returns_feedback_without_changing_the_profile() {
    let ctx = egui::Context::default();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut studio = Studio::new(Ok(Profiles::default()));
    frame(&ctx, &mut studio, vec![]);
    let output = frame(&ctx, &mut studio, vec![]);
    let pos = command_position(&output, "Open", true);
    frame(
        &ctx,
        &mut studio,
        vec![Event::PointerMoved(pos), pointer(pos, true)],
    );
    frame(&ctx, &mut studio, vec![pointer(pos, false)]);
    let output = frame(&ctx, &mut studio, vec![]);
    assert!(output.shapes.iter().any(
        |s| matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("Preview only   ·   Open"))
    ));
    assert!(!studio.editor.dirty());
}
