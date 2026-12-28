//! Installed desktop handlers and KDE service menus. Discovery runs only while
//! the submenu is requested, off the UI thread, with short-lived reuse.
mod desktop;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use desktop::Entry;

#[derive(Clone)]
struct Action {
    label: String,
    icon: Option<PathBuf>,
    program: OsString,
    args: Vec<OsString>,
}

impl Action {
    fn launch(&self) -> Result<(), String> {
        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Couldn’t start {} ({error}).", self.label))?;
        let _ = thread::Builder::new()
            .name("contextwiz-wait".into())
            .spawn(move || {
                let _ = child.wait();
            });
        Ok(())
    }
}

#[derive(Default)]
struct Options {
    apps: Vec<Action>,
    services: Vec<Action>,
}

pub fn native_menu(
    ui: &mut egui::Ui,
    paths: &[PathBuf],
    _owner: isize,
) -> Option<Result<(), String>> {
    if paths.is_empty() || paths.iter().any(|path| !path.is_absolute()) {
        return None;
    }
    let mut outcome = None;
    crate::submenu(ui, "More actions", |ui| {
        let Some(options) = crate::native_icons::installed(ui, paths, |selection| {
            discover(selection, &data_dirs())
        }) else {
            return;
        };
        if options.apps.is_empty() && options.services.is_empty() {
            ui.weak("No other actions for this selection.");
            return;
        }
        ui.set_max_width(320.0);
        egui::ScrollArea::vertical()
            .max_height(380.0)
            .show(ui, |ui| {
                for (heading, actions) in [
                    ("Open with", &options.apps),
                    ("Services", &options.services),
                ] {
                    if actions.is_empty() {
                        continue;
                    }
                    ui.weak(heading);
                    for action in actions {
                        let icon = action
                            .icon
                            .as_deref()
                            .and_then(|path| crate::native_icons::visible_icon(ui, path));
                        if crate::icon_item(ui, &action.label, icon.as_ref(), true) {
                            outcome = Some(action.launch());
                            return;
                        }
                    }
                }
            });
    });
    outcome
}

pub(super) fn data_dirs() -> Vec<PathBuf> {
    let home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    let dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter()
        .chain(env::split_paths(&dirs))
        .filter(|p| p.is_absolute())
        .collect()
}

// Drain stdout while the child runs. A broken GIO backend cannot consume
// the whole worker pool indefinitely or allocate unlimited output.
fn output(command: &mut Command, deadline: Instant) -> Option<String> {
    use std::{
        io::Read,
        os::{fd::OwnedFd, unix::net::UnixStream},
    };
    if Instant::now() >= deadline {
        return None;
    }
    let (mut reader, writer) = UnixStream::pair().ok()?;
    let mut child = command
        .stdout(Stdio::from(OwnedFd::from(writer)))
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .ok()?;
    // Drop the parent's copy so EOF arrives when the child closes stdout.
    command.stdout(Stdio::null());
    let mut read = || {
        let mut bytes = Vec::new();
        let mut buf = [0; 8192];
        loop {
            let remaining = deadline.checked_duration_since(Instant::now())?;
            reader.set_read_timeout(Some(remaining)).ok()?;
            let n = reader.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            if bytes.len() + n > 1024 * 1024 {
                return None;
            }
            bytes.extend_from_slice(&buf[..n]);
        }
        loop {
            if let Some(status) = child.try_wait().ok()? {
                return status
                    .success()
                    .then(|| String::from_utf8_lossy(&bytes).into_owned());
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(2));
        }
    };
    let result = read();
    if result.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn gio(args: &[&str], paths: &[PathBuf], deadline: Instant) -> Option<String> {
    output(
        Command::new("gio")
            .args(args)
            .args(paths)
            .env("LC_ALL", "C.UTF-8"),
        deadline,
    )
}

fn content_types(paths: &[PathBuf], deadline: Instant) -> Option<BTreeSet<String>> {
    let mut types = BTreeSet::new();
    for chunk in paths.chunks(64) {
        let output = gio(
            &["info", "-a", "standard::content-type", "--"],
            chunk,
            deadline,
        )?;
        let entries = output
            .lines()
            .filter_map(|line| line.strip_prefix("  standard::content-type: "))
            .collect::<Vec<_>>();
        if entries.len() != chunk.len() {
            return None;
        }
        types.extend(entries.into_iter().map(str::to_owned));
    }
    Some(types)
}

fn handlers(mime: &str, deadline: Instant) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    if let Some(output) = gio(&["mime", mime], &[], deadline) {
        for line in output.lines() {
            let id = line.rsplit_once(": ").map_or(line, |(_, id)| id).trim();
            if id.ends_with(".desktop") && !id.contains('/') {
                ids.insert(id.to_owned());
            }
        }
    }
    ids
}

fn discover(paths: &[PathBuf], dirs: &[PathBuf]) -> Result<Options, String> {
    let mut options = Options::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    let types = content_types(paths, deadline);
    if let Some(types) = &types {
        // Only offer applications registered to open every type in the selection.
        let common = types
            .iter()
            .map(|mime| handlers(mime, deadline))
            .reduce(|mut common, next| {
                common.retain(|id| next.contains(id));
                common
            })
            .unwrap_or_default();
        for id in common {
            let Some(file) = dirs
                .iter()
                .map(|d| d.join("applications").join(&id))
                .find(|p| p.is_file())
            else {
                continue;
            };
            let Some(entry) = Entry::read(&file) else {
                continue;
            };
            if let Some((label, icon)) = entry.application() {
                let mut args = vec![OsString::from("launch"), file.into_os_string()];
                args.extend(paths.iter().map(|p| p.as_os_str().to_owned()));
                options.apps.push(Action {
                    label,
                    icon: icon.or_else(|| id.strip_suffix(".desktop").map(PathBuf::from)),
                    program: "gio".into(),
                    args,
                });
            }
        }
    }
    let mut installed = BTreeMap::new();
    for dir in dirs {
        for relative in ["kio/servicemenus", "kservices5/ServiceMenus"] {
            let Ok(entries) = fs::read_dir(dir.join(relative)) else {
                continue;
            };
            for entry in entries.flatten() {
                let file = entry.path();
                if file.extension().is_some_and(|s| s == "desktop") {
                    installed.entry(entry.file_name()).or_insert(file);
                }
            }
        }
    }
    for file in installed.into_values() {
        if let Some(entry) = Entry::read(&file) {
            options
                .services
                .extend(entry.services(&file, paths, types.as_ref()));
        }
    }
    if types.is_none() && options.services.is_empty() {
        return Err(
            "Couldn’t read file types. Check that GIO is installed and the items are available."
                .into(),
        );
    }
    for actions in [&mut options.apps, &mut options.services] {
        actions.sort_by_cached_key(|a| a.label.to_lowercase());
    }
    Ok(options)
}
