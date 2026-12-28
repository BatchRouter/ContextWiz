//! Configurable context menus. Hosts provide commands on each invocation, with
//! stable IDs and current availability. Profiles customize their presentation.
//! Rendering only returns an ID. The host decides whether to dispatch it.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

mod keys;
mod rows;
mod store;
#[cfg(test)]
mod tests;
mod view;

pub use view::{preview, show};

/// A command registered by the host for the current selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
    pub advanced: bool,
}

/// Keep less common operations one level down until the user chooses
/// where to put them. An explicitly empty group always means the root.
fn initial_group(id: &str) -> &'static str {
    match id {
        "smart.preview" | "smart.compare" | "smart.folder" => "",
        _ if id.starts_with("smart.") => "File tools",
        _ if id.starts_with("wiz.") => "Wiz apps",
        _ => "",
    }
}

impl Command {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: String::new(),
            enabled: true,
            advanced: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Host,
    Light,
    Dark,
    HighContrast,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Any,
    File,
    Folder,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub kind: Kind,
    /// Comma-separated extensions, with or without a leading dot.
    pub extensions: String,
    pub min_count: usize,
    /// Zero means no upper bound.
    pub max_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomAction {
    pub executable: String,
    /// Each element is a distinct argument. Supports {path}, {paths} and {dir}.
    pub args: Vec<String>,
    /// Cleared on import and export.
    pub trusted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    /// Empty labels, icons and shortcuts inherit the command defaults.
    pub label: String,
    /// An icon key from the built-in set, such as "Open" or "Copy".
    pub icon: String,
    pub shortcut: String,
    pub group: String,
    pub visible: bool,
    pub favorite: bool,
    pub advanced: bool,
    pub rule: Rule,
    pub custom: Option<CustomAction>,
}

impl Item {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: String::new(),
            shortcut: String::new(),
            group: String::new(),
            visible: true,
            favorite: false,
            advanced: false,
            rule: Rule::default(),
            custom: None,
        }
    }
}

impl Default for Item {
    fn default() -> Self {
        Self::new("", "")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub density: Density,
    pub theme: Theme,
    pub show_icons: bool,
    pub show_recent: bool,
    pub show_advanced: bool,
    pub items: Vec<Item>,
    /// Most recently used IDs first. No command arguments or selected paths.
    pub recent: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            density: Density::default(),
            theme: Theme::default(),
            show_icons: true,
            show_recent: true,
            show_advanced: false,
            items: Vec::new(),
            recent: Vec::new(),
        }
    }
}

impl Profile {
    /// Append missing catalog entries while preserving user edits and ordering.
    pub fn sync(&mut self, commands: &[Command]) {
        let mut ids: HashSet<_> = self.items.iter().map(|item| item.id.clone()).collect();
        for cmd in commands {
            if ids.insert(cmd.id.clone()) {
                let mut item = Item::new(&cmd.id, &cmd.label);
                item.shortcut.clone_from(&cmd.shortcut);
                item.advanced = cmd.advanced;
                item.group = initial_group(&cmd.id).into();
                self.items.push(item);
            } else if let Some(item) = self
                .items
                .iter_mut()
                .find(|item| item.id == cmd.id && item.label.is_empty())
            {
                item.label.clone_from(&cmd.label);
            }
        }
    }

    pub fn record(&mut self, id: &str) {
        if self.show_recent && valid_id(id) {
            self.recent.retain(|other| other != id);
            self.recent.insert(0, id.to_owned());
            self.recent.truncate(5);
        }
    }

    /// Call only after explicit user activation. A recognized but disabled
    /// action returns an error so it cannot fall through to a host handler.
    pub fn run_custom(&self, id: &str, paths: &[PathBuf]) -> Option<Result<(), String>> {
        let item = self.items.iter().find(|item| item.id == id)?;
        let action = item.custom.as_ref()?;
        if !id.starts_with("custom.")
            || !action.trusted
            || !item.visible
            || !item.rule.matches(paths)
        {
            return Some(Err(
                "This custom action is disabled for this selection.".into()
            ));
        }
        Some(crate::tools::custom(
            Path::new(&action.executable),
            &action.args,
            paths,
        ))
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:".contains(c))
}

/// The per-user store shared by the editor and hosts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub active: usize,
    pub profiles: Vec<Profile>,
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            active: 0,
            profiles: vec![Profile::default()],
        }
    }
}

impl Profiles {
    pub fn current(&self) -> &Profile {
        self.profiles.get(self.active).unwrap_or_else(|| {
            static DEFAULT: std::sync::LazyLock<Profile> =
                std::sync::LazyLock::new(Profile::default);
            &DEFAULT
        })
    }

    pub fn current_mut(&mut self) -> &mut Profile {
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        if self.active >= self.profiles.len() {
            self.active = 0;
        }
        &mut self.profiles[self.active]
    }
}

impl Rule {
    /// All selected paths must match. A restricted rule excludes an empty
    /// selection, even when no minimum count has been set.
    pub fn matches(&self, paths: &[PathBuf]) -> bool {
        self.applies(paths, || selection_kind(paths))
    }

    fn applies(&self, paths: &[PathBuf], kind: impl FnOnce() -> Kind) -> bool {
        if paths.len() < self.min_count || self.max_count != 0 && paths.len() > self.max_count {
            return false;
        }
        let restricted = !self.extensions.trim().is_empty();
        if self.kind == Kind::Any && !restricted {
            return true;
        }
        if paths.is_empty() {
            return false;
        }
        let actual = kind();
        if self.kind != Kind::Any && actual != self.kind {
            return false;
        }
        !restricted
            || actual == Kind::File
                && paths.iter().all(|path| {
                    path.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            self.extensions.split(',').any(|allowed| {
                                !ext.is_empty()
                                    && ext.eq_ignore_ascii_case(
                                        allowed.trim().trim_start_matches('.'),
                                    )
                            })
                        })
                })
    }
}

fn selection_kind(paths: &[PathBuf]) -> Kind {
    let mut kind = Kind::Any;
    for path in paths {
        let Ok(meta) = path.metadata() else {
            return Kind::Any;
        };
        let next = if meta.is_file() {
            Kind::File
        } else if meta.is_dir() {
            Kind::Folder
        } else {
            return Kind::Any;
        };
        if kind != Kind::Any && kind != next {
            return Kind::Any;
        }
        kind = next;
    }
    kind
}
