//! Parse service entries installed under XDG data directories. Never inspect a
//! selected .desktop file for actions, or interpolate a filename into a script.
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::Action;

type Group = BTreeMap<String, String>;

pub(super) struct Entry {
    groups: BTreeMap<String, Group>,
}

impl Entry {
    pub fn read(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > 1024 * 1024 {
            return None;
        }
        let raw = fs::read_to_string(path).ok()?;
        let mut groups = BTreeMap::new();
        let mut group: Option<&mut Group> = None;
        for line in raw.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                group = Some(groups.entry(name.to_owned()).or_default());
            } else if let Some(section) = &mut group
                && let Some((key, value)) = line.split_once('=')
            {
                section.insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
        Some(Self { groups })
    }

    fn header(&self) -> Option<&Group> {
        let main = self.groups.get("Desktop Entry")?;
        if flag(main, "Hidden") || flag(main, "NoDisplay") || !permitted(main) {
            return None;
        }
        Some(main)
    }

    pub fn application(&self) -> Option<(String, Option<PathBuf>)> {
        let main = self.header()?;
        if value(main, "Type") != "Application" {
            return None;
        }
        Some((name(main)?, icon(main)))
    }

    pub fn services(
        &self,
        file: &Path,
        paths: &[PathBuf],
        types: Option<&BTreeSet<String>>,
    ) -> Vec<Action> {
        let Some(main) = self.header() else {
            return vec![];
        };
        // User-installed KDE service menus require an explicit executable bit.
        let system = file.starts_with("/usr/share") || file.starts_with("/usr/local/share");
        if !system && !executable(file) {
            return vec![];
        }
        if !matches!(value(main, "Type"), "Service" | "Application")
            || !matches!(value(main, "X-KDE-Protocol"), "" | "file")
            || !matches!(value(main, "X-KDE-Protocols"), "" | "file" | "file;")
            || !valid_count(main, paths.len())
            || !accepts(main, paths, types)
        {
            return vec![];
        }
        let mut actions = Vec::new();
        for key in list(value(main, "Actions")) {
            let Some(group) = self.groups.get(&format!("Desktop Action {key}")) else {
                continue;
            };
            if !permitted(group) || flag(group, "Hidden") || flag(group, "NoDisplay") {
                continue;
            }
            let Some(mut label) = name(group) else {
                continue;
            };
            if let Some(submenu) = main.get("X-KDE-Submenu") {
                label = format!("{submenu} › {label}");
            }
            if let Some((program, args)) = expand(value(group, "Exec"), paths) {
                let artwork = icon(group)
                    .or_else(|| icon(main))
                    .or_else(|| Path::new(&program).file_name().map(PathBuf::from));
                actions.push(Action {
                    program,
                    args,
                    label,
                    icon: artwork,
                });
            }
        }
        actions
    }
}

fn icon(group: &Group) -> Option<PathBuf> {
    let name = group.get("Icon")?.replace("\\s", " ");
    let path = PathBuf::from(&name);
    // Desktop entries specify an absolute path or a theme icon name.
    (!name.contains(char::is_control)
        && (path.is_absolute() || path.file_name() == Some(path.as_os_str())))
    .then_some(path)
}

fn name(group: &Group) -> Option<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| env::var(key).ok())
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let locale = locale.split('.').next().unwrap_or_default();
    let language = locale.split('_').next().unwrap_or_default();
    let text = [
        format!("Name[{locale}]"),
        format!("Name[{language}]"),
        "Name".into(),
    ]
    .into_iter()
    .find_map(|key| group.get(&key))?;
    let text = text.replace("\\s", " ");
    (!text.trim().is_empty() && !text.contains(char::is_control)).then_some(text)
}

fn value<'a>(group: &'a Group, key: &str) -> &'a str {
    group.get(key).map_or("", String::as_str)
}

fn flag(group: &Group, key: &str) -> bool {
    value(group, key).eq_ignore_ascii_case("true")
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split([';', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|info| info.is_file() && info.mode() & 0o111 != 0)
}

fn installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_absolute() && executable(Path::new(program));
    }
    env::var_os("PATH").is_some_and(|paths| {
        env::split_paths(&paths).any(|p| p.is_absolute() && executable(&p.join(program)))
    })
}

fn permitted(group: &Group) -> bool {
    if [
        "X-KDE-ShowIfRunning",
        "X-KDE-ShowIfDBusCall",
        "X-KDE-AuthorizeAction",
        "X-KDE-Require",
    ]
    .iter()
    .any(|key| !value(group, key).is_empty())
    {
        return false;
    }
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let active = |s: &str| desktops.split(':').any(|name| s == name);
    let only = value(group, "OnlyShowIn");
    (only.is_empty() || list(only).any(active))
        && !list(value(group, "NotShowIn")).any(active)
        && group
            .get("TryExec")
            .is_none_or(|program| installed(program))
}

fn valid_count(main: &Group, count: usize) -> bool {
    let test = |key: &str, check: fn(usize, usize) -> bool| {
        main.get(key)
            .is_none_or(|text| text.parse().is_ok_and(|n| check(count, n)))
    };
    test("X-KDE-MinNumberOfUrls", |n, min| n >= min)
        && test("X-KDE-MaxNumberOfUrls", |n, max| n <= max)
        && test("X-KDE-NumberOfUrls", |n, exact| n == exact)
}

fn accepts(main: &Group, paths: &[PathBuf], types: Option<&BTreeSet<String>>) -> bool {
    let mut allowed = value(main, "MimeType");
    if allowed.is_empty() {
        allowed = value(main, "ServiceTypes");
    }
    let excluded = value(main, "X-KDE-ExcludeServiceTypes");
    let matches = |s: &str, mime: &str| match s {
        "all/all" | "*/*" => true,
        "all/allfiles" => mime != "inode/directory",
        _ => {
            s == mime
                || s.strip_suffix('*')
                    .is_some_and(|prefix| prefix.ends_with('/') && mime.starts_with(prefix))
        }
    };
    let eligible = |mime: &str| {
        list(allowed).any(|s| matches(s, mime)) && !list(excluded).any(|s| matches(s, mime))
    };
    if let Some(types) = types {
        types.iter().all(|mime| eligible(mime))
    } else {
        paths.iter().all(|path| {
            path.metadata().is_ok_and(|metadata| {
                if metadata.is_dir() {
                    eligible("inode/directory")
                } else {
                    // Without a content type only accept unrestricted file actions.
                    list(allowed).any(|s| matches!(s, "all/all" | "all/allfiles" | "*/*"))
                        && excluded.is_empty()
                }
            })
        })
    }
}

/// Parse the desktop entry's quoted words *before* inserting raw argument data.
fn words(line: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' => word.push(chars.next()?),
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    args.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if quoted {
        return None;
    }
    if !word.is_empty() {
        args.push(word);
    }
    Some(args)
}

fn uri(path: &Path) -> OsString {
    use std::fmt::Write;
    let mut url = "file://".to_owned();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url.into()
}

pub(super) fn expand(line: &str, paths: &[PathBuf]) -> Option<(OsString, Vec<OsString>)> {
    let mut words = words(line)?.into_iter();
    let program = words.next()?;
    if program.contains('%') || !installed(&program) {
        return None;
    }
    let mut args = Vec::new();
    let mut supplied = false;
    for word in words {
        match word.as_str() {
            "%f" | "%u" if paths.len() != 1 => return None,
            "%F" | "%f" => {
                args.extend(paths.iter().map(|p| p.as_os_str().to_owned()));
                supplied = true;
            }
            "%U" | "%u" => {
                args.extend(paths.iter().map(|p| uri(p)));
                supplied = true;
            }
            "-c" | "--command" | "--eval" | "-e" => return None,
            _ if word.replace("%%", "").contains('%') => return None,
            _ => args.push(word.replace("%%", "%").into()),
        }
    }
    supplied.then(|| (program.into(), args))
}
