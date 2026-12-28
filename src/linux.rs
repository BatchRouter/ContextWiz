//! Installed desktop handlers and KDE service menus. Discovery runs only while
//! the submenu is requested, off the UI thread, and refreshes on its next open.
mod desktop;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::thread;

use desktop::Entry;

#[derive(Clone)]
struct Action {
    label: String,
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

#[derive(Clone)]
struct Pending {
    paths: Vec<PathBuf>,
    frame: u64,
    result: Arc<OnceLock<Result<Options, String>>>,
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
        let id = ui.id().with("contextwiz-installed");
        let ctx = ui.ctx();
        let now = ctx.cumulative_frame_nr();
        let mut pending = ctx.data(|d| d.get_temp::<Pending>(id));
        if pending
            .as_ref()
            .is_none_or(|job| job.paths != paths || now > job.frame + 1)
        {
            let paths = paths.to_vec();
            let result = Arc::new(OnceLock::new());
            pending = Some(Pending {
                paths: paths.clone(),
                frame: now,
                result: result.clone(),
            });
            let repaint = ctx.clone();
            let worker = thread::Builder::new()
                .name("contextwiz-actions".into())
                .spawn(move || {
                    let _ = result.set(discover(&paths, &data_dirs()));
                    repaint.request_repaint();
                });
            if worker.is_err() {
                ui.weak("Couldn’t check installed actions.");
                return;
            }
        }
        let Some(mut pending) = pending else { return };
        pending.frame = now;
        ctx.data_mut(|data| data.insert_temp(id, pending.clone()));
        let options = match pending.result.get() {
            None => {
                ui.weak("Checking installed actions…");
                return;
            }
            Some(Err(message)) => {
                ui.weak(message);
                return;
            }
            Some(Ok(options)) => options,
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
                        if crate::item(ui, &action.label, "", true) {
                            outcome = Some(action.launch());
                            return;
                        }
                    }
                }
            });
    });
    outcome
}

fn data_dirs() -> Vec<PathBuf> {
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

fn gio(args: &[&str], paths: &[PathBuf]) -> Option<String> {
    let out = Command::new("gio")
        .args(args)
        .args(paths)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn content_types(paths: &[PathBuf]) -> Option<BTreeSet<String>> {
    let mut types = BTreeSet::new();
    for chunk in paths.chunks(64) {
        let output = gio(&["info", "-a", "standard::content-type", "--"], chunk)?;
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

fn handlers(mime: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    if let Some(output) = gio(&["mime", mime], &[]) {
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
    let types = content_types(paths);
    if let Some(types) = &types {
        // Only offer applications registered to open every type in the selection.
        let common = types
            .iter()
            .map(|mime| handlers(mime))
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
            if let Some(label) = entry.application() {
                let mut args = vec![OsString::from("launch"), file.into_os_string()];
                args.extend(paths.iter().map(|p| p.as_os_str().to_owned()));
                options.apps.push(Action {
                    label,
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
