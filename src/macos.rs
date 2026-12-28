//! Query Launch Services for file handlers. Its registry includes applications
//! installed after the host was built.

use std::collections::BTreeSet;
use std::path::PathBuf;

use egui::Ui;
use objc2::rc::Retained;
use objc2_app_kit::{NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSArray, NSURL};

fn urls(paths: &[PathBuf]) -> Result<Retained<NSArray<NSURL>>, String> {
    let urls = paths
        .iter()
        .map(|path| {
            NSURL::from_file_path(path)
                .ok_or_else(|| format!("Cannot open the path {}.", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(NSArray::from_retained_slice(&urls))
}

/// Only show applications which accept every item in the selection.
fn handlers(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    // URLsForApplicationsToOpenURL was added in macOS Monterey.
    if !objc2::available!(macos = 12.0) {
        return Ok(Vec::new());
    }
    let workspace = NSWorkspace::sharedWorkspace();
    let mut common = None::<BTreeSet<PathBuf>>;
    for url in urls(paths)?.to_vec() {
        let apps = workspace.URLsForApplicationsToOpenURL(&url).to_vec();
        let candidates = apps.iter().filter_map(|app| app.to_file_path());
        if let Some(found) = &mut common {
            let possible = candidates.collect::<BTreeSet<_>>();
            found.retain(|app| possible.contains(app));
            if found.is_empty() {
                break;
            }
        } else {
            common = Some(candidates.collect());
        }
    }
    let mut apps = Vec::from_iter(common.into_iter().flatten());
    apps.sort_by_cached_key(|app| {
        app.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    });
    Ok(apps)
}

pub(super) fn native_menu(
    ui: &mut Ui,
    paths: &[PathBuf],
    _owner: isize,
) -> Option<Result<(), String>> {
    if crate::item(ui, "Show in Finder", "", true) {
        return Some(urls(paths).map(|files| {
            NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&files);
        }));
    }
    if !objc2::available!(macos = 12.0) {
        return None;
    }
    let mut picked = None;
    crate::submenu(ui, "Open with", |ui| {
        let Some(apps) = crate::native_icons::installed(ui, paths, |selection| {
            objc2::rc::autoreleasepool(|_| handlers(selection))
        }) else {
            return;
        };
        if apps.is_empty() {
            ui.weak("No common application for this selection.");
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                for app in apps.iter() {
                    let name = app.file_stem().unwrap_or(app.as_os_str()).to_string_lossy();
                    let icon = crate::native_icons::visible_icon(ui, app);
                    if crate::icon_button(ui, &name, icon.as_ref(), true)
                        .on_hover_text(app.display().to_string())
                        .clicked()
                    {
                        picked = Some(open(paths, app));
                        ui.close();
                        break;
                    }
                }
            });
    });
    picked
}

fn open(paths: &[PathBuf], app: &std::path::Path) -> Result<(), String> {
    let files = urls(paths)?;
    let application = NSURL::from_directory_path(app).ok_or("Cannot locate this application.")?;
    NSWorkspace::sharedWorkspace().openURLs_withApplicationAtURL_configuration_completionHandler(
        &files,
        &application,
        &NSWorkspaceOpenConfiguration::configuration(),
        None,
    );
    Ok(())
}
