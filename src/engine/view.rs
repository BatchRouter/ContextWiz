use egui::{
    Atom, Button, Color32, Frame, Response, ScrollArea, Ui, UiKind, Visuals,
    containers::menu::{self, SubMenu},
    vec2,
};

use super::{
    Command, Density, HashSet, Kind, PathBuf, Profile, Theme,
    keys::{self, Navigation},
    rows::{self, Row, Section},
};

/// Render the profile in a host popup, closing it when the user chooses a command.
/// Call once per frame with the same stable IDs. This function never launches
/// programs. Persist a successful pick with [super::Profiles::record].
pub fn show(
    ui: &mut Ui,
    profile: &Profile,
    commands: &[Command],
    paths: &[PathBuf],
) -> Option<String> {
    let picked = render(ui, profile, commands, paths, None, true);
    if picked.is_some()
        && (ui.stack().contained_in(UiKind::Menu) || ui.stack().contained_in(UiKind::Popup))
    {
        ui.close();
    }
    picked
}

/// Interactive preview using the supplied kind for every path. Never inspects
/// the sample paths or closes its parent, and ignores keys when inactive.
pub fn preview(
    ui: &mut Ui,
    profile: &Profile,
    commands: &[Command],
    paths: &[PathBuf],
    kind: Kind,
    keyboard: bool,
) -> Option<String> {
    render(ui, profile, commands, paths, Some(kind), keyboard)
}

fn render(
    ui: &mut Ui,
    profile: &Profile,
    commands: &[Command],
    paths: &[PathBuf],
    kind: Option<Kind>,
    keyboard: bool,
) -> Option<String> {
    let id = ui.make_persistent_id(("contextwiz", &profile.name));
    let frame = ui.ctx().cumulative_frame_nr();
    let mut nav = ui
        .data_mut(|data| data.get_temp::<Navigation>(id))
        .unwrap_or_default();
    if frame > nav.frame + 1 {
        nav = Navigation::default();
    }
    nav.frame = frame;
    let rows = rows::resolve(
        profile,
        commands,
        paths,
        kind,
        ui.input(|i| i.modifiers.shift),
    );
    if keyboard && ui.is_enabled() {
        if let Some(pick) = keys::shortcut(ui, &rows, &nav) {
            ui.data_mut(|data| data.remove::<Navigation>(id));
            return Some(pick);
        }
        nav.search(ui);
    }
    if !nav.group.is_empty() && !rows.iter().any(|row| row.group == nav.group) {
        nav.enter("");
    }
    let root = nav.group.is_empty() && nav.query.is_empty();
    let query = nav.query.to_lowercase();
    let mut seen = HashSet::new();
    let entries: Vec<_> = rows
        .iter()
        .copied()
        .filter(|row| {
            if !query.is_empty() {
                row.matches(&query)
            } else if root {
                row.group.is_empty() || seen.insert(row.group)
            } else {
                row.group == nav.group
            }
        })
        .collect();
    let previous = nav.cursor;
    let activate = if keyboard && ui.is_enabled() {
        nav.navigate(ui, &entries, root)
    } else {
        None
    };
    let mut pick = None;
    let mut open = None;
    // Soften the change between a group and its parent without moving hit
    // targets. Floating pointer submenus use egui's own popup transition.
    let inside = !nav.group.is_empty();
    let duration = ui.style().animation_time.min(0.12);
    let transition = ui
        .ctx()
        .animate_bool_with_time(id.with("group"), inside, duration);
    surface(ui, profile, |ui| {
        if profile.theme != Theme::HighContrast && duration > 0.0 {
            let progress = if inside { transition } else { 1.0 - transition };
            ui.multiply_opacity(0.7 + 0.3 * progress);
        }
        if !nav.query.is_empty() {
            ui.add(egui::Label::new(format!("Search   {}", nav.query)).truncate());
            ui.separator();
        } else if !nav.group.is_empty() {
            if ui.button(format!("←   {}", nav.group)).clicked() {
                open = Some("");
            }
            ui.separator();
        }
        if entries.is_empty() {
            ui.weak(if nav.query.is_empty() {
                "No available commands"
            } else {
                "No matching commands"
            });
        }
        let mut section = None;
        for (index, row) in entries.iter().enumerate() {
            if root {
                let next = std::mem::discriminant(&row.section);
                if section != Some(next) {
                    if section.is_some() {
                        ui.separator();
                    }
                    match row.section {
                        Section::Favorites => {
                            ui.small("Favorites");
                        }
                        Section::Recent(_) => {
                            ui.small("Recent");
                        }
                        Section::Main => {}
                    }
                    section = Some(next);
                }
            }
            let group = root && !row.group.is_empty();
            let selected = nav.cursor == Some(index);
            let response = row_button(ui, profile, *row, group, selected);
            if selected && previous != nav.cursor {
                response.scroll_to_me(None);
                response.request_focus();
            }
            if group {
                if activate == Some(index) || response.clicked() && !menu::is_in_menu(ui) {
                    open = Some(row.group);
                } else if menu::is_in_menu(ui) && response.interact_rect.is_positive() {
                    SubMenu::new().show(ui, &response, |ui| {
                        surface(ui, profile, |ui| {
                            for child in rows.iter().filter(|child| child.group == row.group) {
                                if row_button(ui, profile, *child, false, false).clicked() {
                                    pick = Some(child.id.to_owned());
                                }
                            }
                        });
                    });
                }
            } else if row.enabled && (response.clicked() || activate == Some(index)) {
                pick = Some(row.id.to_owned());
            }
        }
    });
    if let Some(group) = open {
        nav.enter(group);
        ui.request_repaint();
    }
    if pick.is_some() {
        nav = Navigation::default();
    }
    ui.data_mut(|data| data.insert_temp(id, nav));
    pick
}

fn surface(ui: &mut Ui, profile: &Profile, draw: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        let visuals = match profile.theme {
            Theme::Host => None,
            Theme::Light => Some(Visuals::light()),
            Theme::Dark => Some(Visuals::dark()),
            Theme::HighContrast => {
                let mut dark = Visuals::dark();
                dark.window_fill = Color32::BLACK;
                dark.override_text_color = Some(Color32::WHITE);
                dark.widgets.hovered.weak_bg_fill = Color32::from_rgb(0, 68, 148);
                dark.selection.bg_fill = Color32::from_rgb(0, 68, 148);
                dark.widgets.inactive.fg_stroke.color = Color32::WHITE;
                Some(dark)
            }
        };
        let mut frame = Frame::NONE;
        if let Some(visuals) = visuals {
            frame = frame.fill(visuals.window_fill).corner_radius(5);
            ui.style_mut().visuals = visuals;
        }
        let height = match profile.density {
            Density::Compact => 23.0,
            Density::Comfortable => 28.0,
            Density::Spacious => 36.0,
        };
        let bounds = ui.ctx().content_rect().size() - vec2(20.0, 24.0);
        let width = bounds.x.min(ui.available_width()).clamp(1.0, 280.0);
        let max_height = bounds.y.min(ui.available_height()).clamp(1.0, 520.0);
        ui.set_width(width);
        ui.spacing_mut().interact_size.y = height;
        ui.spacing_mut().item_spacing = vec2(7.0, 2.0);
        ui.spacing_mut().button_padding = vec2(7.0, 2.0);
        frame.show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, true])
                .min_scrolled_height(1.0)
                .max_height(max_height)
                .show(ui, draw);
        });
    });
}

fn row_button(
    ui: &mut Ui,
    profile: &Profile,
    row: Row<'_>,
    group: bool,
    selected: bool,
) -> Response {
    let width = ui.available_width();
    let (label, shortcut, icon) = if group {
        (row.group, "▶", "Show in folder")
    } else {
        (row.label, row.shortcut, row.icon)
    };
    let symbol = ui.next_auto_id().with("symbol");
    let mut button = if profile.show_icons {
        Button::new((Atom::custom(symbol, vec2(15.0, 15.0)), label))
    } else {
        Button::new(label)
    }
    .min_size(vec2(width, ui.spacing().interact_size.y))
    .frame_when_inactive(false)
    .selected(selected)
    .corner_radius(5)
    .truncate();
    if !shortcut.is_empty() && (group || width >= 160.0) {
        button = button.shortcut_text(shortcut);
    }
    ui.add_enabled(group || row.enabled, |ui: &mut Ui| {
        let layout = button.atom_ui(ui);
        if let Some(slot) = layout.rect(symbol)
            && ui.is_rect_visible(slot)
        {
            let installed = (!group && row.use_installed_icon)
                .then(|| crate::tools::cached_program(ui.ctx(), row.id))
                .flatten();
            let texture = if group {
                None
            } else {
                row.program
                    .or(installed.as_deref())
                    .and_then(|path| crate::program_icon(ui.ctx(), path))
            };
            if let Some(texture) = texture {
                ui.painter().image(
                    texture.id(),
                    slot,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    Color32::WHITE,
                );
            } else {
                crate::icons::paint(ui, &layout.response, slot.center(), icon);
            }
        }
        layout.response
    })
    .on_hover_text(label)
}
