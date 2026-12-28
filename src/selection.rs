//! Wiring shared by desktop hosts. Keep selection validation and dispatch together.
use crate::{
    engine::{Command, Profile, Profiles},
    tools,
};
use egui::{Context, Id, Ui};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// Standard host command IDs. The actual host supplies its own labels, key
/// bindings, and enabled states. A profile cannot register a missing host action.
pub fn catalog() -> Vec<Command> {
    let mut list: Vec<_> = [
        ("open", "Open", "Enter"),
        ("tab", "Open in new tab", ""),
        ("look", "Quick look", "Space"),
        ("view", "View", "Ctrl+Enter"),
        ("cut", "Cut", "Ctrl+X"),
        ("copy", "Copy", "Ctrl+C"),
        ("paste", "Paste", "Ctrl+V"),
        ("rename", "Rename", "F2"),
        ("batch", "Batch rename…", "F2"),
        ("trash", "Move to Trash", "Delete"),
        ("properties", "Properties", "Alt+Enter"),
        ("tag", "Tag selection…", "Ctrl+Shift+T"),
        ("sizes", "Folder sizes", ""),
        ("terminal", "Open in TermWiz", ""),
    ]
    .into_iter()
    .map(|(id, label, hint)| {
        let mut cmd = Command::new(format!("host.{id}"), label);
        cmd.shortcut = hint.into();
        cmd
    })
    .collect();
    for (id, label) in [
        ("extract_here", "Extract here"),
        ("extract_named", "Extract to named folder"),
        ("extract_to", "Extract to…"),
        ("compress", "Compress to a ZIP"),
        ("used_by", "Used by…"),
        ("eject", "Eject"),
        ("reveal", "Show in folder"),
        ("pin", "Pin to Start"),
        ("keep", "Keep at the top"),
        ("exclude", "Leave out this folder"),
        ("forget", "Remove from this list"),
        ("admin", "Open as administrator"),
        ("copy_path", "Copy the path"),
    ] {
        let mut command = Command::new(format!("host.{id}"), label);
        command.advanced = id == "admin";
        list.push(command);
    }
    list.extend(crate::actions::catalog());
    list.extend(tools::catalog());
    list
}

#[derive(Clone)]
struct CachedProfile {
    checked: Instant,
    profile: Arc<Profile>,
    error: Option<String>,
}

fn profile(ctx: &Context) -> CachedProfile {
    let key = Id::new("contextwiz.active-profile");
    let last = ctx.data(|data| data.get_temp::<CachedProfile>(key));
    if let Some(cached) = last
        && cached.checked.elapsed() < Duration::from_secs(1)
    {
        return cached;
    }
    let mut cached = CachedProfile {
        checked: Instant::now(),
        profile: Arc::default(),
        error: None,
    };
    match Profiles::load() {
        Ok(profiles) => {
            let mut active = profiles.current().clone();
            // The editor shows representative labels. Hosts may use a different
            // shortcut, folder name or inverse operation on each invocation.
            let defaults = catalog();
            for item in &mut active.items {
                if item.id.starts_with("host.")
                    && let Some(default) = defaults.iter().find(|c| c.id == item.id)
                {
                    if item.label == default.label
                        || matches!(
                            item.id.as_str(),
                            "host.keep" | "host.pin" | "host.extract_named"
                        )
                    {
                        item.label.clear();
                    }
                    if item.shortcut == default.shortcut {
                        item.shortcut.clear();
                    }
                }
            }
            cached.profile = Arc::new(active);
        }
        Err(message) => cached.error = Some(message),
    }
    ctx.data_mut(|data| data.insert_temp(key, cached.clone()));
    cached
}

/// Draw a configurable menu for a trusted, physical selection. Call only when
/// external actions are appropriate, never for a picker or virtual folder.
/// Returns the enabled host command ID, or an empty string after a built-in
/// command was handled. Call [dialogs] on each frame to show follow-up UI.
pub fn selection_menu(
    ui: &mut Ui,
    paths: &[PathBuf],
    host: &[Command],
) -> Option<Result<String, String>> {
    if paths.is_empty() || paths.iter().any(|path| !path.is_absolute()) {
        return None;
    }
    let state = profile(ui.ctx());
    if let Some(message) = state.error {
        ui.small("Using default menu").on_hover_text(message);
    }
    let mut commands: Vec<_> = host
        .iter()
        .filter(|cmd| cmd.id.starts_with("host."))
        .cloned()
        .collect();
    let has = |id: &str| host.iter().any(|cmd| cmd.id == id);
    commands.extend(crate::actions::commands(paths).into_iter().filter(|cmd| {
        cmd.enabled
            && match cmd.id.as_str() {
                "smart.preview" => !has("host.look"),
                "smart.rename" => !has("host.batch"),
                "smart.folder" => !has("host.reveal"),
                _ => true,
            }
    }));
    commands.extend(tools::commands(ui.ctx(), paths).into_iter().filter(
        |cmd| match cmd.id.as_str() {
            "wiz.term" => !has("host.terminal"),
            "wiz.compress" => !has("host.compress"),
            "wiz.extract" => !has("host.extract_to"),
            _ => true,
        },
    ));
    let id = crate::engine::show(ui, &state.profile, &commands, paths)?;
    let result = dispatch(ui.ctx(), &state.profile, &commands, &id, paths);
    if result.is_ok() && state.profile.show_recent {
        let _ = Profiles::record(&id);
    }
    Some(result)
}

fn dispatch(
    ctx: &Context,
    profile: &Profile,
    commands: &[Command],
    id: &str,
    paths: &[PathBuf],
) -> Result<String, String> {
    if id.starts_with("custom.") {
        return profile
            .run_custom(id, paths)
            .ok_or("Unknown custom command.")?
            .map(|_| String::new());
    }
    if !commands.iter().any(|cmd| cmd.id == id && cmd.enabled) {
        return Err("This command is unavailable for the current selection.".into());
    }
    if id.starts_with("host.") {
        return Ok(id.to_owned());
    }
    if id.starts_with("smart.") {
        crate::actions::start(ctx, id, paths)?;
        return Ok(String::new());
    }
    if id.starts_with("wiz.") {
        tools::launch(id, paths)?;
        return Ok(String::new());
    }
    Err("Unknown command.".into())
}

/// Render follow-up dialogs once per viewport per pass, outside any popup.
pub fn dialogs(ctx: &Context) {
    let key = Id::new(("contextwiz.dialogs", ctx.viewport_id()));
    let pass = ctx.cumulative_pass_nr();
    if ctx.data_mut(|data| {
        let shown = data.get_temp::<u64>(key) == Some(pass);
        data.insert_temp(key, pass);
        shown
    }) {
        return;
    }
    crate::actions::dialogs(ctx);
    tools::hash_results(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_commands_have_unique_ids() {
        let list = catalog();
        let mut ids = std::collections::HashSet::new();
        for cmd in &list {
            assert!(ids.insert(cmd.id.as_str()), "duplicate ID {}", cmd.id);
            assert!(!cmd.label.trim().is_empty());
        }
        for id in [
            "smart.compare",
            "smart.markdown",
            "host.open",
            "host.trash",
            "wiz.space",
        ] {
            assert!(ids.contains(id));
        }
    }

    #[test]
    fn dispatch_requires_an_enabled_live_registration() {
        let ctx = Context::default();
        let profile = Profile::default();
        let mut copy = Command::new("host.copy", "Copy");
        copy.enabled = false;
        let commands = [copy, Command::new("host.open", "Open")];
        for id in [
            "host.copy",
            "host.admin",
            "custom.unknown",
            "wiz.unknown",
            "smart.duplicate",
        ] {
            assert!(dispatch(&ctx, &profile, &commands, id, &[]).is_err());
        }
        assert_eq!(
            dispatch(&ctx, &profile, &commands, "host.open", &[]).unwrap(),
            "host.open"
        );
    }

    #[test]
    fn virtual_selections_never_offer_external_actions() {
        let ctx = Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            let rect = ui.min_rect();
            assert!(selection_menu(ui, &[], &[]).is_none());
            assert!(selection_menu(ui, &[PathBuf::from("virtual")], &[]).is_none());
            assert_eq!(rect, ui.min_rect());
        });
    }
}
