use crate::{PRODUCT, model::Editor, preview::Playground};
use contextwiz::engine::{Density, Profile, Profiles, Theme};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Ui, ViewportCommand, vec2};
use wiz_ui::{Button, Header, Icon, fonts, palette};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Menu,
    Style,
    Profiles,
    Preview,
}

pub struct Studio {
    pub editor: Editor,
    pub page: Page,
    playground: Playground,
    message: Option<(String, std::time::Instant)>,
    close: bool,
}

pub fn heading(ui: &mut Ui, title: &str) {
    ui.add(egui::Label::new(fonts::weight(ui.ctx(), title, fonts::HEADING).size(20.)).truncate())
        .on_hover_text(title);
}

pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.).color(palette(ui.ctx()).muted));
}

pub fn section(ui: &mut Ui, icon: Icon, text: &str) {
    ui.add_space(6.);
    ui.horizontal(|ui| {
        wiz_ui::icons::show(ui, icon, 17., palette(ui.ctx()).accent);
        ui.label(fonts::weight(ui.ctx(), text, fonts::HEADING).size(15.));
    });
}

pub fn field(ui: &mut Ui, title: &str, value: &mut String, hint: &str) {
    let label = ui.label(title);
    ui.add(
        wiz_ui::text_edit(ui, value)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id);
}

pub fn confirm(question: &str, detail: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(question)
        .set_description(detail)
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show()
        == rfd::MessageDialogResult::Ok
}

impl Studio {
    pub fn new(source: Result<Profiles, String>) -> Self {
        Self {
            editor: Editor::new(source),
            page: Page::Menu,
            playground: Playground::default(),
            message: None,
            close: false,
        }
    }

    fn feedback(&mut self, result: Result<(), String>, success: &str) {
        match result {
            Ok(()) => self.message = Some((success.into(), std::time::Instant::now())),
            Err(e) => {
                self.message = None;
                rfd::MessageDialog::new()
                    .set_title("ContextWiz")
                    .set_level(rfd::MessageLevel::Error)
                    .set_description(e)
                    .show();
            }
        }
    }

    fn save(&mut self) {
        let result = self.editor.save();
        self.feedback(result, "Profiles saved to disk");
    }

    fn header(&mut self, ui: &mut Ui, wide: bool) {
        let compact = ui.available_width() < 980.;
        Header::new(PRODUCT).window().show_inside(ui, |bar| {
            bar.leading(|ui| {
                let pages = [
                    (Page::Menu, Icon::List, "Menu"),
                    (Page::Style, Icon::Display, "Appearance"),
                    (Page::Profiles, Icon::Settings, "Profiles"),
                    (Page::Preview, Icon::Play, "Playground"),
                ];
                let count = if wide { 3 } else { 4 };
                let width = if compact {
                    152.
                } else if wide {
                    350.
                } else {
                    476.
                };
                ui.allocate_ui(vec2(width, wiz_ui::CONTROL_HEIGHT), |ui| {
                    wiz_ui::tabs(ui, "Workspace", &mut self.page, &pages[..count]);
                });
            });
            bar.trailing(|ui| {
                if ui
                    .add_enabled(
                        self.editor.load_error.is_none(),
                        Button::primary(Icon::Check, "Save"),
                    )
                    .on_hover_text("Save all profiles (Ctrl/Cmd+S)")
                    .clicked()
                {
                    self.save();
                }
                let mut selected = self.editor.draft.active;
                let choices: Vec<_> = self
                    .editor
                    .draft
                    .profiles
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (i, p.name.as_str()))
                    .collect();
                let width = (ui.available_width() - 12.).clamp(78., 170.);
                if ui
                    .add(
                        wiz_ui::Dropdown::new("Active profile", &mut selected, &choices)
                            .width(width),
                    )
                    .changed()
                {
                    self.editor.switch(selected);
                    self.message = None;
                }
            });
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let wide = ui.available_width() >= 1080.;
        if wide && self.page == Page::Preview {
            self.page = Page::Menu;
        }
        if !self.close && ui.input(|i| i.viewport().close_requested()) && self.editor.dirty() {
            if confirm(
                "Discard unsaved changes?",
                "Close ContextWiz and discard all unsaved profile edits?",
            ) {
                self.close = true;
            } else {
                ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        if !self.playground.keyboard
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
        {
            self.save();
        }
        self.header(ui, wide);
        if !wide && self.page != Page::Preview {
            self.playground.keyboard = false;
        }
        egui::Panel::bottom("status")
            .exact_size(40.)
            .frame(
                Frame::new()
                    .fill(p.panel)
                    .inner_margin(Margin::symmetric(16, 0)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let dirty = self.editor.dirty();
                    let (color, text) = if let Some(e) = &self.editor.load_error {
                        (p.danger, format!("Saving disabled · {e}"))
                    } else if dirty {
                        (p.warning, "Unsaved changes".into())
                    } else {
                        (p.success, "Up to date".into())
                    };
                    let (rect, _) = ui.allocate_exact_size(vec2(10., 10.), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.5, color);
                    let remaining = ui.available_width() - 112.;
                    ui.scope(|ui| {
                        ui.set_max_width(remaining);
                        ui.add(egui::Label::new(RichText::new(&text).size(13.)).truncate())
                            .on_hover_text(&text);
                    });
                    if let Some((message, started)) = &self.message
                        && let Some(left) =
                            std::time::Duration::from_secs(4).checked_sub(started.elapsed())
                        && ui.available_width() > 380.
                    {
                        caption(ui, message);
                        ui.ctx().request_repaint_after(left);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::quiet(Icon::Refresh, "Reload"))
                            .on_hover_text("Discard edits and load saved profiles")
                            .clicked()
                            && (!dirty
                                || confirm(
                                    "Reload profiles?",
                                    "Discard all unsaved edits and reload from disk?",
                                ))
                        {
                            match Profiles::load() {
                                Ok(source) => *self = Self::new(Ok(source)),
                                Err(e) => self.feedback(Err(e), ""),
                            }
                        }
                    });
                });
            });
        let width = ui.available_width();
        if self.page == Page::Menu {
            egui::Panel::left("order")
                .exact_size((width * if wide { 0.265 } else { 0.39 }).clamp(278., 385.))
                .frame(Frame::new().fill(p.panel).inner_margin(16))
                .show_inside(ui, |ui| self.editor.list(ui, !self.playground.keyboard));
        }
        if wide {
            egui::Panel::right("playground")
                .exact_size((width * 0.335).clamp(366., 560.))
                .frame(Frame::new().fill(p.panel).inner_margin(20))
                .show_inside(ui, |ui| self.playground.show(ui, &self.editor));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(22))
            .show_inside(ui, |ui| {
                if self.page == Page::Preview {
                    self.playground.show(ui, &self.editor);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt((
                            "inspector",
                            self.page as u8,
                            self.editor.draft.active,
                            self.editor.selected,
                        ))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width().min(660.));
                            ui.push_id(
                                (
                                    self.page as u8,
                                    self.editor.draft.active,
                                    self.editor.selected,
                                ),
                                |ui| match self.page {
                                    Page::Menu => self.editor.details(ui),
                                    Page::Style => appearance(ui, self.editor.draft.current_mut()),
                                    Page::Profiles => self.profiles(ui),
                                    Page::Preview => unreachable!(),
                                },
                            );
                        });
                }
            });
    }

    fn profiles(&mut self, ui: &mut Ui) {
        heading(ui, "Profiles");
        caption(
            ui,
            "Switch profiles in the title bar. Save to make this profile active in participating Wiz apps.",
        );
        ui.add_space(8.);
        field(
            ui,
            "Profile name",
            &mut self.editor.draft.current_mut().name,
            "Name",
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Button::secondary(Icon::Plus, "New profile"))
                .clicked()
            {
                self.editor.add_profile(Profile {
                    name: "New profile".into(),
                    ..Default::default()
                });
            }
            if ui.add(Button::secondary(Icon::Copy, "Duplicate")).clicked() {
                self.editor.add_profile(self.editor.draft.current().clone());
            }
            if ui
                .add_enabled(
                    self.editor.draft.profiles.len() > 1,
                    Button::quiet(Icon::Trash, "Remove"),
                )
                .clicked()
                && confirm(
                    "Remove this profile?",
                    "Save to apply the removal, or reload to undo unsaved changes.",
                )
            {
                self.editor.remove_profile();
            }
        });
        section(ui, Icon::Folder, "Share a profile");
        caption(
            ui,
            "Exports include program paths and arguments. Review them before sharing. Import resets built-in labels, icons and shortcuts, clears history and disables custom programs.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::secondary(Icon::Open, "Import")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("ContextWiz profile", &["json"])
                    .pick_file()
            {
                let result = self.editor.import(&path);
                self.feedback(result, "Imported · Custom programs disabled");
            }
            if ui
                .add(Button::secondary(Icon::Document, "Export"))
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("ContextWiz profile", &["json"])
                    .set_file_name("contextwiz-profile.json")
                    .save_file()
            {
                let result = self.editor.export(&path);
                self.feedback(result, "Profile exported");
            }
        });
        section(ui, Icon::Recovery, "Restore defaults");
        caption(
            ui,
            "Reset the selected profile to its original commands, layout and rules. Save to apply the reset.",
        );
        if ui
            .add(Button::secondary(Icon::Refresh, "Reset profile"))
            .clicked()
            && confirm(
                "Reset this profile?",
                "This clears custom actions, menu changes and recent commands for the selected profile.",
            )
        {
            self.editor.reset();
        }
        section(ui, Icon::Drive, "Profile storage");
        if let Ok(path) = Profiles::path() {
            caption(ui, &path.display().to_string());
        }
        if let Some(e) = &self.editor.load_error {
            ui.colored_label(palette(ui.ctx()).danger, e);
        }
    }
}

fn appearance(ui: &mut Ui, p: &mut Profile) {
    heading(ui, "Appearance");
    caption(ui, "Choose how this profile looks inside Wiz apps.");
    section(ui, Icon::Display, "Menu theme");
    wiz_ui::dropdown(
        ui,
        "Theme",
        &mut p.theme,
        &[
            (Theme::Host, "Follow the app"),
            (Theme::Dark, "Dark"),
            (Theme::Light, "Light"),
            (Theme::HighContrast, "High contrast"),
        ],
    );
    section(ui, Icon::List, "Row spacing");
    wiz_ui::dropdown(
        ui,
        "Density",
        &mut p.density,
        &[
            (Density::Compact, "Compact"),
            (Density::Comfortable, "Comfortable"),
            (Density::Spacious, "Spacious"),
        ],
    );
    section(ui, Icon::View, "Menu contents");
    wiz_ui::switch(ui, &mut p.show_icons, "Command icons");
    wiz_ui::switch(ui, &mut p.show_advanced, "Always show advanced commands");
    wiz_ui::switch(ui, &mut p.show_recent, "Recently used commands");
    if ui
        .add_enabled(
            !p.recent.is_empty(),
            Button::secondary(Icon::Trash, "Clear recent commands"),
        )
        .clicked()
    {
        p.recent.clear();
    }
}
