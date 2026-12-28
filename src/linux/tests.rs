use super::*;
use std::os::unix::fs::PermissionsExt;

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn newly_installed_services_need_trust_and_matching_selection() {
    let home = env::temp_dir().join(format!("contextwiz-services-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let demo = Temporary(home);
    let menus = demo.0.join("kio/servicemenus");
    fs::create_dir_all(&menus).unwrap();
    let file = demo.0.join("报价 '($HOME) & %f.txt");
    fs::write(&file, b"plain text\n").unwrap();
    let paths = &[file.clone(), file.clone()];
    let query = || {
        discover(paths, std::slice::from_ref(&demo.0))
            .map(|opts| opts.services)
            .unwrap_or_default()
    };
    assert!(query().is_empty());
    let entry = menus.join("service.desktop");
    fs::write(
        &entry,
        r#"[Desktop Entry]
Type=Service
MimeType=all/allfiles;
Icon=app-default
Actions=multiple;single;unsafe;
X-KDE-Submenu=Tools
[Desktop Action multiple]
Name=Inspect files
Icon=action-override
Exec=/bin/echo "a literal" %F
[Desktop Action single]
Name=Requires one
Exec=/bin/echo %f
[Desktop Action unsafe]
Name=Reject interpolated strings
Exec=sh -c "echo %F"
"#,
    )
    .unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(query().is_empty());
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o755)).unwrap();
    let actions = query();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].label, "Tools › Inspect files");
    assert_eq!(
        actions[0].icon.as_deref(),
        Some(std::path::Path::new("action-override"))
    );
    assert_eq!(
        actions[0].args,
        [
            OsString::from("a literal"),
            file.clone().into_os_string(),
            file.into_os_string()
        ]
    );
    assert!(
        !discover(std::slice::from_ref(&menus), std::slice::from_ref(&demo.0))
            .is_ok_and(|o| !o.services.is_empty())
    );
    fs::remove_file(entry).unwrap();
    assert!(query().is_empty());
}

#[test]
fn desktop_icons_accept_theme_names_and_absolute_paths_only() {
    let temp = env::temp_dir().join(format!("contextwiz-icons-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let home = Temporary(temp);
    let entry = home.0.join("app.desktop");
    for (icon, expected) in [
        ("org.example.App", Some("org.example.App")),
        ("/opt/My\\sApp/icon.png", Some("/opt/My App/icon.png")),
        ("../icon.svg", None),
        ("", None),
    ] {
        fs::write(
            &entry,
            format!("[Desktop Entry]\nType=Application\nName=Demo\nIcon={icon}\n"),
        )
        .unwrap();
        let (_, found) = Entry::read(&entry).unwrap().application().unwrap();
        assert_eq!(found, expected.map(PathBuf::from));
    }
}

#[test]
fn gio_output_and_runtime_are_bounded() {
    let deadline = || Instant::now() + Duration::from_secs(2);
    assert_eq!(
        output(Command::new("/bin/echo").arg("hello"), deadline()).as_deref(),
        Some("hello\n")
    );
    assert!(output(Command::new("/usr/bin/yes").arg("too much"), deadline()).is_none());
    let start = Instant::now();
    assert!(
        output(
            Command::new("/bin/sleep").arg("5"),
            start + Duration::from_millis(100)
        )
        .is_none()
    );
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn uri_encoding_preserves_special_unicode_and_non_utf8_names() {
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(OsString::from_vec(b"/tmp/a b#\xff$%".to_vec()));
    let (_, args) = desktop::expand("/bin/echo %u", &[path]).unwrap();
    assert_eq!(args, [OsString::from("file:///tmp/a%20b%23%FF%24%25")]);
}
