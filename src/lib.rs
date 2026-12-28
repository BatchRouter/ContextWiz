//! A compact file menu shared by Wiz desktop apps.
//!
//! Call [`menu`] inside an egui context menu. The host chooses which actions
//! to offer and handles them. Pass the same selection to [`native_menu`] for
//! installed applications and platform commands.
//!
//! ```no_run
//! # fn show(response: &egui::Response, paths: &[std::path::PathBuf], owner: isize) {
//! response.context_menu(|ui| {
//!     contextwiz::menu(ui, |ui| {
//!         if contextwiz::item(ui, "Copy path", "", paths.len() == 1) {
//!             ui.ctx().copy_text(paths[0].to_string_lossy().into_owned());
//!         }
//!         if let Some(Err(message)) = contextwiz::native_menu(ui, paths, owner) {
//!             eprintln!("{message}");
//!         }
//!     });
//! });
//! # }
//! ```

use std::path::PathBuf;

use egui::{Atom, Button, Response, Ui, vec2};

pub mod actions;
pub mod engine;
mod icons;
mod native_icons;
pub mod tools;
pub use native_icons::program_icon;

mod selection;
pub use selection::{catalog, dialogs, selection_menu};

/// Draw a built-in outline icon using the current foreground and interaction state.
pub fn paint_icon(ui: &Ui, response: &Response, center: egui::Pos2, label: &str) {
    icons::paint(ui, response, center, label);
}

/// Draw an application row without closing the menu.
pub fn icon_button(
    ui: &mut Ui,
    label: &str,
    texture: Option<&egui::TextureHandle>,
    enabled: bool,
) -> Response {
    let Some(texture) = texture else {
        return button(ui, label, "", enabled);
    };
    let icon = egui::Image::new((texture.id(), vec2(15., 15.)));
    let row = Button::new((icon, label))
        .min_size(vec2(ui.min_rect().width(), 25.))
        .corner_radius(5)
        .frame_when_inactive(false);
    ui.add_enabled(enabled, row)
}

/// Present an application in a menu, using a cached texture when available.
pub fn icon_item(
    ui: &mut Ui,
    label: &str,
    texture: Option<&egui::TextureHandle>,
    enabled: bool,
) -> bool {
    if icon_button(ui, label, texture, enabled).clicked() {
        ui.close();
        true
    } else {
        false
    }
}
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Apply the host's colors and typography with compact, consistently sized rows.
/// Use inside a popup. Hosts can mix in their own submenus and widgets.
pub fn menu<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.set_min_width(226.0_f32.min(ui.ctx().content_rect().width()));
        ui.spacing_mut().item_spacing = vec2(7.0, 2.0);
        ui.spacing_mut().interact_size.y = 25.0;
        ui.spacing_mut().button_padding = vec2(7.0, 2.0);
        contents(ui)
    })
    .inner
}

/// Draw a command without closing its popup. Pass an empty shortcut to omit it.
pub fn button(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool) -> Response {
    let id = ui.next_auto_id().with("symbol");
    let icon = Atom::custom(id, vec2(15.0, 15.0));
    let mut button = Button::new((icon, label))
        .min_size(vec2(ui.min_rect().width(), 25.0))
        .corner_radius(5)
        .frame_when_inactive(false);
    if !shortcut.is_empty() {
        button = button.shortcut_text(shortcut);
    }
    // Paint in the same enabled scope as the text, using egui's actual icon
    // slot even when a host changes alignment, padding or button frames.
    ui.add_enabled(enabled, |ui: &mut Ui| {
        let row = button.atom_ui(ui);
        if let Some(slot) = row.rect(id) {
            icons::paint(ui, &row.response, slot.center(), label);
        }
        row.response
    })
}

/// Draw a command, closing the popup and returning true when activated.
pub fn item(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    if button(ui, label, shortcut, enabled).clicked() {
        ui.close();
        true
    } else {
        false
    }
}

/// Separate groups of related actions.
pub fn separator(ui: &mut Ui) {
    ui.separator();
}

// Keep egui's hover-to-open behavior and submenu indicator while reserving
// the same leading space as the host's commands.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn submenu(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    let slot = Atom::custom(ui.next_auto_id().with("symbol"), vec2(15.0, 15.0));
    let row = ui.menu_button((slot, label), contents).response;
    if ui.is_rect_visible(row.rect) {
        let center = row.rect.left_center() + vec2(ui.spacing().button_padding.x + 7.5, 0.0);
        icons::paint(ui, &row, center, label);
    }
}

/// Show platform commands for the current filesystem selection. Pass absolute
/// file or directory paths. Skip this call for virtual items or read-only pickers.
/// On Windows pass the owning window's HWND as an isize, or zero to use the
/// active window. Other platforms ignore the window handle.
///
/// Returns None until a command is chosen. Report any error in the host UI.
pub fn native_menu(ui: &mut Ui, paths: &[PathBuf], owner: isize) -> Option<Result<(), String>> {
    if paths.is_empty() || paths.iter().any(|path| !path.is_absolute()) {
        return None;
    }
    #[cfg(windows)]
    use crate::windows as platform;
    #[cfg(target_os = "linux")]
    use linux as platform;
    #[cfg(target_os = "macos")]
    use macos as platform;
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        let picked = platform::native_menu(ui, paths, owner);
        if picked.is_some() {
            ui.close();
        }
        picked
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (ui, owner);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_rows_align_and_virtual_selections_hide_native_commands() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            menu(ui, |ui| {
                let open = button(ui, "Open", "Enter", true);
                let paste = button(ui, "Paste", "Ctrl+V", false);
                assert!(open.enabled() && !paste.enabled());
                assert_eq!(open.rect.x_range(), paste.rect.x_range());
                assert!(open.rect.height() >= 25.0);
                assert!(paste.rect.top() >= open.rect.bottom());
                let before = ui.min_rect();
                assert!(native_menu(ui, &[], 0).is_none());
                assert!(native_menu(ui, &[PathBuf::from("relative")], 0).is_none());
                assert_eq!(before, ui.min_rect());
            });
        });
    }
}
