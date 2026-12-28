#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod editor;
mod model;
mod preview;
#[cfg(test)]
mod tests;

use app::{Page, Studio};
use contextwiz::engine::{Profile, Profiles};
use eframe::egui::{self, ViewportCommand};
use std::path::PathBuf;

const PRODUCT: wiz_ui::Product = wiz_ui::Product::ContextWiz;
const ICON: &[u8] = include_bytes!("../assets/contextwiz.png");
const SIZE: [f32; 2] = [1240., 810.];

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let icon = eframe::icon_data::from_png_bytes(ICON).map_err(|e| e.to_string())?;
    let capture = match args.next() {
        Some(arg) if arg == "--verify" => return verify(),
        Some(arg) if arg == "--version" => {
            println!("ContextWiz {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(arg) if arg == "--screenshot" => {
            let path = PathBuf::from(args.next().ok_or("Pass a PNG path after --screenshot.")?);
            if path.exists()
                || !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            {
                return Err("Choose a new .png file.".into());
            }
            Some(path)
        }
        Some(arg) if arg == "--help" => {
            println!("contextwiz [--version | --verify | --screenshot PATH.png]");
            return Ok(());
        }
        _ => None,
    };
    let options = eframe::NativeOptions {
        viewport: wiz_ui::frameless(egui::ViewportBuilder::default())
            .with_title("ContextWiz")
            .with_icon(icon)
            .with_app_id("com.batchrouter.ContextWiz")
            .with_inner_size(SIZE)
            .with_min_inner_size([740., 500.]),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    wiz_ui::start::run(
        "ContextWiz",
        options,
        Box::new(move |cc| {
            let source = if capture.is_some() {
                wiz_ui::configure_product_local(&cc.egui_ctx, PRODUCT);
                Ok(Profiles::default())
            } else {
                wiz_ui::configure_product(&cc.egui_ctx, PRODUCT);
                Profiles::load()
            };
            Ok(Box::new(Window {
                studio: Studio::new(source),
                capture,
                frame: 0,
            }))
        }),
    )
    .map_err(|e| e.to_string())
}

struct Window {
    studio: Studio,
    capture: Option<PathBuf>,
    frame: usize,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.studio.show(ui);
        if let Some(path) = &self.capture {
            self.frame += 1;
            if self.frame == 4 {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            let image = ui.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = image {
                if let Err(e) = wiz_ui::save_screenshot(path, &image) {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            } else if self.frame > 240 {
                std::process::exit(1);
            }
            ui.ctx().request_repaint();
        }
    }
}

// Used by package smoke tests, including systems without a display server.
fn verify() -> Result<(), String> {
    let ctx = egui::Context::default();
    wiz_ui::configure_product_local(&ctx, PRODUCT);
    let mut studio = Studio::new(Ok(Profiles::default()));
    let profile = studio.editor.draft.current();
    let imported = Profile::import(&profile.export()?)?;
    if profile.items.is_empty()
        || !imported
            .items
            .iter()
            .map(|i| &i.id)
            .eq(profile.items.iter().map(|i| &i.id))
    {
        return Err("The built-in menu failed its profile round trip.".into());
    }
    for (page, size) in [
        (Page::Menu, SIZE),
        (Page::Style, SIZE),
        (Page::Profiles, SIZE),
        (Page::Preview, [740., 500.]),
        (Page::Menu, [740., 500.]),
    ] {
        studio.page = page;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| studio.show(ui));
        if output.shapes.is_empty() {
            return Err("Empty studio frame.".into());
        }
    }
    if studio.editor.dirty() {
        return Err("Rendering changed the menu.".into());
    }
    Ok(())
}

#[test]
fn studio_renders_without_touching_user_settings() {
    eframe::icon_data::from_png_bytes(ICON).unwrap();
    verify().unwrap();
}
