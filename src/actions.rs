//! Built-in actions for absolute filesystem selections. Register [`commands`]
//! in the host, dispatch the chosen ID with [`start`], then call [`dialogs`]
//! every frame, including after the context menu has closed.
use crate::engine::Command;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

mod files;
mod read;
mod share;
#[cfg(test)]
mod tests;

const ACTIONS: &[(&str, &str)] = &[
    ("smart.preview", "Quick preview"),
    ("smart.compare", "Compare two files"),
    ("smart.folder", "Open containing folder"),
    ("smart.markdown", "Copy Markdown link"),
    ("smart.relative", "Copy relative path…"),
    ("smart.shell", "Copy shell-safe path"),
    ("smart.duplicate", "Duplicate…"),
    ("smart.rename", "Batch rename…"),
    ("smart.symlink", "Create symbolic link…"),
    ("smart.hardlink", "Create hard link…"),
    ("smart.share", "Share…"),
];

/// All smart actions for a profile editor, independent of a selection.
pub fn catalog() -> Vec<Command> {
    ACTIONS
        .iter()
        .map(|&(id, label)| {
            let mut command = Command::new(id, label);
            command.advanced = matches!(id, "smart.symlink" | "smart.hardlink" | "smart.shell");
            command
        })
        .collect()
}

fn available(id: &str, paths: &[PathBuf]) -> bool {
    !paths.is_empty()
        && paths.iter().all(|p| {
            p.is_absolute()
                && p.file_name().is_some()
                && !p.as_os_str().as_encoded_bytes().contains(&0)
        })
        && match id {
            "smart.preview" | "smart.folder" | "smart.symlink" | "smart.hardlink" => {
                paths.len() == 1
            }
            "smart.compare" => paths.len() == 2 && paths[0] != paths[1],
            _ => true,
        }
}

/// Selection shape is checked without filesystem I/O. Inspecting files on
/// network mounts, generating names and reading contents happen on demand.
pub fn commands(paths: &[PathBuf]) -> Vec<Command> {
    let mut list = catalog();
    for cmd in &mut list {
        cmd.enabled = available(&cmd.id, paths);
    }
    list
}

#[derive(Clone)]
enum Panel {
    Working(Arc<OnceLock<Result<Panel, String>>>),
    Confirm(files::Plan),
    Relative(Vec<PathBuf>, String),
    Share(Vec<PathBuf>),
    Report(String),
    Clipboard(String),
    Copied(std::time::Instant),
}

fn key(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("contextwiz.actions", ctx.viewport_id()))
}

fn worker(
    ctx: &egui::Context,
    job: impl FnOnce() -> Result<Panel, String> + Send + 'static,
) -> Result<Panel, String> {
    let output = Arc::new(OnceLock::new());
    let pending = Panel::Working(output.clone());
    let repaint = ctx.clone();
    std::thread::Builder::new()
        .name("contextwiz-files".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                .unwrap_or_else(|_| Err("The file task stopped unexpectedly.".into()));
            let _ = output.set(result);
            repaint.request_repaint();
        })
        .map_err(|e| e.to_string())?;
    Ok(pending)
}

/// Start an action. Invalid IDs and selections fail synchronously. Results,
/// confirmations and any asynchronous errors are shown by [`dialogs`].
pub fn start(ctx: &egui::Context, id: &str, paths: &[PathBuf]) -> Result<(), String> {
    let &(id, title) = ACTIONS
        .iter()
        .find(|&&(key, _)| key == id)
        .ok_or("Unknown smart action.")?;
    if !available(id, paths) {
        return Err("Select the required number of absolute filesystem paths.".into());
    }
    let key = key(ctx);
    if ctx.data(|d| {
        d.get_temp::<Option<Dialog>>(key)
            .flatten()
            .is_some_and(|d| matches!(d.panel, Panel::Working(_)))
    }) {
        return Err("A file operation is still in progress.".into());
    }
    let paths = paths.to_vec();
    let panel = match id {
        "smart.markdown" | "smart.shell" => {
            ctx.copy_text(read::clipboard(id, &paths)?);
            Panel::Copied(std::time::Instant::now())
        }
        "smart.relative" => {
            let mut base = paths[0].parent().unwrap_or(Path::new(""));
            while !paths.iter().all(|p| p.starts_with(base)) {
                let Some(parent) = base.parent() else {
                    return Err("Select items on the same volume.".into());
                };
                base = parent;
            }
            let base = base
                .to_str()
                .ok_or("The folder name is not Unicode.")?
                .to_owned();
            Panel::Relative(paths, base)
        }
        "smart.share" => Panel::Share(paths),
        _ => worker(ctx, move || match id {
            "smart.preview" => read::preview(&paths[0]).map(Panel::Report),
            "smart.compare" => read::compare(&paths[0], &paths[1]).map(Panel::Report),
            "smart.folder" => {
                share::folder(&paths[0]).map(|_| Panel::Report("Opened containing folder.".into()))
            }
            _ => files::Plan::prepare(id, paths).map(Panel::Confirm),
        })?,
    };
    ctx.data_mut(|d| d.insert_temp(key, Some(Dialog { title, panel })));
    ctx.request_repaint();
    Ok(())
}

#[derive(Clone)]
struct Dialog {
    title: &'static str,
    panel: Panel,
}

/// Render in the same viewport as [`start`]. A running operation survives the
/// popup and keeps its original selection even if the host navigates away.
pub fn dialogs(ctx: &egui::Context) {
    let key = key(ctx);
    let Some(mut dialog) = ctx
        .data_mut(|d| d.remove_temp::<Option<Dialog>>(key))
        .flatten()
    else {
        return;
    };
    if let Panel::Working(result) = &dialog.panel
        && let Some(result) = result.get()
    {
        dialog.panel = result.clone().unwrap_or_else(Panel::Report);
    }
    if let Panel::Clipboard(text) = dialog.panel {
        ctx.copy_text(text);
        dialog.panel = Panel::Copied(std::time::Instant::now());
    }
    if let Panel::Copied(when) = dialog.panel {
        let duration = std::time::Duration::from_secs(2);
        if let Some(remaining) = duration.checked_sub(when.elapsed()) {
            egui::Area::new(key.with("copied"))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -24.0])
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(if dialog.title == "Copy shell-safe path" {
                            if cfg!(windows) {
                                "Copied for PowerShell"
                            } else {
                                "Copied for a POSIX shell"
                            }
                        } else {
                            "Copied to clipboard"
                        });
                    });
                });
            ctx.request_repaint_after(remaining);
            ctx.data_mut(|d| d.insert_temp(key, Some(dialog)));
        }
        return;
    }
    let mut open = true;
    let mut window = egui::Window::new(dialog.title.trim_end_matches('…'))
        .id(key.with("window"))
        .default_width(460.0)
        .collapsible(false)
        .vscroll(true);
    if !matches!(dialog.panel, Panel::Working(_)) {
        window = window.open(&mut open);
    }
    let mut done = false;
    let mut next = None;
    window.show(ctx, |ui| {
        match &mut dialog.panel {
            Panel::Working(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Working…");
                });
                return;
            }
            Panel::Confirm(plan) => {
                if let Some(changes) = plan.show(ui) {
                    next = Some(worker(ctx, move || changes.apply().map(Panel::Report)));
                }
            }
            Panel::Relative(paths, base) => {
                ui.label("Base folder");
                ui.add(egui::TextEdit::singleline(base).desired_width(f32::INFINITY));
                let text = read::relative(paths, Path::new(base));
                match text {
                    Ok(text) => {
                        ui.monospace(&text);
                        if ui.button("Copy relative paths").clicked() {
                            let folder = PathBuf::from(&*base);
                            next = Some(worker(ctx, move || {
                                if !folder.is_dir() {
                                    return Err("Choose an existing folder.".into());
                                }
                                Ok(Panel::Clipboard(text))
                            }));
                        }
                    }
                    Err(message) => {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                }
            }
            Panel::Share(paths) => {
                ui.label(format!(
                    "{} selected. Choose the recipient in the sharing app.",
                    paths.len()
                ));
                for path in paths.iter() {
                    ui.monospace(path.display().to_string());
                }
                if ui.button(share::LABEL).clicked() {
                    next = Some(share::launch(ctx, paths));
                }
            }
            Panel::Report(text) => {
                ui.monospace(text.as_str());
            }
            Panel::Clipboard(_) | Panel::Copied(_) => unreachable!(),
        }
        done = ui
            .button(if matches!(dialog.panel, Panel::Report(_)) {
                "Close"
            } else {
                "Cancel"
            })
            .clicked();
    });
    if let Some(result) = next {
        dialog.panel = result.unwrap_or_else(Panel::Report);
        ctx.request_repaint();
    }
    if open && !done {
        ctx.data_mut(|d| d.insert_temp(key, Some(dialog)));
    }
}
