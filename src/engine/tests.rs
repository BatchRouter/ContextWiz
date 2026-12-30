use super::*;
use egui::{Context, Event, Key, Modifiers, RawInput, Rect, vec2};

fn custom(trusted: bool) -> Item {
    Item {
        custom: Some(CustomAction {
            executable: "example".into(),
            args: vec!["{paths}".into()],
            trusted,
        }),
        ..Item::new("custom.test", "Test")
    }
}

#[test]
fn import_disallows_host_spoofing_and_execution() {
    let mut profile = Profile::default();
    let mut spoof = Item::new("host.delete", "Open");
    spoof.icon = "Open".into();
    spoof.shortcut = "Ctrl+O".into();
    profile.items = vec![spoof, custom(true)];
    profile.record("custom.test");
    let source = serde_json::to_string(&profile).unwrap();
    let imported = Profile::import(&source).unwrap();
    assert!(imported.recent.is_empty());
    assert_eq!(imported.items[0], Item::new("host.delete", ""));
    assert_eq!(imported.items[1], custom(false));
    assert!(imported.run_custom("custom.test", &[]).unwrap().is_err());
    let exported: Profile = serde_json::from_str(&profile.export().unwrap()).unwrap();
    assert_eq!(exported.items[1], custom(false));
    assert!(exported.recent.is_empty());
    assert_eq!(profile.items[1], custom(true));
    profile.items[1].id = "host.launch".into();
    assert!(Profile::import(&serde_json::to_string(&profile).unwrap()).is_err());
    assert!(Profile::import("{}").is_err());
    assert!(Profile::import(r#"{"name":"Sample","items":[{"id":"a"},{"id":"a"}]}"#).is_err());
}

#[test]
fn selection_rules_require_all_paths_and_respect_limits() {
    let rule = Rule {
        min_count: 1,
        max_count: 2,
        kind: Kind::File,
        extensions: " .txt, MD ".into(),
    };
    let paths = ["A.TXT".into(), "日記.md".into(), "more.txt".into()];
    assert!(rule.applies(&paths[..2], || Kind::File));
    assert!(!rule.applies(&paths[..2], || Kind::Folder));
    assert!(!rule.applies(&paths, || Kind::File));
    assert!(!rule.applies(&["doc.txt".into(), "video.mov".into()], || Kind::File));
    assert!(!rule.matches(&[]));
    assert!(Rule::default().matches(&[]));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = root.join("Cargo.toml");
    assert_eq!(selection_kind(std::slice::from_ref(&root)), Kind::Folder);
    assert_eq!(selection_kind(std::slice::from_ref(&file)), Kind::File);
    assert_eq!(selection_kind(&[file, root]), Kind::Any);
}

#[test]
fn rendering_respects_registration_order_pins_recency_and_visibility() {
    let mut profile = Profile::default();
    let mut commands: Vec<_> = ["hidden", "locked", "advanced", "favorite", "used", "new"]
        .into_iter()
        .map(|name| Command::new(name, name))
        .collect();
    commands[1].enabled = false;
    commands[2].advanced = true;
    profile.sync(&commands[..5]);
    profile.items[0].visible = false;
    profile.items[3].favorite = true;
    profile.items.push(custom(false));
    profile.record("used");
    let rows = rows::resolve(&profile, &commands, &[], None, false);
    assert_eq!(
        rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        ["favorite", "used", "locked", "custom.test", "new"]
    );
    assert!(!rows[2].enabled && !rows[3].enabled);
    assert_eq!(rows::resolve(&profile, &commands, &[], None, true).len(), 6);
    profile.record("C:\\private.txt");
    profile.record("/home/user");
    assert_eq!(profile.recent, ["used"]);
    for id in ["a", "b", "c", "d", "e", "c"] {
        profile.record(id);
    }
    assert_eq!(profile.recent, ["c", "e", "d", "b", "a"]);
}

fn key_mod(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn press(key: Key) -> Event {
    key_mod(key, Modifiers::NONE)
}

fn frame(
    ctx: &Context,
    profile: &Profile,
    commands: &[Command],
    events: Vec<Event>,
) -> Option<String> {
    frame_with_modifiers(ctx, profile, commands, Modifiers::NONE, events)
}

fn frame_with_modifiers(
    ctx: &Context,
    profile: &Profile,
    commands: &[Command],
    modifiers: Modifiers,
    events: Vec<Event>,
) -> Option<String> {
    let input = RawInput {
        modifiers,
        events,
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(200., 180.))),
        ..RawInput::default()
    };
    let mut pick = None;
    let _ = ctx.run_ui(input, |ui| {
        let before = ui.style().clone();
        let bounds = ui.available_rect_before_wrap();
        let clicked = preview(ui, profile, commands, &[], Kind::Any, true);
        if clicked.is_some() {
            pick = clicked;
        }
        assert_eq!(&before, ui.style());
        assert!(ui.min_rect().max.x <= bounds.max.x + 1.);
        assert!(ui.min_rect().max.y <= bounds.max.y + 1.);
    });
    pick
}

#[test]
fn keyboard_search_enters_groups_and_skips_disabled_commands() {
    let ctx = Context::default();
    let mut profile = Profile::default();
    let mut commands = [
        Command::new("a", "Unavailable"),
        Command::new("b", "Open"),
        Command::new("c", "Close"),
    ];
    commands[0].enabled = false;
    profile.sync(&commands);
    profile.items[1].group = "Files".into();
    for event in [press(Key::ArrowDown), press(Key::ArrowRight)] {
        assert_eq!(frame(&ctx, &profile, &commands, vec![event]), None);
    }
    assert_eq!(
        frame(&ctx, &profile, &commands, vec![press(Key::Enter)]).as_deref(),
        Some("b")
    );
    frame(&ctx, &profile, &commands, vec![Event::Text("clo".into())]);
    assert_eq!(
        frame(&ctx, &profile, &commands, vec![press(Key::Enter)]).as_deref(),
        Some("c")
    );
}

#[test]
fn filtered_and_grouped_menus_do_not_dispatch_hidden_shortcuts() {
    let ctx = Context::default();
    let mut profile = Profile::default();
    let mut remove = Command::new("remove", "Remove");
    remove.shortcut = "Delete".into();
    let commands = [Command::new("copy", "Copy path"), remove];
    profile.sync(&commands);
    profile.items[0].group = "Files".into();
    for event in [
        press(Key::ArrowDown),
        press(Key::ArrowRight),
        press(Key::Delete),
    ] {
        assert_eq!(frame(&ctx, &profile, &commands, vec![event]), None);
    }
    let ctx = Context::default();
    frame(&ctx, &profile, &commands, vec![Event::Text("copy".into())]);
    assert_eq!(
        frame(&ctx, &profile, &commands, vec![press(Key::Delete)]),
        None
    );
    assert_eq!(
        frame(
            &Context::default(),
            &profile,
            &commands,
            vec![press(Key::Delete)]
        )
        .as_deref(),
        Some("remove")
    );
}

#[test]
fn focused_space_selects_the_row_and_search_accepts_spaces() {
    let profile = Profile::default();
    let commands = [
        Command::new("copy", "Copy"),
        Command::new("path", "Copy path"),
    ];
    let ctx = Context::default();
    frame(&ctx, &profile, &commands, vec![press(Key::End)]);
    let space = || vec![press(Key::Space), Event::Text(" ".into())];
    assert_eq!(
        frame(&ctx, &profile, &commands, space()).as_deref(),
        Some("path")
    );
    let ctx = Context::default();
    frame(&ctx, &profile, &commands, vec![Event::Text("copy".into())]);
    assert_eq!(frame(&ctx, &profile, &commands, space()), None);
    frame(&ctx, &profile, &commands, vec![Event::Text("path".into())]);
    assert_eq!(
        frame(&ctx, &profile, &commands, vec![press(Key::Enter)]).as_deref(),
        Some("path")
    );
}

#[test]
fn filtered_group_matches_by_label_group_and_shortcut() {
    let mut profile = Profile::default();
    let mut remove = Command::new("remove", "Remove");
    remove.shortcut = "Delete".into();
    let commands = [remove];
    profile.sync(&commands);
    profile.items[0].group = "File operations".into();
    for query in ["REMOVE", "OpErAtIoNs", "DeLeTe"] {
        let ctx = Context::default();
        frame(&ctx, &profile, &commands, vec![Event::Text(query.into())]);
        assert_eq!(
            frame(&ctx, &profile, &commands, vec![press(Key::Delete)]).as_deref(),
            Some("remove"),
            "{query}"
        );
    }
}

#[test]
fn shift_space_preserves_advanced_navigation_and_multiword_search() {
    let profile = Profile::default();
    let mut advanced = Command::new("path", "Copy path");
    advanced.advanced = true;
    let commands = [Command::new("copy", "Copy"), advanced];
    let shifted = |ctx: &Context, events: Vec<Event>| {
        frame_with_modifiers(ctx, &profile, &commands, Modifiers::SHIFT, events)
    };
    let space = || {
        vec![
            key_mod(Key::Space, Modifiers::SHIFT),
            Event::Text(" ".into()),
        ]
    };
    let ctx = Context::default();
    shifted(&ctx, vec![key_mod(Key::End, Modifiers::SHIFT)]);
    assert_eq!(shifted(&ctx, space()).as_deref(), Some("path"));
    let ctx = Context::default();
    shifted(&ctx, vec![Event::Text("Copy".into())]);
    assert_eq!(shifted(&ctx, space()), None);
    shifted(&ctx, vec![Event::Text("path".into())]);
    assert_eq!(
        shifted(&ctx, vec![key_mod(Key::Enter, Modifiers::SHIFT)]).as_deref(),
        Some("path")
    );
}

#[test]
fn shortcuts_respect_modifiers_and_disabled_state() {
    let ctx = Context::default();
    let mut cmd = Command::new("open", "Open");
    cmd.shortcut = "Ctrl+O".into();
    let profile = Profile::default();
    let check = |cmd: &Command, mods| {
        let release = Event::Key {
            key: Key::O,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: mods,
        };
        frame(
            &ctx,
            &profile,
            std::slice::from_ref(cmd),
            vec![key_mod(Key::O, mods), release],
        )
    };
    assert_eq!(check(&cmd, Modifiers::CTRL | Modifiers::SHIFT), None);
    assert_eq!(check(&cmd, Modifiers::CTRL).as_deref(), Some("open"));
    cmd.enabled = false;
    assert_eq!(check(&cmd, Modifiers::CTRL), None);
}

#[test]
fn enter_uses_the_host_default_instead_of_the_most_recent_action() {
    let mut profile = Profile::default();
    profile.record("host.delete");
    let mut open = Command::new("host.open", "Open");
    open.shortcut = "Enter".into();
    let commands = [open, Command::new("host.delete", "Delete")];
    assert_eq!(
        frame(
            &Context::default(),
            &profile,
            &commands,
            vec![press(Key::Enter)]
        )
        .as_deref(),
        Some("host.open")
    );
    assert_eq!(
        frame(
            &Context::default(),
            &profile,
            &commands[1..],
            vec![press(Key::Enter)]
        ),
        None
    );
}

#[test]
fn density_and_themes_are_local_and_fit_a_small_viewport() {
    let ctx = Context::default();
    let commands: Vec<_> = (0..35)
        .map(|id| Command::new(id.to_string(), "A very long label ".repeat(8)))
        .collect();
    for theme in [Theme::Light, Theme::Dark, Theme::HighContrast, Theme::Host] {
        for density in [Density::Compact, Density::Comfortable, Density::Spacious] {
            let profile = Profile {
                theme,
                density,
                ..Profile::default()
            };
            frame(&ctx, &profile, &commands, vec![]);
        }
    }
}

#[test]
fn editor_and_host_agree_on_default_submenus_and_user_overrides() {
    let commands = [
        Command::new("wiz.space", "Analyze"),
        Command::new("smart.share", "Share"),
    ];
    let mut profile = Profile::default();
    let groups = |p: &Profile| {
        rows::resolve(p, &commands, &[], Some(Kind::File), false)
            .iter()
            .map(|r| r.group.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(groups(&profile), ["Wiz apps", "File tools"]);
    profile.sync(&commands);
    assert_eq!(groups(&profile), ["Wiz apps", "File tools"]);
    profile.items[0].favorite = true;
    profile.items[1].group.clear();
    assert_eq!(groups(&profile), ["", ""]);
}
