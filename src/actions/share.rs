use super::Panel;
use std::path::{Path, PathBuf};

pub(super) fn folder(path: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("Select a path inside a folder.")?;
    if !parent.is_dir() {
        return Err("The containing folder is unavailable.".into());
    }
    #[cfg(windows)]
    let program =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows folder unavailable.")?)
            .join("explorer.exe");
    #[cfg(target_os = "macos")]
    let program = "/usr/bin/open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let program = "xdg-open";
    let mut child = std::process::Command::new(program)
        .arg(parent)
        .spawn()
        .map_err(|e| e.to_string())?;
    // Explorer can remain alive for the lifetime of the opened window.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
pub(super) const LABEL: &str = "Open Windows Share";
#[cfg(not(windows))]
pub(super) const LABEL: &str = "Open email draft with attachments";

#[cfg(windows)]
pub(super) fn launch(_: &egui::Context, paths: &[PathBuf]) -> Result<Panel, String> {
    use crate::windows::{Apartment, shell_menu};
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::GetActiveWindow, Shell::CMINVOKECOMMANDINFO,
        WindowsAndMessaging::SW_SHOWNORMAL,
    };
    let _apartment = Apartment::enter().map_err(|e| e.to_string())?;
    let menu = shell_menu(paths).map_err(|e| e.to_string())?;
    // The shell owns the chooser and must receive the host UI thread's HWND.
    let command = CMINVOKECOMMANDINFO {
        cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
        hwnd: unsafe { GetActiveWindow() },
        lpVerb: windows::core::s!("Windows.ModernShare"),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { menu.InvokeCommand(&command) }
        .map_err(|e| format!("Windows Share is unavailable for this selection. {e}"))?;
    Ok(Panel::Report("Requested the Windows sharing panel.".into()))
}

#[cfg(target_os = "macos")]
pub(super) fn launch(_: &egui::Context, paths: &[PathBuf]) -> Result<Panel, String> {
    use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
    use objc2_app_kit::{NSSharingService, NSSharingServiceNameComposeEmail};
    use objc2_foundation::{NSArray, NSURL};
    MainThreadMarker::new().ok_or("Open the sharing panel on the main thread.")?;
    let urls = paths
        .iter()
        .map(|p| NSURL::from_file_path(p).ok_or("Invalid attachment path."))
        .collect::<Result<Vec<_>, _>>()?;
    // NSSharingService accepts an untyped NSArray of pasteboard writers. All
    // objects here are NSURL instances, which conform to NSPasteboardWriting.
    let urls: Retained<NSArray<AnyObject>> =
        unsafe { Retained::cast_unchecked(NSArray::from_retained_slice(&urls)) };
    unsafe {
        let service = NSSharingService::sharingServiceNamed(NSSharingServiceNameComposeEmail)
            .ok_or("No email sharing service is installed.")?;
        if !service.canPerformWithItems(Some(&urls)) {
            return Err("Cannot attach this selection.".into());
        }
        service.performWithItems(&urls);
    }
    Ok(Panel::Report("Requested an email draft.".into()))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn launch(ctx: &egui::Context, paths: &[PathBuf]) -> Result<Panel, String> {
    let paths = paths.to_vec();
    super::worker(ctx, move || {
        let mut command = std::process::Command::new("xdg-email");
        for path in paths {
            if !path.is_file() {
                return Err("Select regular files to attach.".into());
            }
            command.arg("--attach").arg(path);
        }
        let status = command
            .status()
            .map_err(|e| format!("Could not open xdg-email. {e}"))?;
        if !status.success() {
            return Err(format!("Email app unavailable. {status}"));
        }
        Ok(Panel::Report("Requested an email draft.".into()))
    })
}
