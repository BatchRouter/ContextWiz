//! Ask the Shell for a fresh selection menu when the user requests it.
//! Keeping its HMENU intact preserves extension submenus and owner-drawn items.
use std::cell::RefCell;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::{
    Foundation::{E_FAIL, E_INVALIDARG, HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        Threading::GetCurrentThreadId,
    },
    UI::{
        Input::KeyboardAndMouse::{GetActiveWindow, GetKeyState, VK_CONTROL, VK_SHIFT},
        Shell::{
            BHID_SFUIObject, CMF_EXTENDEDVERBS, CMF_ITEMMENU, CMIC_MASK_CONTROL_DOWN,
            CMIC_MASK_PTINVOKE, CMIC_MASK_SHIFT_DOWN, CMINVOKECOMMANDINFOEX, Common::ITEMIDLIST,
            DefSubclassProc, IContextMenu, IContextMenu2, IContextMenu3, RemoveWindowSubclass,
            SEE_MASK_UNICODE, SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
            SetWindowSubclass,
        },
        WindowsAndMessaging::{
            CreatePopupMenu, DestroyMenu, GetCursorPos, GetMenuItemCount, GetWindowThreadProcessId,
            HMENU, SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_DRAWITEM,
            WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR,
        },
    },
};
use windows::core::{Error, Interface, PCSTR, PCWSTR, Result};

pub fn native_menu(
    ui: &mut egui::Ui,
    paths: &[PathBuf],
    owner: isize,
) -> Option<std::result::Result<(), String>> {
    if !crate::button(ui, "More actions…", "", true)
        .on_hover_text("Windows Shell actions for this selection. Hold Shift for extra commands.")
        .clicked()
    {
        return None;
    }
    // Close the parent on dismissal too. Escape is handled by the Shell loop.
    ui.close();
    show_menu(paths, owner)
        .map_err(|error| format!("Windows Shell actions failed. {error}"))
        .transpose()
}

pub(super) struct Apartment;

impl Apartment {
    pub(super) fn enter() -> Result<Self> {
        // S_FALSE also requires a matching CoUninitialize on this thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Item(*mut ITEMIDLIST);

impl Item {
    fn parse(path: &Path) -> Result<Self> {
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        if !path.is_absolute() || wide.contains(&0) {
            return Err(Error::new(
                E_INVALIDARG,
                "Select an absolute filesystem path.",
            ));
        }
        wide.push(0);
        let mut id = std::ptr::null_mut();
        unsafe { SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut id, 0, None)? };
        Ok(Self(id))
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        // SHParseDisplayName allocates the absolute PIDL with the COM allocator.
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

pub(super) fn shell_menu(paths: &[PathBuf]) -> Result<IContextMenu> {
    if paths.is_empty() || u32::try_from(paths.len()).is_err() {
        return Err(Error::from_hresult(E_INVALIDARG));
    }
    let items = paths
        .iter()
        .map(|p| Item::parse(p))
        .collect::<Result<Vec<_>>>()?;
    let ids = items
        .iter()
        .map(|item| item.0.cast_const())
        .collect::<Vec<_>>();
    // Bind the entire selection once. A handler decides whether its verb applies
    // to the combination of files, folders and types.
    let array = unsafe { SHCreateShellItemArrayFromIDLists(&ids)? };
    unsafe { array.BindToHandler(None, &BHID_SFUIObject) }
}

struct Popup(HMENU);

impl Drop for Popup {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

const FIRST: u32 = 1;
const LAST: u32 = 0x7fff;

fn populate(menu: &IContextMenu, popup: &Popup, extended: bool) -> Result<()> {
    let flags = CMF_ITEMMENU | if extended { CMF_EXTENDEDVERBS } else { 0 };
    unsafe { menu.QueryContextMenu(popup.0, 0, FIRST, LAST, flags) }.ok()?;
    if unsafe { GetMenuItemCount(Some(popup.0)) } <= 0 {
        return Err(Error::new(
            E_FAIL,
            "No actions are available for this selection.",
        ));
    }
    Ok(())
}

fn show_menu(paths: &[PathBuf], owner: isize) -> Result<Option<()>> {
    let window = if owner == 0 {
        unsafe { GetActiveWindow() }
    } else {
        HWND(owner as _)
    };
    // Subclass only the calling UI thread's own window.
    if window.0.is_null()
        || unsafe { GetWindowThreadProcessId(window, None) != GetCurrentThreadId() }
    {
        return Err(Error::new(
            E_INVALIDARG,
            "Activate the file window and try again.",
        ));
    }
    let _apartment = Apartment::enter()?;
    let menu = shell_menu(paths)?;
    let popup = Popup(unsafe { CreatePopupMenu()? });
    populate(&menu, &popup, unsafe { GetKeyState(VK_SHIFT.0.into()) < 0 })?;
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point)? };
    let choice = {
        let _forward = Forward::install(window, &menu)?;
        // TPM_RETURNCMD returns an item ID in the BOOL. Zero means dismissal.
        unsafe {
            TrackPopupMenu(
                popup.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                None,
                window,
                None,
            )
        }
        .0 as u32
    };
    if choice == 0 {
        return Ok(None);
    }
    let command = invocation(
        window,
        point,
        choice,
        unsafe { GetKeyState(VK_SHIFT.0.into()) < 0 },
        unsafe { GetKeyState(VK_CONTROL.0.into()) < 0 },
    )?;
    // InvokeCommand accepts the EX layout through its matching prefix and cbSize.
    unsafe { menu.InvokeCommand(std::ptr::from_ref(&command).cast())? };
    Ok(Some(()))
}

fn invocation(
    window: HWND,
    point: POINT,
    choice: u32,
    shift: bool,
    ctrl: bool,
) -> Result<CMINVOKECOMMANDINFOEX> {
    if !(FIRST..=LAST).contains(&choice) {
        return Err(Error::from_hresult(E_INVALIDARG));
    }
    // MAKEINTRESOURCE takes the zero-based verb offset, including offset zero.
    let offset = (choice - FIRST) as usize;
    let mut mask = SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE;
    if shift {
        mask |= CMIC_MASK_SHIFT_DOWN;
    }
    if ctrl {
        mask |= CMIC_MASK_CONTROL_DOWN;
    }
    Ok(CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: mask,
        hwnd: window,
        lpVerb: PCSTR(offset as *const u8),
        lpVerbW: PCWSTR(offset as *const u16),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: point,
        ..Default::default()
    })
}

// A drop-down may load verbs only as it opens. Forward its menu messages
// during TrackPopupMenu, then restore the host before invoking any command.
// A thread-local COM reference avoids passing a borrowed Rust pointer through
// the window procedure, even if a handler destroys the owner while tracking.
#[derive(Clone)]
enum Handler {
    V3(IContextMenu3),
    V2(IContextMenu2),
}

thread_local! {
    static ACTIVE: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

struct Forward(HWND);

impl Forward {
    fn install(window: HWND, menu: &IContextMenu) -> Result<Option<Self>> {
        let handler = if let Ok(v3) = menu.cast::<IContextMenu3>() {
            Handler::V3(v3)
        } else if let Ok(v2) = menu.cast::<IContextMenu2>() {
            Handler::V2(v2)
        } else {
            return Ok(None);
        };
        if ACTIVE.with_borrow(Option::is_some) {
            return Err(Error::new(E_FAIL, "A Windows menu is already open."));
        }
        if !unsafe { SetWindowSubclass(window, Some(forward), 0, 0) }.as_bool() {
            return Err(Error::new(E_FAIL, "Could not attach the Windows menu."));
        }
        ACTIVE.set(Some(handler));
        Ok(Some(Self(window)))
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        let _ = unsafe { RemoveWindowSubclass(self.0, Some(forward), 0) };
        ACTIVE.take();
    }
}

unsafe extern "system" fn forward(
    window: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let draw = matches!(msg, WM_DRAWITEM | WM_MEASUREITEM) && w.0 == 0;
    if draw || matches!(msg, WM_INITMENUPOPUP | WM_MENUCHAR) {
        // Release the TLS borrow before an extension pumps more messages.
        match ACTIVE.with_borrow(Clone::clone) {
            Some(Handler::V3(menu)) => {
                let mut out = LRESULT::default();
                if unsafe { menu.HandleMenuMsg2(msg, w, l, Some(&mut out)) }.is_ok() {
                    return out;
                }
            }
            Some(Handler::V2(menu))
                if msg != WM_MENUCHAR && unsafe { menu.HandleMenuMsg(msg, w, l) }.is_ok() =>
            {
                return LRESULT(isize::from(draw));
            }
            _ => {}
        }
    }
    unsafe { DefSubclassProc(window, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_command_ids_to_shell_offsets() {
        let point = POINT { x: -40, y: 80 };
        for choice in [FIRST, FIRST + 1, LAST] {
            let cmd = invocation(HWND::default(), point, choice, true, false).unwrap();
            assert_eq!(cmd.lpVerb.0 as usize, (choice - FIRST) as usize);
            assert_eq!(cmd.lpVerbW.0 as usize, (choice - FIRST) as usize);
            assert_ne!(cmd.fMask & SEE_MASK_UNICODE, 0);
            assert_ne!(cmd.fMask & CMIC_MASK_SHIFT_DOWN, 0);
            assert_eq!(cmd.fMask & CMIC_MASK_CONTROL_DOWN, 0);
            assert_eq!(cmd.ptInvoke, point);
        }
        for choice in [0, LAST + 1] {
            assert!(invocation(HWND::default(), point, choice, false, false).is_err());
        }
    }

    #[test]
    fn rejects_ambiguous_paths_before_parsing() {
        assert!(Item::parse(Path::new("relative.txt")).is_err());
        assert!(Item::parse(Path::new("C:\\first\0second")).is_err());
        assert!(shell_menu(&[]).is_err());
    }

    #[test]
    fn windows_supplies_selection_menus_without_invoking_a_command() -> Result<()> {
        let _apartment = Apartment::enter()?;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = [root.join("lib.rs"), root.join("windows.rs")];
        for paths in [&files[..1], &files[..], std::slice::from_ref(&root)] {
            let menu = shell_menu(paths)?;
            let popup = Popup(unsafe { CreatePopupMenu()? });
            populate(&menu, &popup, false)?;
        }
        Ok(())
    }
}
