//! Read only program artwork. Windows owns all extension icons and drawing
//! inside the Shell selection menu itself.
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, Prefix};

use egui::ColorImage;
use windows::{
    Win32::{
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GdiFlush, SelectObject,
        },
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        UI::{
            Shell::{SHFILEINFOW, SHGFI_ICON, SHGetFileInfoW},
            WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON},
        },
    },
    core::PCWSTR,
};

fn executable(program: &Path) -> Option<PathBuf> {
    if program.is_absolute() {
        return Some(program.to_owned());
    }
    if program.file_name()? != program.as_os_str() {
        return None;
    }
    let mut name = program.to_owned();
    if name.extension().is_none() {
        name.set_extension("exe");
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

pub(super) fn load(program: &Path) -> Option<ColorImage> {
    let path = executable(program)?;
    // Imported profiles can supply arbitrary strings. Don't contact a UNC
    // server, follow a shortcut, or pass a device path to the Shell for art.
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        || !path.extension()?.eq_ignore_ascii_case("exe")
    {
        return None;
    }
    // Shell paths use backslashes even when the host constructed a PathBuf
    // with portable '/' components.
    let mut name = path
        .as_os_str()
        .encode_wide()
        .map(|unit| {
            if unit == u16::from(b'/') {
                u16::from(b'\\')
            } else {
                unit
            }
        })
        .collect::<Vec<_>>();
    if name.contains(&0) {
        return None;
    }
    name.push(0);
    // Overlapping first calls to SHGetFileInfoW on separate STAs can return
    // a null icon for a valid executable. Serialize Shell extraction, never
    // the UI, and keep the apartment alive until its HICON is released.
    static EXTRACT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = EXTRACT.lock().unwrap_or_else(|e| e.into_inner());
    let _apartment = crate::windows::Apartment::enter().ok()?;
    let mut info = SHFILEINFOW::default();
    let status = unsafe {
        SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES::default(),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON,
        )
    };
    let icon = info.hIcon;
    if status == 0 || icon.is_invalid() {
        return None;
    }
    let image = render(icon);
    // SHGFI_ICON transfers ownership to this caller.
    let _ = unsafe { DestroyIcon(icon) };
    image
}

fn render(icon: HICON) -> Option<ColorImage> {
    const EDGE: usize = 32;
    const BYTES: usize = EDGE * EDGE * 4;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: EDGE as i32,
            biHeight: -(EDGE as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // Top-down 32-bit DIB. This worker exclusively owns the DC and bitmap.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let mut bits = std::ptr::null_mut();
        let mut result = None;
        if let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let previous = SelectObject(dc, bitmap.into());
            if !previous.is_invalid() && !bits.is_null() {
                // Both mask and alpha icons can be composited over black
                // and white to recover premultiplied opacity.
                let draw = |background: u8| {
                    let bytes = bits.cast::<u8>();
                    bytes.write_bytes(background, BYTES);
                    let drawn =
                        DrawIconEx(dc, 0, 0, icon, EDGE as i32, EDGE as i32, 0, None, DI_NORMAL);
                    let flushed = GdiFlush().as_bool();
                    (drawn.is_ok() && flushed)
                        .then(|| std::slice::from_raw_parts(bytes, BYTES).to_vec())
                };
                if let (Some(mut black), Some(white)) = (draw(0), draw(255)) {
                    for (dst, src) in black
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(white.as_chunks::<4>().0)
                    {
                        dst[3] = 255 - src[1].saturating_sub(dst[1]);
                        dst.swap(0, 2);
                    }
                    result = Some(ColorImage::from_rgba_premultiplied([EDGE, EDGE], &black));
                }
            }
            if !previous.is_invalid() {
                SelectObject(dc, previous);
            }
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(dc);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_installed_executable_icon_without_invoking_it() {
        let app = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
        let image = load(&app).expect("cmd.exe Shell artwork");
        assert_eq!(image.size, [32, 32]);
        assert!(image.pixels.iter().any(|pixel| pixel.a() > 0));
        assert!(load(Path::new("C:\\bad\0path.exe")).is_none());
        assert!(load(Path::new(r"\\invalid.example\share\demo.exe")).is_none());
        assert!(load(Path::new(r"C:\demo.lnk")).is_none());
    }

    #[test]
    fn requests_share_a_single_texture_in_the_host_context() {
        let ctx = egui::Context::default();
        let app = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let first = loop {
            if let Some(texture) = super::super::program_icon(&ctx, &app) {
                break texture;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let second = super::super::program_icon(&ctx, &app).unwrap();
        assert_eq!(first.id(), second.id());
    }
}
