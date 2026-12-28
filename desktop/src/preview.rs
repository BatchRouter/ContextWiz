use crate::{
    app::{caption, heading},
    model::{Editor, label},
};
use contextwiz::engine::{self, Kind};
use eframe::egui::{self, Align, Frame, Layout, Rect, Ui, pos2, vec2};
use std::path::PathBuf;
use wiz_ui::{Button, Icon, palette};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sample {
    #[default]
    Document,
    Picture,
    Several,
    Folder,
    Empty,
    Picked,
}

#[derive(Default)]
pub struct Playground {
    sample: Sample,
    picked: Vec<PathBuf>,
    result: String,
    keyboard: bool,
}

impl Playground {
    fn selection(&self) -> (Kind, Vec<PathBuf>) {
        match self.sample {
            Sample::Document => (Kind::File, vec!["Report.pdf".into()]),
            Sample::Picture => (Kind::File, vec!["Sunrise.png".into()]),
            Sample::Several => (
                Kind::File,
                vec!["01.jpg".into(), "02.jpg".into(), "03.jpg".into()],
            ),
            Sample::Folder => (Kind::Folder, vec!["Projects".into()]),
            Sample::Empty => (Kind::Any, Vec::new()),
            Sample::Picked => (Kind::File, self.picked.clone()),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, editor: &Editor) {
        let p = palette(ui.ctx());
        let bounds = ui.max_rect();
        if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !bounds.contains(p))
        }) {
            self.keyboard = false;
        }
        ui.horizontal(|ui| {
            heading(ui, "Playground");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::tab(self.keyboard, Icon::Keyboard, "Test keyboard shortcuts")
                            .icon_only(),
                    )
                    .on_hover_text("Test shortcuts, type to search or navigate with arrows")
                    .clicked()
                {
                    self.keyboard = !self.keyboard;
                }
            });
        });
        caption(
            ui,
            if self.keyboard {
                "Type to search  ·  Arrows to move  ·  Enter to test"
            } else {
                "Try a selection or hold Shift for advanced actions."
            },
        );
        ui.horizontal(|ui| {
            let mut options = vec![
                (Sample::Document, "Report.pdf"),
                (Sample::Picture, "Sunrise.png"),
                (Sample::Several, "3 photos (.jpg)"),
                (Sample::Folder, "Projects folder"),
                (Sample::Empty, "No selection"),
            ];
            let picked = match self.picked.as_slice() {
                [path] => path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                files => format!("{} selected files", files.len()),
            };
            if !self.picked.is_empty() {
                options.push((Sample::Picked, picked.as_str()));
            }
            if ui
                .add(
                    wiz_ui::Dropdown::new("Preview selection", &mut self.sample, &options)
                        .width(ui.available_width() - 48.),
                )
                .changed()
            {
                self.result.clear();
                self.keyboard = false;
            }
            if ui
                .add(Button::icon(Icon::Folder, "Choose files to preview"))
                .clicked()
                && let Some(files) = rfd::FileDialog::new().pick_files()
                && !files.is_empty()
            {
                self.picked = files;
                self.sample = Sample::Picked;
                self.result.clear();
                self.keyboard = false;
            }
        });
        let (kind, paths) = self.selection();
        let size = vec2(ui.available_width(), (ui.available_height() - 44.).max(60.));
        let (surface, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect_filled(surface, 12., p.bg);
        for x in 0..(surface.width() / 16.) as i32 {
            for y in 0..(surface.height() / 16.) as i32 {
                ui.painter().circle_filled(
                    surface.min + vec2(8. + x as f32 * 16., 8. + y as f32 * 16.),
                    0.9,
                    p.line,
                );
            }
        }
        let width = (surface.width() - 24.).min(298.);
        let inset = Rect::from_min_size(
            pos2(surface.center().x - width / 2., surface.top() + 16.),
            vec2(width, surface.height() - 32.),
        );
        let mut menu = ui.new_child(egui::UiBuilder::new().max_rect(inset).id_salt((
            "preview",
            editor.draft.active,
            self.sample as u8,
        )));
        let frame = Frame::new()
            .fill(p.panel)
            .corner_radius(10)
            .stroke((1., p.line))
            .inner_margin(8)
            .shadow(ui.visuals().popup_shadow);
        let picked = frame
            .show(&mut menu, |ui| {
                engine::preview(
                    ui,
                    editor.draft.current(),
                    &editor.catalog,
                    &paths,
                    kind,
                    self.keyboard,
                )
            })
            .inner;
        if let Some(id) = picked {
            let name = editor
                .draft
                .current()
                .items
                .iter()
                .find(|i| i.id == id)
                .map_or(id.as_str(), |i| label(i, &editor.catalog));
            self.result = format!("Preview only   ·   {name}");
        }
        ui.horizontal(|ui| {
            wiz_ui::icons::show(ui, Icon::Lock, 16., p.accent);
            let text = if self.result.is_empty() {
                "Preview only. No actions run."
            } else {
                &self.result
            };
            ui.add(egui::Label::new(egui::RichText::new(text).size(13.).color(p.muted)).truncate())
                .on_hover_text(text);
        });
    }
}
