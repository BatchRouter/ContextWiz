use crate::{
    app::{caption, confirm, field, heading, section},
    model::{Editor, label},
};
use contextwiz::engine::{CustomAction, Item, Kind};
use eframe::egui::{self, Align, Frame, Layout, Rect, Sense, Ui, pos2, vec2};
use wiz_ui::{Button, Icon, fonts, palette};

const ICONS: &[&str] = &[
    "",
    "Open",
    "Open in Terminal",
    "Open as administrator",
    "Show in folder",
    "Copy",
    "Cut",
    "Paste",
    "Recycle",
    "Properties",
    "Rename",
    "Quick look",
    "Pin folder",
    "New folder",
    "Refresh",
];

impl Editor {
    pub fn list(&mut self, ui: &mut Ui, shortcuts: bool) {
        let p = palette(ui.ctx());
        ui.add_space(8.);
        heading(ui, "Menu order");
        let items = &self.draft.current().items;
        caption(
            ui,
            &format!(
                "{} of {} enabled   ·   Drag to reorder",
                items.iter().filter(|i| i.visible).count(),
                items.len()
            ),
        );
        let search = wiz_ui::SearchField::new(&mut self.query, "Find a command");
        ui.add(if shortcuts { search.shortcut() } else { search });
        let query = self.query.to_lowercase();
        let mut reorder = None;
        let mut count = 0;
        egui::ScrollArea::vertical()
            .id_salt("commands")
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 48.).max(40.))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                let items = &mut self.draft.current_mut().items;
                for (index, item) in items.iter_mut().enumerate() {
                    let name = label(item, &self.catalog).to_owned();
                    if !query.is_empty()
                        && ![&name, &item.id, &item.group]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&query))
                    {
                        continue;
                    }
                    count += 1;
                    ui.push_id(&item.id, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 5., 38.),
                            Sense::hover(),
                        );
                        let (body, switch) = rect.split_left_right_at_x(rect.right() - 48.);
                        let response = ui
                            .interact(body, ui.id().with("drag"), Sense::click_and_drag())
                            .on_hover_cursor(egui::CursorIcon::Grab);
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name)
                        });
                        if response.clicked() || response.drag_started() {
                            self.selected = index;
                        }
                        response.dnd_set_drag_payload(index);
                        let selected = self.selected == index;
                        if selected && self.reveal {
                            response.scroll_to_me(None);
                            self.reveal = false;
                        }
                        if selected || response.hovered() || response.has_focus() {
                            let fill = if selected {
                                wiz_ui::palette::blend(p.panel, p.accent, 0.15)
                            } else {
                                p.hover
                            };
                            ui.painter().rect_filled(rect, 7., fill);
                            if selected {
                                ui.painter().rect_filled(
                                    Rect::from_center_size(
                                        rect.left_center() + vec2(1.5, 0.),
                                        vec2(3., 20.),
                                    ),
                                    2.,
                                    p.accent,
                                );
                            }
                        }
                        let y = body.center().y;
                        let x = body.left();
                        for off in [-4., 0., 4.] {
                            for i in [12., 16.] {
                                ui.painter()
                                    .circle_filled(pos2(x + i, y + off), 1., p.muted);
                            }
                        }
                        let key = if item.custom.is_some() && item.icon.is_empty() {
                            "Open"
                        } else if item.icon.is_empty() {
                            self.catalog
                                .iter()
                                .find(|c| c.id == item.id)
                                .map_or(name.as_str(), |c| c.label.as_str())
                        } else {
                            &item.icon
                        };
                        contextwiz::paint_icon(ui, &response, pos2(x + 35., y), key);
                        let color = if !item.visible {
                            p.muted
                        } else if selected {
                            p.accent
                        } else {
                            p.text
                        };
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            name.clone(),
                            fonts::font(
                                ui.ctx(),
                                14.,
                                if selected {
                                    fonts::LABEL
                                } else {
                                    fonts::REGULAR
                                },
                            ),
                            color,
                        );
                        job.wrap.max_width =
                            (body.width() - 54. - if item.favorite { 22. } else { 0. }).max(20.);
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        let galley = ui.painter().layout_job(job);
                        ui.painter()
                            .galley(pos2(x + 50., y - galley.size().y / 2.), galley, color);
                        if item.favorite {
                            wiz_ui::icons::paint(
                                ui.painter(),
                                Rect::from_center_size(
                                    body.right_center() - vec2(12., 0.),
                                    vec2(15., 15.),
                                ),
                                Icon::Pin,
                                p.accent,
                                p.accent,
                            );
                        }
                        wiz_ui::switch_at(ui, switch, &mut item.visible, &name);
                        if let Some(from) = response.dnd_hover_payload::<usize>()
                            && *from != index
                        {
                            let y = if *from < index {
                                rect.bottom()
                            } else {
                                rect.top()
                            };
                            ui.painter().hline(rect.x_range(), y, (2., p.accent));
                        }
                        if let Some(from) = response.dnd_release_payload::<usize>() {
                            reorder = Some((*from, index));
                        }
                        response.on_hover_text(&name);
                    });
                }
                if count == 0 {
                    caption(ui, "No matching commands");
                }
            });
        if let Some((from, to)) = reorder {
            self.reorder(from, to);
        }
        if ui
            .add(Button::secondary(Icon::Plus, "Add custom action"))
            .clicked()
        {
            self.add_action();
        }
    }

    pub fn details(&mut self, ui: &mut Ui) {
        let items = &self.draft.current().items;
        let index = self.selected;
        let Some(item) = items.get(index) else {
            caption(ui, "Choose a command to edit.");
            return;
        };
        let mut move_to = None;
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2((ui.available_width() - 92.).max(60.), 32.), |ui| {
                heading(ui, label(item, &self.catalog))
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                if ui
                    .add_enabled(
                        index + 1 < items.len(),
                        Button::icon(Icon::ChevronDown, "Move down"),
                    )
                    .clicked()
                {
                    move_to = Some(index + 1);
                }
                if ui
                    .add_enabled(index > 0, Button::icon(Icon::Up, "Move up"))
                    .clicked()
                {
                    move_to = Some(index.saturating_sub(1));
                }
            });
        });
        let origin = if item.custom.is_some() {
            "Custom program"
        } else if item.id.starts_with("host.") {
            "Provided by the app"
        } else if item.id.starts_with("wiz.") {
            "Wiz integration"
        } else {
            "Built-in action"
        };
        ui.label(
            egui::RichText::new(format!(
                "Command {} of {}   ·   {origin}",
                index + 1,
                items.len()
            ))
            .size(13.)
            .color(palette(ui.ctx()).muted),
        )
        .on_hover_text(&item.id);
        if let Some(to) = move_to {
            self.reorder(index, to);
            return;
        }
        let item = &mut self.draft.current_mut().items[index];
        let original = self.catalog.iter().find(|c| c.id == item.id);
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            wiz_ui::checkbox(ui, &mut item.visible, "Visible");
            wiz_ui::checkbox(ui, &mut item.favorite, "Favorite");
            if original.is_some_and(|c| c.advanced) {
                ui.add_enabled_ui(false, |ui| wiz_ui::checkbox(ui, &mut true, "Advanced"))
                    .response
                    .on_disabled_hover_text("This command is always advanced in the host app.");
            } else {
                wiz_ui::checkbox(ui, &mut item.advanced, "Advanced");
            }
        });
        section(ui, Icon::Edit, "Presentation");
        field(
            ui,
            "Display name",
            &mut item.label,
            original.map_or("Action name", |c| &c.label),
        );
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.label("Icon");
            let mut options = ICONS
                .iter()
                .map(|&s| (s.to_owned(), if s.is_empty() { "Automatic" } else { s }))
                .collect::<Vec<_>>();
            let existing = item.icon.clone();
            if !ICONS.contains(&existing.as_str()) {
                options.push((existing.clone(), &existing));
            }
            ui.add(
                wiz_ui::Dropdown::new("Icon", &mut item.icon, &options).width(ui.available_width()),
            );
            field(
                &mut cols[1],
                "Shortcut",
                &mut item.shortcut,
                original.map_or("Ctrl+Shift+K", |c| &c.shortcut),
            );
        });
        field(
            ui,
            "Group",
            &mut item.group,
            "Leave blank for the main menu",
        );
        let mut remove = false;
        if let Some(action) = &mut item.custom {
            remove = program(ui, action);
        }
        rules(ui, item);
        if remove {
            self.remove_action();
        }
    }
}

fn rules(ui: &mut Ui, item: &mut Item) {
    let rule = &mut item.rule;
    section(ui, Icon::Filter, "Selection rules");
    let p = palette(ui.ctx());
    Frame::new()
        .fill(p.panel)
        .corner_radius(10)
        .stroke((1., p.line))
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                wiz_ui::radio_value(ui, &mut rule.kind, Kind::Any, "Any");
                wiz_ui::radio_value(ui, &mut rule.kind, Kind::File, "Files");
                wiz_ui::radio_value(ui, &mut rule.kind, Kind::Folder, "Folders");
            });
            field(
                ui,
                "File extensions",
                &mut rule.extensions,
                "All types, or png, jpg, webp",
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("Min");
                ui.add(egui::DragValue::new(&mut rule.min_count));
                ui.label("Max");
                ui.add(egui::DragValue::new(&mut rule.max_count));
            });
            if rule.kind == Kind::Folder && !rule.extensions.trim().is_empty() {
                ui.colored_label(p.warning, "Clear file extensions to match folders.");
            } else if rule.max_count > 0 && rule.min_count > rule.max_count {
                ui.colored_label(p.danger, "Maximum must be at least the minimum.");
            } else {
                caption(ui, "Set a limit to 0 to leave it open.");
            }
        });
}

fn program(ui: &mut Ui, action: &mut CustomAction) -> bool {
    section(ui, Icon::Code, "Program");
    let mut edited = false;
    ui.horizontal(|ui| {
        edited |= ui
            .add(
                wiz_ui::text_edit(ui, &mut action.executable)
                    .desired_width((ui.available_width() - 70.).max(80.))
                    .hint_text("Absolute program path"),
            )
            .changed();
        if ui
            .add(Button::icon(Icon::Folder, "Choose a program"))
            .clicked()
            && let Some(path) = rfd::FileDialog::new().pick_file()
        {
            action.executable = path.display().to_string();
            edited = true;
        }
    });
    caption(
        ui,
        "One argument per row. Use {path} for the first item, {paths} for all items or {dir} for the directory.",
    );
    let mut remove = None;
    for (n, arg) in action.args.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            edited |= ui
                .add(
                    wiz_ui::text_edit(ui, arg)
                        .desired_width((ui.available_width() - 70.).max(80.))
                        .hint_text("Argument"),
                )
                .changed();
            if ui
                .add(Button::icon(Icon::Close, "Remove argument"))
                .clicked()
            {
                remove = Some(n);
            }
        });
    }
    if let Some(n) = remove {
        action.args.remove(n);
        edited = true;
    }
    if ui.add(Button::quiet(Icon::Plus, "Add argument")).clicked() {
        action.args.push(String::new());
        edited = true;
    }
    if edited {
        action.trusted = false;
    }
    if !std::path::Path::new(&action.executable).is_absolute() {
        caption(ui, "Choose an absolute program path to enable this action.");
    } else {
        wiz_ui::checkbox(
            ui,
            &mut action.trusted,
            "I trust this program and its arguments",
        );
    }
    ui.add(Button::quiet(Icon::Trash, "Remove custom action"))
        .clicked()
        && confirm(
            "Remove custom action?",
            "Remove this command from the current profile?",
        )
}
