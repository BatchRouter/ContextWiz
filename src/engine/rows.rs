use std::{cell::OnceCell, collections::HashMap};

use super::{Command, HashSet, Kind, PathBuf, Profile, selection_kind};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Section {
    Favorites,
    Recent(usize),
    Main,
}

#[derive(Clone, Copy)]
pub(super) struct Row<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub shortcut: &'a str,
    pub icon: &'a str,
    pub program: Option<&'a std::path::Path>,
    pub use_installed_icon: bool,
    pub group: &'a str,
    pub section: Section,
    pub enabled: bool,
}

impl<'a> Row<'a> {
    fn host(command: &'a Command) -> Self {
        Self {
            id: &command.id,
            label: &command.label,
            shortcut: &command.shortcut,
            icon: &command.label,
            program: None,
            use_installed_icon: command.id.starts_with("wiz."),
            group: super::initial_group(&command.id),
            section: Section::Main,
            enabled: command.enabled,
        }
    }

    pub fn matches(self, query: &str) -> bool {
        query.is_empty()
            || self.label.to_lowercase().contains(query)
            || self.group.to_lowercase().contains(query)
            || self.shortcut.to_lowercase().contains(query)
    }
}

/// A host always has the final say on availability. Suppressed commands must
/// not reappear when appending entries introduced by a newer host version.
pub(super) fn resolve<'a>(
    profile: &'a Profile,
    commands: &'a [Command],
    paths: &[PathBuf],
    preview: Option<Kind>,
    shift: bool,
) -> Vec<Row<'a>> {
    let advanced = shift || profile.show_advanced;
    let registered: HashMap<_, _> = commands.iter().map(|cmd| (cmd.id.as_str(), cmd)).collect();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let kind = OnceCell::new();
    for item in &profile.items {
        let id = item.id.as_str();
        if !seen.insert(id) || !item.visible || item.advanced && !advanced {
            continue;
        }
        let mut row = if let Some(action) = &item.custom {
            if !id.starts_with("custom.") || registered.contains_key(id) {
                continue;
            }
            Row {
                id,
                label: if item.label.is_empty() {
                    id
                } else {
                    &item.label
                },
                icon: "Open",
                program: action
                    .trusted
                    .then(|| std::path::Path::new(&action.executable))
                    .filter(|path| path.is_absolute()),
                use_installed_icon: false,
                shortcut: "",
                group: "",
                section: Section::Main,
                enabled: action.trusted && !action.executable.trim().is_empty(),
            }
        } else {
            let Some(cmd) = registered.get(id) else {
                continue;
            };
            if cmd.advanced && !advanced {
                continue;
            }
            Row::host(cmd)
        };
        if !item.rule.applies(paths, || {
            *kind.get_or_init(|| preview.unwrap_or_else(|| selection_kind(paths)))
        }) {
            continue;
        }
        if !item.label.is_empty() {
            row.label = &item.label;
        }
        if !item.icon.is_empty() {
            row.icon = &item.icon;
            row.program = None;
            row.use_installed_icon = false;
        }
        if !item.shortcut.is_empty() {
            row.shortcut = &item.shortcut;
        }
        if item.favorite {
            row.section = Section::Favorites;
            row.group = "";
        } else {
            row.group = item.group.trim();
        }
        rows.push(row);
    }
    for cmd in commands {
        if seen.insert(&cmd.id) && (!cmd.advanced || advanced) {
            rows.push(Row::host(cmd));
        }
    }
    if profile.show_recent {
        for row in &mut rows {
            if row.section == Section::Main
                && let Some(rank) = profile.recent.iter().position(|id| id == row.id)
            {
                row.section = Section::Recent(rank);
                row.group = "";
            }
        }
    }
    rows.sort_by_key(|row| row.section);
    rows
}
