use contextwiz::engine::{Command, CustomAction, Item, Profile, Profiles};
use std::io::Read;
use std::path::Path;

pub struct Editor {
    pub catalog: Vec<Command>,
    pub draft: Profiles,
    saved: Profiles,
    // Track the disk profile behind each draft through deletions and renames.
    origins: Vec<Option<usize>>,
    pub selected: usize,
    pub query: String,
    pub reveal: bool,
    pub load_error: Option<String>,
}

impl Editor {
    pub fn new(source: Result<Profiles, String>) -> Self {
        let catalog = contextwiz::catalog();
        let load_error = source.as_ref().err().cloned();
        let mut draft = source.unwrap_or_default();
        for profile in &mut draft.profiles {
            profile.sync(&catalog);
        }
        Self {
            catalog,
            saved: draft.clone(),
            origins: (0..draft.profiles.len()).map(Some).collect(),
            draft,
            selected: 0,
            query: String::new(),
            reveal: false,
            load_error,
        }
    }

    pub fn dirty(&self) -> bool {
        self.draft != self.saved
    }

    pub fn switch(&mut self, index: usize) {
        self.draft.active = index;
        self.selected = 0;
        self.query.clear();
        self.reveal = true;
    }

    pub fn add_profile(&mut self, mut profile: Profile) {
        profile.sync(&self.catalog);
        let prefix: String = profile.name.trim().chars().take(48).collect();
        profile.name.clone_from(&prefix);
        let mut suffix = 2;
        while self
            .draft
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&profile.name))
        {
            profile.name = format!("{prefix} {suffix}");
            suffix += 1;
        }
        self.draft.profiles.push(profile);
        self.origins.push(None);
        self.switch(self.draft.profiles.len() - 1);
    }

    pub fn remove_profile(&mut self) {
        if self.draft.profiles.len() > 1 {
            let index = self.draft.active;
            self.draft.profiles.remove(index);
            self.origins.remove(index);
            self.switch(index.min(self.draft.profiles.len() - 1));
        }
    }

    pub fn reset(&mut self) {
        let mut profile = Profile {
            name: self.draft.current().name.clone(),
            ..Default::default()
        };
        profile.sync(&self.catalog);
        *self.draft.current_mut() = profile;
        self.origins[self.draft.active] = None;
        self.switch(self.draft.active);
    }

    pub fn add_action(&mut self) {
        let items = &mut self.draft.current_mut().items;
        let mut n = 1;
        while items.iter().any(|item| item.id == format!("custom.{n}")) {
            n += 1;
        }
        let mut item = Item::new(format!("custom.{n}"), "New action");
        item.custom = Some(CustomAction {
            args: vec!["{path}".into()],
            ..Default::default()
        });
        self.selected = items.len();
        items.push(item);
        self.query.clear();
        self.reveal = true;
    }

    pub fn remove_action(&mut self) {
        let profile = self.draft.current_mut();
        if profile
            .items
            .get(self.selected)
            .is_some_and(|item| item.custom.is_some())
        {
            let removed = profile.items.remove(self.selected);
            profile.recent.retain(|id| id != &removed.id);
            self.selected = self.selected.min(profile.items.len().saturating_sub(1));
            self.reveal = true;
        }
    }

    pub fn reorder(&mut self, from: usize, to: usize) {
        let items = &mut self.draft.current_mut().items;
        if from < items.len() && to < items.len() {
            let item = items.remove(from);
            items.insert(to, item);
            self.selected = to;
            self.reveal = true;
        }
    }

    pub fn import(&mut self, path: &Path) -> Result<(), String> {
        let mut json = String::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(4 * 1024 * 1024 + 1).read_to_string(&mut json))
            .map_err(|e| e.to_string())?;
        self.add_profile(Profile::import(&json)?);
        Ok(())
    }

    pub fn export(&self, path: &Path) -> Result<(), String> {
        if Profiles::path().is_ok_and(|store| store == path) {
            return Err("Choose an export location outside the active profile store.".into());
        }
        let json = self.draft.current().export()?;
        // Never allow an export to overwrite the shared store or follow a symlink.
        use std::io::Write;
        let mut file = std::fs::File::create_new(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "Choose a new file name for the export.".into()
            } else {
                e.to_string()
            }
        })?;
        file.write_all(json.as_bytes()).map_err(|e| e.to_string())
    }

    // Hosts can record recent commands while this window is open. Keep their changes
    // and reject conflicting edits by other editors instead of silently replacing them.
    fn merged(&self, mut latest: Profiles) -> Result<Profiles, String> {
        let mut merged = self.draft.clone();
        for (i, profile) in latest.profiles.iter_mut().enumerate() {
            profile.sync(&self.catalog);
            if let Some(saved) = self.saved.profiles.get(i) {
                if let Some(index) = self.origins.iter().position(|origin| *origin == Some(i))
                    && let Some(draft) = merged.profiles.get_mut(index)
                    && draft.recent == saved.recent
                {
                    draft.recent.clone_from(&profile.recent);
                }
                profile.recent.clone_from(&saved.recent);
            }
        }
        if latest != self.saved {
            return Err(
                "Profiles changed in another window. Export your edits or reload before saving."
                    .into(),
            );
        }
        Ok(merged)
    }

    pub fn save(&mut self) -> Result<(), String> {
        if let Some(e) = &self.load_error {
            return Err(e.clone());
        }
        let mut names = std::collections::HashSet::new();
        for profile in &self.draft.profiles {
            if !names.insert(profile.name.trim().to_lowercase()) {
                return Err(format!(
                    "Choose a distinct name for each profile. The name {} is used more than once.",
                    profile.name
                ));
            }
        }
        let merged = Profiles::update(|latest| self.merged(latest))?;
        self.saved = merged.clone();
        self.origins = (0..merged.profiles.len()).map(Some).collect();
        self.draft = merged;
        Ok(())
    }
}

pub fn label<'a>(item: &'a Item, catalog: &'a [Command]) -> &'a str {
    if item.label.trim().is_empty() {
        catalog
            .iter()
            .find(|c| c.id == item.id)
            .map_or(&item.id, |c| &c.label)
    } else {
        &item.label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn editor() -> Editor {
        Editor::new(Ok(Profiles::default()))
    }

    #[test]
    fn drag_preserves_overrides_and_selects_the_moved_row() {
        let mut e = editor();
        let id = e.draft.current().items[0].id.clone();
        e.draft.current_mut().items[0].visible = false;
        e.reorder(0, 2);
        let item = &e.draft.current().items[e.selected];
        assert_eq!(e.selected, 2);
        assert_eq!(item.id, id);
        assert!(!item.visible);
        e.reorder(2, 0);
        assert_eq!(e.draft.current().items[0].id, id);
    }

    #[test]
    fn reset_is_local_and_duplicates_are_distinct() {
        let mut e = editor();
        e.add_action();
        e.add_profile(e.draft.current().clone());
        assert_eq!(e.draft.current().name, "Default 2");
        e.reset();
        assert_eq!(e.draft.current().items.len(), e.catalog.len());
        e.switch(0);
        assert_eq!(e.draft.current().items.len(), e.catalog.len() + 1);
        assert!(e.dirty());
    }

    #[test]
    fn exported_program_is_disabled_on_import_and_existing_files_are_preserved() {
        let mut e = editor();
        e.add_action();
        let index = e.selected;
        let program = e.draft.current_mut().items[index].custom.as_mut().unwrap();
        program.executable = std::env::current_exe().unwrap().display().to_string();
        program.trusted = true;
        e.draft.current_mut().record("custom.1");
        let path = std::env::temp_dir().join(format!(
            "contextwiz-export-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        e.export(&path).unwrap();
        assert!(e.export(&path).is_err());
        e.import(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let imported = e.draft.current();
        assert!(imported.recent.is_empty());
        assert!(!imported.items[index].custom.as_ref().unwrap().trusted);
        assert!(
            e.draft.profiles[0].items[index]
                .custom
                .as_ref()
                .unwrap()
                .trusted
        );
    }

    #[test]
    fn removing_an_earlier_profile_keeps_recents_with_their_owner() {
        let mut disk = Profiles::default();
        disk.profiles.push(Profile {
            name: "Work".into(),
            ..Default::default()
        });
        let mut e = Editor::new(Ok(disk.clone()));
        e.remove_profile();
        disk.profiles[0].record("host.copy");
        disk.profiles[1].record("host.open");
        let merged = e.merged(disk).unwrap();
        assert_eq!(merged.current().name, "Work");
        assert_eq!(merged.current().recent, ["host.open"]);
        e.remove_profile();
        assert_eq!(e.draft.profiles.len(), 1);
    }

    #[test]
    fn saving_merges_host_recents_but_rejects_other_profile_changes() {
        let mut e = editor();
        e.draft.current_mut().show_icons = false;
        let mut disk = Profiles::default();
        disk.current_mut().record(&e.catalog[0].id);
        let merged = e.merged(disk.clone()).unwrap();
        assert!(!merged.current().show_icons);
        assert_eq!(merged.current().recent, disk.current().recent);
        disk.current_mut().name = "Edited elsewhere".into();
        assert!(e.merged(disk).is_err());
    }
}
