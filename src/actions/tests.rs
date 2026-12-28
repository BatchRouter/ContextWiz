use super::*;

#[cfg(windows)]
#[test]
#[ignore = "Local inspection only. Does not invoke any menu command."]
fn check_share_verb() {
    use crate::windows::{Apartment, shell_menu};
    use windows::Win32::UI::{
        Shell::{CMF_ITEMMENU, GCS_VERBA},
        WindowsAndMessaging::{CreatePopupMenu, DestroyMenu},
    };
    let _apartment = Apartment::enter().unwrap();
    let tmp = Scratch::new();
    let file = tmp.file("test.txt", b"sample");
    let menu = shell_menu(&[file]).unwrap();
    unsafe {
        let handle = CreatePopupMenu().unwrap();
        let count = menu.QueryContextMenu(handle, 0, 1, 0x7fff, CMF_ITEMMENU);
        count.ok().unwrap();
        for index in 0..(count.0 as usize & 0xffff) {
            let mut field = [0; 512];
            if menu
                .GetCommandString(
                    index,
                    GCS_VERBA,
                    None,
                    windows::core::PSTR(field.as_mut_ptr()),
                    field.len() as u32,
                )
                .is_ok()
            {
                eprintln!(
                    "{index}: {}",
                    String::from_utf8_lossy(&field).trim_end_matches('\0')
                );
            }
        }
        DestroyMenu(handle).unwrap();
    }
}
use std::fs;

pub(super) struct Scratch(pub PathBuf);

impl Scratch {
    pub(super) fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cw-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    pub(super) fn file(&self, name: &str, body: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, body).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn renderer_keeps_relative_selection_and_rejects_unconfirmed_mutation() {
    let tmp = Scratch::new();
    let path = tmp.file("a.txt", b"input");
    let ctx = egui::Context::default();
    start(&ctx, "smart.relative", std::slice::from_ref(&path)).unwrap();
    let _ = ctx.run_ui(Default::default(), |ui| dialogs(ui.ctx()));
    let key = key(&ctx);
    let dialog = ctx.data(|d| d.get_temp::<Option<Dialog>>(key).unwrap().unwrap());
    assert!(matches!(dialog.panel, Panel::Relative(_, base) if Path::new(&base) == tmp.0));
    let plan = files::Plan::prepare("smart.duplicate", vec![path]).unwrap();
    ctx.data_mut(|d| {
        d.insert_temp(
            key,
            Some(Dialog {
                title: "Duplicate…",
                panel: Panel::Confirm(plan),
            }),
        )
    });
    let _ = ctx.run_ui(Default::default(), |ui| dialogs(ui.ctx()));
    assert_eq!(tmp.0.read_dir().unwrap().count(), 1);
}

#[test]
fn clipboard_escapes_paths_and_preserves_relative_subdirectories() {
    let tmp = Scratch::new();
    let path = tmp.0.join("docs").join("Bill's [notes] #1.txt");
    let paths = &[path];
    let md = read::clipboard("smart.markdown", paths).unwrap();
    assert!(md.contains(r"\[notes\]") && md.contains("%20%231.txt>)"));
    let shell = read::clipboard("smart.shell", paths).unwrap();
    #[cfg(windows)]
    assert!(shell.contains("Bill''s"));
    #[cfg(unix)]
    assert!(shell.contains("Bill'\\''s"));
    assert_eq!(
        Path::new(&read::relative(paths, &tmp.0).unwrap()),
        Path::new("docs").join("Bill's [notes] #1.txt")
    );
    assert!(read::relative(paths, Path::new("relative")).is_err());
}

#[test]
fn preview_and_comparison_cover_binary_truncation_and_chunk_boundaries() {
    let tmp = Scratch::new();
    let mut bytes = vec![b'a'; 65537];
    let a = tmp.file("a.bin", &bytes);
    let b = tmp.file("b.bin", &bytes);
    assert!(read::compare(&a, &b).unwrap().contains("Identical"));
    assert!(read::preview(&a).unwrap().contains("First 32 KiB"));
    bytes[65536] = b'b';
    fs::write(&b, &bytes).unwrap();
    assert!(read::compare(&a, &b).unwrap().contains("65536"));
    fs::write(&b, b"a").unwrap();
    assert!(read::compare(&a, &b).unwrap().contains("end of file"));
    fs::write(&a, b"\0\xff").unwrap();
    assert!(read::preview(&a).unwrap().contains("Binary preview"));
    assert!(read::preview(&tmp.0).is_err());
}

#[test]
fn rejects_empty_or_ambiguous_dispatch() {
    let ctx = egui::Context::default();
    assert!(start(&ctx, "smart.preview", &[]).is_err());
    assert!(start(&ctx, "smart.compare", &[PathBuf::from("a")]).is_err());
    assert!(start(&ctx, "unknown", &[std::env::temp_dir()]).is_err());
    assert!(commands(&[]).iter().all(|c| !c.enabled));
}
