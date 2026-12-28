//! Context-aware launchers for installed Wiz applications and user-defined programs.
//! See `docs/integrations.md` for the supported desktop launch contracts.

use crate::engine::Command;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
    sync::Arc,
    time::Duration,
};

mod hash;
mod provider;

pub use hash::hash_results;
pub use provider::Provider;

struct Tool {
    id: &'static str,
    label: &'static str,
    app: &'static str,
    binary: &'static str,
}

const fn tool(
    id: &'static str,
    label: &'static str,
    app: &'static str,
    binary: &'static str,
) -> Tool {
    Tool {
        id,
        label,
        app,
        binary,
    }
}

const TOOLS: &[Tool] = &[
    tool("wiz.space", "Analyze with SpaceWiz", "SpaceWiz", "spacewiz"),
    tool(
        "wiz.search",
        "Find similar names with SearchWiz",
        "SearchWiz",
        "searchwiz",
    ),
    tool(
        "wiz.copy",
        "Advanced copy or move in CopyWiz…",
        "CopyWiz",
        "copywiz-desktop",
    ),
    tool(
        "wiz.compress",
        "Compress with ZipWiz…",
        "ZipWiz",
        "zipwiz-desktop",
    ),
    tool(
        "wiz.extract",
        "Extract with ZipWiz…",
        "ZipWiz",
        "zipwiz-desktop",
    ),
    tool(
        "wiz.hash",
        "Calculate hashes with HashWiz",
        "HashWiz",
        "hashwiz",
    ),
    tool("wiz.grep", "Search inside with GrepWiz…", "GrepWiz", "gwz"),
    tool("wiz.term", "Open TermWiz here", "TermWiz", "termwiz"),
    tool("wiz.sort", "Organize with SortWiz…", "SortWiz", "sortwiz"),
    tool(
        "wiz.note",
        "Open Markdown folder in NoteWiz",
        "NoteWiz",
        "notewiz",
    ),
    tool("wiz.exe", "Review installer in ExeWiz…", "ExeWiz", "ExeWiz"),
];

/// All built-in integrations, including absent apps, for editing profiles.
pub fn catalog() -> Vec<Command> {
    TOOLS.iter().map(|t| Command::new(t.id, t.label)).collect()
}

fn valid_selection(paths: &[PathBuf]) -> bool {
    (1..=256).contains(&paths.len())
        && paths.iter().all(|p| p.is_absolute())
        && paths.iter().map(|p| p.as_os_str().len()).sum::<usize>() <= 64 * 1024
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

struct Selection<'a> {
    paths: &'a [PathBuf],
    files_only: bool,
}

impl<'a> Selection<'a> {
    fn new(paths: &'a [PathBuf]) -> Option<Self> {
        if !valid_selection(paths) {
            return None;
        }
        let mut files_only = true;
        for path in paths {
            let metadata = path.metadata().ok()?;
            if !metadata.is_file() && !metadata.is_dir() {
                return None;
            }
            files_only &= metadata.is_file();
        }
        Some(Self { paths, files_only })
    }

    fn args(&self, id: &str) -> Option<Vec<OsString>> {
        let single = self.paths.len() == 1;
        let first = &self.paths[0];
        let folder = || {
            if self.files_only {
                first.parent()
            } else {
                Some(first.as_path())
            }
        };
        let all = || self.paths.iter().map(|p| p.as_os_str().to_owned());
        let archive = |p: &PathBuf| {
            has_extension(
                p,
                &[
                    "zip", "7z", "rar", "tar", "gz", "xz", "zst", "zwz", "tgz", "tbz", "tbz2",
                    "txz", "tzst", "bz2",
                ],
            )
        };
        Some(match id {
            "wiz.space" | "wiz.sort" if single && !self.files_only => vec![first.into()],
            "wiz.search" if single => {
                let name = first.file_stem()?.to_str()?;
                if name.trim().is_empty() {
                    return None;
                }
                vec!["--search".into(), name.into()]
            }
            // CopyWiz's --paste would act on the clipboard immediately.
            "wiz.copy" => vec![],
            "wiz.compress" => [OsString::from("--compress"), "--".into()]
                .into_iter()
                .chain(all())
                .collect(),
            "wiz.extract" if self.files_only && self.paths.iter().all(archive) => {
                [OsString::from("--extract"), "--".into()]
                    .into_iter()
                    .chain(all())
                    .collect()
            }
            "wiz.hash" if self.files_only => [OsString::from("--json"), "hash".into(), "--".into()]
                .into_iter()
                .chain(all())
                .collect(),
            "wiz.grep" => std::iter::once(OsString::from("desktop"))
                .chain(all())
                .collect(),
            "wiz.term" if single => vec![folder()?.to_str()?.into()],
            "wiz.note"
                if single && self.files_only && has_extension(first, &["md", "markdown"]) =>
            {
                vec![folder()?.into()]
            }
            // A bare package argument can execute it, even when already approved.
            "wiz.exe" if single && self.files_only && has_extension(first, &["ewz", "ewiz"]) => {
                vec!["--manage".into(), first.into()]
            }
            _ => return None,
        })
    }
}

fn candidates(tool: &Tool) -> Vec<(PathBuf, PathBuf)> {
    let mut result = vec![];
    #[cfg(windows)]
    {
        let relative = Path::new(tool.app).join(format!("{}.exe", tool.binary));
        for key in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(value) = std::env::var_os(key) {
                let mut root = PathBuf::from(value);
                if key == "LOCALAPPDATA" {
                    root.push("Programs");
                }
                result.push((root, relative.clone()));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let home = std::env::home_dir();
        #[cfg(target_os = "macos")]
        {
            let apps = PathBuf::from("/Applications");
            let roots = home
                .as_ref()
                .map(|p| p.join("Applications"))
                .into_iter()
                .chain([apps]);
            for root in roots {
                let bin = PathBuf::from(format!("{}.app/Contents/MacOS", tool.app));
                result.push((root.clone(), bin.join(tool.binary)));
                if tool.binary.eq_ignore_ascii_case(tool.app) {
                    result.push((root, bin.join(tool.app)));
                }
            }
        }
        if let Some(home) = home {
            result.push((home.join(".local/bin"), tool.binary.into()));
        }
        for root in ["/usr/local/bin", "/usr/bin", "/opt/homebrew/bin"] {
            result.push((PathBuf::from(root), tool.binary.into()));
        }
        result.push((PathBuf::from("/opt"), Path::new(tool.app).join(tool.binary)));
    }
    result
}

fn checked_binary(root: &Path, relative: &Path) -> Option<PathBuf> {
    if !root.is_absolute() {
        return None;
    }
    let file = root.join(relative);
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    // Reject redirects out of the selected install tree, including junctions.
    let actual = file.canonicalize().ok()?;
    actual
        .starts_with(root.canonicalize().ok()?)
        .then_some(file)
}

fn installed(tool: &Tool) -> Option<PathBuf> {
    candidates(tool)
        .into_iter()
        .find_map(|(root, relative)| checked_binary(&root, &relative))
}

#[derive(Clone, Default)]
struct Programs {
    checked: Option<std::time::Instant>,
    installed: Vec<(&'static str, PathBuf)>,
}

type Cache = Arc<std::sync::Mutex<Programs>>;

fn cache_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("contextwiz.programs", ctx.viewport_id()))
}

/// Never probe the filesystem while painting a row.
pub(crate) fn cached_program(ctx: &egui::Context, id: &str) -> Option<PathBuf> {
    let key = cache_id(ctx);
    let programs = ctx.data(|data| data.get_temp::<Cache>(key))?;
    let cache = programs.try_lock().ok()?;
    cache
        .installed
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, file)| file.clone())
}

/// Poll the installed apps for this selection. The first call schedules discovery.
/// Unavailable apps and incompatible selections are omitted from the menu.
pub fn commands(ctx: &egui::Context, paths: &[PathBuf]) -> Vec<Command> {
    let id = egui::Id::new(("contextwiz.tools", ctx.viewport_id()));
    let key = cache_id(ctx);
    let provider = ctx.data_mut(|data| {
        let cache = data
            .get_temp_mut_or_insert_with(key, Cache::default)
            .clone();
        data.get_temp_mut_or_insert_with(id, || {
            Arc::new(Provider::new(
                Duration::from_secs(2),
                move |paths, deadline| {
                    let Some(selection) = Selection::new(paths) else {
                        return Ok(vec![]);
                    };
                    let mut programs = cache.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    if programs
                        .checked
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
                    {
                        programs.installed.clear();
                        for tool in TOOLS {
                            if let Some(path) = installed(tool) {
                                programs.installed.push((tool.id, path));
                            }
                            if std::time::Instant::now() >= deadline {
                                return Ok(vec![]);
                            }
                        }
                        programs.checked = Some(std::time::Instant::now());
                        *cache.lock().unwrap_or_else(|e| e.into_inner()) = programs.clone();
                    }
                    Ok(TOOLS
                        .iter()
                        .filter(|t| {
                            selection.args(t.id).is_some()
                                && programs.installed.iter().any(|(key, _)| *key == t.id)
                        })
                        .map(|t| Command::new(t.id, t.label))
                        .collect())
                },
            ))
        })
        .clone()
    });
    provider.commands(ctx, paths)
}

/// Revalidate the selection and installation, then launch only the requested app.
/// Call on activation. Hosts using HashWiz must also draw [`hash_results`] each frame.
pub fn launch(id: &str, paths: &[PathBuf]) -> Result<(), String> {
    let tool = TOOLS
        .iter()
        .find(|t| t.id == id)
        .ok_or("Unknown Wiz action.")?;
    let args = Selection::new(paths)
        .and_then(|s| s.args(id))
        .ok_or("This action is unavailable for the current selection.")?;
    let program = installed(tool)
        .ok_or_else(|| format!("{} is unavailable. Check its installation.", tool.app))?;
    if id == "wiz.hash" {
        return hash::start(&program, args);
    }
    spawn(&program, args)
}

fn process(program: &Path, args: Vec<OsString>) -> Process {
    let mut command = Process::new(program);
    command.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW for CLI launchers
    }
    command
}

fn spawn(program: &Path, args: Vec<OsString>) -> Result<(), String> {
    if !program.is_absolute() || !program.is_file() {
        return Err("Choose an existing application by its absolute path.".into());
    }
    #[cfg(windows)]
    if !program
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err("Select an executable (.exe) file.".into());
    }
    let child = process(program, args)
        .spawn()
        .map_err(|error| format!("Cannot open {}: {error}", program.display()))?;
    #[cfg(unix)]
    std::thread::spawn(move || {
        let mut child = child;
        let _ = child.wait();
    });
    #[cfg(not(unix))]
    drop(child);
    Ok(())
}

fn expand(args: &[String], paths: &[PathBuf]) -> Result<Vec<OsString>, String> {
    if !valid_selection(paths) {
        return Err("Select 1–256 absolute filesystem paths within 64 KiB.".into());
    }
    let mut expanded = Vec::new();
    let mut size = 0;
    let mut add = |value: &std::ffi::OsStr| -> Result<(), String> {
        size += value.len() + 1;
        if size > 128 * 1024 || expanded.len() >= 1024 {
            return Err("Too many arguments for this custom action.".into());
        }
        expanded.push(value.to_owned());
        Ok(())
    };
    for arg in args {
        match arg.as_str() {
            "{path}" => add(paths[0].as_os_str())?,
            "{paths}" => {
                for path in paths {
                    add(path.as_os_str())?;
                }
            }
            "{dir}" => {
                let path = &paths[0];
                let dir = if path.is_dir() {
                    path
                } else {
                    path.parent().ok_or("Missing parent folder.")?
                };
                add(dir.as_os_str())?;
            }
            _ => add(arg.as_ref())?,
        }
    }
    Ok(expanded)
}

/// Launch an explicitly trusted program with literal, individually expanded argument tokens.
/// Callers must establish trust in both the program and argument list before calling.
pub fn custom(program: &Path, args: &[String], paths: &[PathBuf]) -> Result<(), String> {
    spawn(program, expand(args, paths)?)
}

#[cfg(test)]
mod tests;
