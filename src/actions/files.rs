use std::{
    collections::HashSet,
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Duplicate,
    Rename,
    Symlink,
    Hardlink,
}

#[derive(Clone)]
pub(super) struct Plan {
    op: Operation,
    sources: Vec<PathBuf>,
    snapshots: Vec<Snapshot>,
    destinations: Vec<PathBuf>,
    names: Vec<(String, String)>,
    input: String,
}

pub(super) struct Changes {
    op: Operation,
    pairs: Vec<(PathBuf, PathBuf)>,
    snapshots: Vec<Snapshot>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Snapshot {
    kind: fs::FileType,
    size: u64,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64),
}

impl From<&Metadata> for Snapshot {
    fn from(info: &Metadata) -> Self {
        Self {
            kind: info.file_type(),
            size: info.len(),
            modified: info.modified().ok(),
            created: info.created().ok(),
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (info.dev(), info.ino())
            },
        }
    }
}

fn inspect(path: &Path) -> Result<Metadata, String> {
    let info = path
        .symlink_metadata()
        .map_err(|e| format!("{} · {e}", path.display()))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if info.file_attributes() & 0x400 != 0 {
            return Err(format!(
                "Cannot process a reparse point. {}",
                path.display()
            ));
        }
    }
    if !info.is_dir() && !info.is_file() {
        return Err(format!(
            "Select regular files or directories. {}",
            path.display()
        ));
    }
    Ok(info)
}

fn free(path: &Path) -> Result<bool, String> {
    match path.symlink_metadata() {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(true),
        Ok(_) => Ok(false),
        Err(err) => Err(format!("{} · {err}", path.display())),
    }
}

fn name_parts(path: &Path, directory: bool) -> Result<(&str, String), String> {
    let stem = if directory {
        path.file_name()
    } else {
        path.file_stem()
    };
    let stem = stem
        .and_then(|s| s.to_str())
        .ok_or("Select a named item with a Unicode name.")?;
    let suffix = if directory { None } else { path.extension() };
    let suffix = match suffix {
        None => String::new(),
        Some(ext) => format!(".{}", ext.to_str().ok_or("The extension is not Unicode.")?),
    };
    Ok((stem, suffix))
}

fn suggested(path: &Path, directory: bool, label: &str) -> Result<PathBuf, String> {
    let (name, suffix) = name_parts(path, directory)?;
    for n in 1..=10000 {
        let number = if n == 1 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let next = path.with_file_name(format!("{name} - {label}{number}{suffix}"));
        if free(&next)? {
            return Ok(next);
        }
    }
    Err("Could not find an available name.".into())
}

fn valid_name(name: &str) -> bool {
    if name.trim().is_empty()
        || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|s| {
            matches!(
                s,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

impl Plan {
    pub(super) fn prepare(id: &str, sources: Vec<PathBuf>) -> Result<Self, String> {
        let op = match id {
            "smart.duplicate" => Operation::Duplicate,
            "smart.rename" => Operation::Rename,
            "smart.symlink" => Operation::Symlink,
            "smart.hardlink" => Operation::Hardlink,
            _ => return Err("Unknown file operation.".into()),
        };
        let mut destinations = vec![];
        let mut snapshots = vec![];
        let mut names = vec![];
        let mut input = String::new();
        let unique: HashSet<_> = sources.iter().map(PathBuf::as_path).collect();
        if unique.len() != sources.len()
            || sources
                .iter()
                .any(|p| p.ancestors().skip(1).any(|a| unique.contains(a)))
        {
            return Err("Remove duplicate items and nested selections.".into());
        }
        for source in &sources {
            let info = inspect(source)?;
            snapshots.push(Snapshot::from(&info));
            let folder = info.is_dir();
            match op {
                Operation::Rename => {
                    // Store the extension separately so a directory like foo.bar
                    // keeps its entire name when the template is expanded.
                    let (name, ext) = name_parts(source, folder)?;
                    names.push((name.to_owned(), ext));
                    input = "{name} - {n}".into();
                }
                Operation::Duplicate => destinations.push(suggested(source, folder, "Copy")?),
                Operation::Hardlink | Operation::Symlink => {
                    if folder && op == Operation::Hardlink {
                        return Err("Hard links require a regular file.".into());
                    }
                    input = suggested(source, folder, "Link")?
                        .into_os_string()
                        .into_string()
                        .map_err(|_| "The destination path is not Unicode.")?;
                }
            }
        }
        Ok(Self {
            op,
            sources,
            snapshots,
            destinations,
            names,
            input,
        })
    }

    fn changes(&self) -> Result<Changes, String> {
        let mut seen = HashSet::new();
        let mut pairs = Vec::new();
        for (i, source) in self.sources.iter().enumerate() {
            let dest = match self.op {
                Operation::Rename => {
                    let (stem, ext) = &self.names[i];
                    let name = self
                        .input
                        .replace("{n}", &(i + 1).to_string())
                        .replace("{name}", stem);
                    if !valid_name(&name) {
                        return Err(
                            "Use a valid name without separators or reserved characters.".into(),
                        );
                    }
                    source.with_file_name(format!("{name}{ext}"))
                }
                Operation::Duplicate => self.destinations[i].clone(),
                Operation::Symlink | Operation::Hardlink => PathBuf::from(&self.input),
            };
            if !dest.is_absolute()
                || !dest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(valid_name)
                || dest
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                || self.input.contains('\0')
            {
                return Err("Enter a valid absolute destination path.".into());
            }
            if &dest == source || !seen.insert(dest.to_string_lossy().to_lowercase()) {
                return Err("Each item needs a distinct new name.".into());
            }
            pairs.push((source.clone(), dest));
        }
        Ok(Changes {
            op: self.op,
            pairs,
            snapshots: self.snapshots.clone(),
        })
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui) -> Option<Changes> {
        let label = match self.op {
            Operation::Duplicate => "Duplicate",
            Operation::Rename => {
                ui.label("Use {name} for the original stem and {n} for numbering. File extensions are kept.");
                ui.text_edit_singleline(&mut self.input);
                "Rename"
            }
            Operation::Hardlink | Operation::Symlink => {
                if self.op == Operation::Hardlink {
                    ui.label("Both names will refer to the same file. Changes through either name affect both.");
                }
                ui.label("New link path");
                ui.add(egui::TextEdit::singleline(&mut self.input).desired_width(f32::INFINITY));
                "Create link"
            }
        };
        let changes = match self.changes() {
            Ok(changes) => changes,
            Err(message) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
                return None;
            }
        };
        for (source, dest) in &changes.pairs {
            ui.separator();
            ui.weak(source.display().to_string());
            ui.monospace(format!("→ {}", dest.display()));
        }
        ui.separator();
        ui.label("Existing items will never be replaced.");
        ui.button(label).clicked().then_some(changes)
    }
}

impl Changes {
    pub(super) fn apply(self) -> Result<String, String> {
        // Check the entire batch before starting. The actual operations also
        // reject collisions atomically, even if a file appears after this pass.
        for ((source, dest), snapshot) in self.pairs.iter().zip(&self.snapshots) {
            if &Snapshot::from(&inspect(source)?) != snapshot {
                return Err(format!(
                    "{} changed after preview. Review the selection again.",
                    source.display()
                ));
            }
            if !free(dest)? {
                return Err(format!("Already exists. {}", dest.display()));
            }
        }
        for (done, (source, dest)) in self.pairs.iter().enumerate() {
            let result = match self.op {
                Operation::Rename => rename(source, dest),
                Operation::Hardlink => fs::hard_link(source, dest),
                Operation::Symlink => symlink(source, dest),
                Operation::Duplicate => duplicate(source, dest),
            };
            if let Err(e) = result {
                let note = if self.op == Operation::Duplicate {
                    " An incomplete copy may remain."
                } else {
                    ""
                };
                return Err(format!(
                    "{done} completed. Stopped at {} → {}. {e}{note}",
                    source.display(),
                    dest.display()
                ));
            }
        }
        Ok(format!(
            "Completed {} item(s).\n{}",
            self.pairs.len(),
            self.pairs
                .iter()
                .map(|(_, p)| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }
}

fn duplicate(source: &Path, dest: &Path) -> io::Result<()> {
    let mut pending = vec![(source.to_path_buf(), dest.to_path_buf())];
    while let Some((source, dest)) = pending.pop() {
        let info = inspect(&source).map_err(io::Error::other)?;
        if info.is_dir() {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
                builder.mode(0o700 | (info.permissions().mode() & 0o077));
            }
            builder.recursive(false).create(&dest)?;
            for item in source.read_dir()? {
                let item = item?;
                pending.push((item.path(), dest.join(item.file_name())));
            }
        } else {
            let mut input = File::open(source)?;
            let mut options = File::options();
            #[cfg(unix)]
            {
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                options.mode(info.permissions().mode() & 0o777);
            }
            let mut output = options.create_new(true).write(true).open(dest)?;
            io::copy(&mut input, &mut output)?;
            #[cfg(windows)]
            output.set_permissions(info.permissions())?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn symlink(source: &Path, dest: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let result = if source.is_dir() {
        symlink_dir(source, dest)
    } else {
        symlink_file(source, dest)
    };
    result.map_err(|e| {
        if e.raw_os_error() == Some(1314) {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "Windows requires Developer Mode or permission to create symbolic links. {e}"
                ),
            )
        } else {
            e
        }
    })
}
#[cfg(unix)]
use std::os::unix::fs::symlink;

#[cfg(windows)]
fn rename(source: &Path, dest: &Path) -> io::Result<()> {
    use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};
    let (from, to) = (
        HSTRING::from(source.as_os_str()),
        HSTRING::from(dest.as_os_str()),
    );
    // MoveFileW, unlike std::fs::rename, never requests REPLACE_EXISTING.
    unsafe { MoveFileW(&from, &to) }.map_err(io::Error::other)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename(source: &Path, dest: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(source.as_os_str().as_bytes())?;
    let to = CString::new(dest.as_os_str().as_bytes())?;
    // Both strings remain live through the call. A filesystem that cannot
    // guarantee no replacement fails closed without a rename fallback.
    #[cfg(target_os = "linux")]
    let status = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(target_os = "macos")]
    let status = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn rename(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::other("Atomic no-replace rename unavailable."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Scratch;

    #[test]
    fn duplicate_uses_available_name_and_preserves_directory_structure() {
        let tmp = Scratch::new();
        let src = tmp.file("a.txt", b"first");
        let old = tmp.file("a - Copy.txt", b"untouched");
        let folder = tmp.0.join("folder.v1");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("document"), b"nested").unwrap();
        let changes = Plan::prepare("smart.duplicate", vec![src, folder])
            .unwrap()
            .changes()
            .unwrap();
        let next = tmp.0.join("a - Copy (2).txt");
        assert_eq!(changes.pairs[0].1, next);
        assert!(!next.exists());
        changes.apply().unwrap();
        assert_eq!(fs::read(next).unwrap(), b"first");
        assert_eq!(fs::read(old).unwrap(), b"untouched");
        assert_eq!(
            fs::read(tmp.0.join("folder.v1 - Copy/document")).unwrap(),
            b"nested"
        );
    }

    #[test]
    fn rename_preview_preflights_every_destination_and_handles_races() {
        let tmp = Scratch::new();
        let a = tmp.file("a.txt", b"one");
        let b = tmp.file("b.txt", b"two");
        let mut plan = Plan::prepare("smart.rename", vec![a.clone(), b.clone()]).unwrap();
        for invalid in [
            "same", "../path", "NUL", "a\\b", " ", "LPT1", "a:", "{name}",
        ] {
            plan.input = invalid.to_owned();
            assert!(plan.changes().is_err(), "{invalid}");
        }
        plan.input = "item {n}".to_owned();
        let changes = plan.changes().unwrap();
        assert_eq!(changes.pairs[0].1, tmp.0.join("item 1.txt"));
        let old = tmp.file("item 2.txt", b"untouched");
        assert!(changes.apply().is_err());
        assert!(rename(&a, &old).is_err());
        assert!(duplicate(&a, &old).is_err());
        assert_eq!(fs::read(old).unwrap(), b"untouched");
        assert!(a.exists() && b.exists());
        plan.input = "file {n}".to_owned();
        plan.changes().unwrap().apply().unwrap();
        assert!(!a.exists() && !b.exists());
        assert_eq!(fs::read(tmp.0.join("file 2.txt")).unwrap(), b"two");
    }

    #[test]
    fn hardlink_shares_contents_and_rejects_directory_or_collision() {
        let tmp = Scratch::new();
        let a = tmp.file("a", b"initial");
        let plan = Plan::prepare("smart.hardlink", vec![a.clone()]).unwrap();
        plan.changes().unwrap().apply().unwrap();
        fs::write(tmp.0.join("a - Link"), b"changed").unwrap();
        assert_eq!(fs::read(a).unwrap(), b"changed");
        assert!(plan.changes().unwrap().apply().is_err());
        assert!(Plan::prepare("smart.hardlink", vec![tmp.0.clone()]).is_err());
    }

    #[test]
    fn changed_input_stops_whole_batch_before_any_write() {
        let tmp = Scratch::new();
        let a = tmp.file("a", b"first");
        let b = tmp.file("b", b"initial");
        let changes = Plan::prepare("smart.rename", vec![a.clone(), b.clone()])
            .unwrap()
            .changes()
            .unwrap();
        fs::write(&b, b"new contents").unwrap();
        assert!(
            changes
                .apply()
                .unwrap_err()
                .contains("changed after preview")
        );
        assert!(a.exists() && b.exists());
    }

    #[test]
    fn symlink_points_to_source_and_duplicate_rejects_link_traversal() {
        let tmp = Scratch::new();
        let a = tmp.file("a", b"initial");
        let changes = Plan::prepare("smart.symlink", vec![a.clone()])
            .unwrap()
            .changes()
            .unwrap();
        let result = changes.apply();
        #[cfg(windows)]
        if result.as_ref().is_err_and(|e| e.contains("os error 1314")) {
            assert!(!tmp.0.join("a - Link").exists());
            assert_eq!(fs::read(&a).unwrap(), b"initial");
            eprintln!("Windows Developer Mode or symlink privilege unavailable.");
            return;
        }
        result.unwrap();
        let link = tmp.0.join("a - Link");
        assert_eq!(fs::read_link(&link).unwrap(), a);
        assert!(Plan::prepare("smart.duplicate", vec![link]).is_err());
    }
}
