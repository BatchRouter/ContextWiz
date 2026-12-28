use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use super::{HashSet, Profile, Profiles, valid_id};

const MAX_BYTES: usize = 4 * 1024 * 1024;

impl Profile {
    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Give the profile a name.".into());
        }
        let mut ids = HashSet::new();
        for item in &self.items {
            if !valid_id(&item.id) || !ids.insert(&item.id) {
                return Err(format!("Invalid or duplicate command ID: {}", item.id));
            }
            if item.custom.is_some() && !item.id.starts_with("custom.") {
                return Err("Custom action IDs must start with custom.".into());
            }
            if item.rule.max_count != 0 && item.rule.max_count < item.rule.min_count {
                return Err(format!(
                    "Minimum selection exceeds maximum for {}.",
                    item.id
                ));
            }
        }
        if self.recent.len() > 5 || !self.recent.iter().all(|id| valid_id(id)) {
            return Err("Invalid recent command IDs.".into());
        }
        Ok(())
    }

    fn clear_private_state(&mut self) {
        self.recent.clear();
        for item in &mut self.items {
            if let Some(action) = &mut item.custom {
                action.trusted = false;
            }
        }
    }

    /// Share a profile without sharing its local trust decisions or usage history.
    pub fn export(&self) -> Result<String, String> {
        let mut profile = self.clone();
        profile.clear_private_state();
        profile.validate()?;
        encode(&profile)
    }

    /// Import a single profile. Never use raw deserialization for shared files.
    pub fn import(json: &str) -> Result<Self, String> {
        check_size(json.len())?;
        let data: serde_json::Value = serde_json::from_str(json).map_err(error)?;
        if data.get("name").is_none() || data.get("items").is_none() {
            return Err("Expected one ContextWiz profile with a name and items.".into());
        }
        let mut profile: Self = serde_json::from_value(data).map_err(error)?;
        profile.clear_private_state();
        // A shared file must not disguise a destructive host command as a
        // harmless one or bind it to a familiar, unrelated shortcut.
        for item in &mut profile.items {
            if item.custom.is_none() {
                item.label.clear();
                item.icon.clear();
                item.shortcut.clear();
            }
        }
        profile.validate()?;
        Ok(profile)
    }
}

fn error(e: impl std::fmt::Display) -> String {
    format!("ContextWiz profiles: {e}")
}

fn check_size(size: usize) -> Result<(), String> {
    if size > MAX_BYTES {
        return Err("ContextWiz profiles exceed the 4 MiB limit.".into());
    }
    Ok(())
}

fn encode(value: &impl serde::Serialize) -> Result<String, String> {
    let data = serde_json::to_string_pretty(value).map_err(error)?;
    check_size(data.len())?;
    Ok(data)
}

fn directory(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

impl Profiles {
    /// Location shared by Studio and all participating apps for this user.
    pub fn path() -> Result<PathBuf, String> {
        #[cfg(windows)]
        let dir = directory("APPDATA").map(|dir| dir.join("ContextWiz"));
        #[cfg(target_os = "macos")]
        let dir = directory("HOME").map(|dir| dir.join("Library/Application Support/ContextWiz"));
        #[cfg(not(any(windows, target_os = "macos")))]
        let dir = directory("XDG_CONFIG_HOME")
            .or_else(|| directory("HOME").map(|home| home.join(".config")))
            .map(|dir| dir.join("contextwiz"));
        dir.map(|dir| dir.join("profiles.json"))
            .ok_or_else(|| "No user configuration directory available.".into())
    }

    pub fn load() -> Result<Self, String> {
        Self::load_at(&Self::path()?)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path()?;
        let _lock = writer_lock(&path)?;
        self.save_at(&path)
    }

    /// Read, edit and replace the store while excluding concurrent writers.
    /// Returning an error from the closure leaves the original store intact.
    pub fn update<F>(change: F) -> Result<Self, String>
    where
        F: FnOnce(Self) -> Result<Self, String>,
    {
        let path = Self::path()?;
        let _lock = writer_lock(&path)?;
        let profiles = change(Self::load_at(&path)?)?;
        profiles.save_at(&path)?;
        Ok(profiles)
    }

    /// Re-read the active profile before updating it. This prevents a host
    /// with cached settings from overwriting edits made in another process.
    pub fn record(id: &str) -> Result<(), String> {
        let path = Self::path()?;
        let _lock = writer_lock(&path)?;
        let mut profiles = Self::load_at(&path)?;
        if profiles.current().show_recent && valid_id(id) {
            profiles.current_mut().record(id);
            profiles.save_at(&path)?;
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        if self.active >= self.profiles.len() {
            return Err("The selected profile does not exist.".into());
        }
        for profile in &self.profiles {
            profile.validate()?;
        }
        Ok(())
    }

    fn load_at(path: &Path) -> Result<Self, String> {
        use io::Read;
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(error(e)),
        };
        let mut data = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut data)
            .map_err(error)?;
        check_size(data.len())?;
        let profiles: Self = serde_json::from_slice(&data).map_err(error)?;
        profiles.validate()?;
        Ok(profiles)
    }

    fn save_at(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let data = encode(self)?;
        let staging = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut temp = options.open(&staging).map_err(error)?;
        let result = (|| {
            temp.write_all(data.as_bytes())?;
            temp.sync_all()?;
            drop(temp);
            fs::rename(&staging, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(staging);
        }
        result.map_err(error)
    }
}

fn writer_lock(path: &Path) -> Result<File, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(error)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(error)?;
    file.try_lock().map_err(error)?;
    Ok(file)
}

#[test]
fn store_round_trips_trust_and_preserves_a_valid_file_on_error() {
    let dir = env::temp_dir().join(format!(
        "contextwiz-store-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let path = dir.join("profiles.json");
    let mut store = Profiles::load_at(&path).unwrap();
    assert_eq!(store, Profiles::default());
    let lock = writer_lock(&path).unwrap();
    assert!(writer_lock(&path).is_err());
    store.save_at(&path).unwrap();
    store.current_mut().items.push(super::Item {
        custom: Some(super::CustomAction {
            trusted: true,
            ..Default::default()
        }),
        ..super::Item::new("custom.test", "Test")
    });
    store.save_at(&path).unwrap();
    assert_eq!(Profiles::load_at(&path).unwrap(), store);
    let mut broken = store.clone();
    broken.active = usize::MAX;
    assert!(broken.save_at(&path).is_err());
    assert_eq!(Profiles::load_at(&path).unwrap(), store);
    fs::write(&path, "malformed").unwrap();
    assert!(Profiles::load_at(&path).is_err());
    drop(lock);
    fs::remove_file(path.with_extension("lock")).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
