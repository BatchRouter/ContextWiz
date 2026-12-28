use super::*;
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Instant,
};

fn sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")
}

#[test]
fn custom_tokens_keep_unicode_and_shell_symbols_literal() {
    let first = sample().with_file_name("file & $(echo 文) {dir}.md");
    let second = sample().with_file_name("a b.rs");
    let args = ["{path}", "{dir}", "{paths}", "--literal={path}", "", "|"].map(String::from);
    assert_eq!(
        expand(&args, &[first.clone(), second.clone()]).unwrap(),
        vec![
            first.as_os_str(),
            first.parent().unwrap().as_os_str(),
            first.as_os_str(),
            second.as_os_str(),
            "--literal={path}".as_ref(),
            "".as_ref(),
            "|".as_ref()
        ]
    );
    assert!(expand(&args, &[]).is_err());
    assert!(expand(&args, &["relative".into()]).is_err());
    assert!(expand(&args, &vec![first; 257]).is_err());
    assert!(custom(Path::new("program"), &args, &[sample()]).is_err());
}

#[test]
fn correct_desktop_modes_and_no_auto_install_or_paste() {
    let p = sample().with_file_name("My book.EWZ");
    let paths = [p.clone()];
    let selection = Selection {
        paths: &paths,
        files_only: true,
    };
    assert_eq!(
        selection.args("wiz.exe").unwrap(),
        vec![OsString::from("--manage"), p.clone().into_os_string()]
    );
    assert_eq!(
        selection.args("wiz.search").unwrap(),
        ["--search", "My book"]
    );
    assert_eq!(
        selection.args("wiz.term").unwrap(),
        [p.parent().unwrap().as_os_str()]
    );
    assert!(selection.args("wiz.copy").unwrap().is_empty());
    assert!(selection.args("wiz.extract").is_none());
    assert!(selection.args("wiz.note").is_none());
    assert!(selection.args("wiz.space").is_none());
    let md = [p.with_extension("MD")];
    let selection = Selection {
        paths: &md,
        files_only: true,
    };
    assert_eq!(
        selection.args("wiz.note").unwrap(),
        [p.parent().unwrap().as_os_str()]
    );
    assert!(selection.args("wiz.exe").is_none());
    let paths = [p.with_extension("ZIp"), p.with_extension("7z")];
    let selection = Selection {
        paths: &paths,
        files_only: true,
    };
    for (id, flags) in [
        ("wiz.compress", vec!["--compress", "--"]),
        ("wiz.extract", vec!["--extract", "--"]),
        ("wiz.hash", vec!["--json", "hash", "--"]),
        ("wiz.grep", vec!["desktop"]),
    ] {
        let args = selection.args(id).unwrap();
        assert_eq!(&args[..flags.len()], flags);
        assert_eq!(
            &args[flags.len()..],
            paths.each_ref().map(|p| p.as_os_str())
        );
    }
    assert!(selection.args("wiz.search").is_none());
    assert!(selection.args("wiz.term").is_none());
    assert!(selection.args("wiz.sort").is_none());
}

#[test]
fn folders_and_invalid_selections() {
    let dir = sample().parent().unwrap().to_owned();
    let paths = [dir.clone()];
    let selection = Selection::new(&paths).unwrap();
    for id in ["wiz.term", "wiz.space", "wiz.sort"] {
        assert_eq!(selection.args(id).unwrap(), [dir.as_os_str()]);
    }
    assert!(selection.args("wiz.hash").is_none());
    assert!(launch("wiz.missing", &[sample()]).is_err());
    assert!(launch("wiz.term", &[dir.join("contextwiz-absent-folder")]).is_err());
    assert!(checked_binary(Path::new("."), Path::new("Cargo.toml")).is_none());
    assert!(checked_binary(&dir, Path::new("no-such-tool")).is_none());
}

fn wait_for(provider: &Provider, ctx: &egui::Context, paths: &[PathBuf]) -> Vec<Command> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let rows = provider.commands(ctx, paths);
        if !rows.is_empty() {
            return rows;
        }
        assert!(Instant::now() < deadline, "provider did not return");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn provider_caches_limits_and_never_uses_another_selection() {
    let ctx = egui::Context::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let p = Provider::new(Duration::from_secs(3), move |paths, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok((0..100)
            .map(|id| Command::new(id.to_string(), paths[0].display().to_string()))
            .collect())
    });
    assert!(p.commands(&ctx, &[sample()]).is_empty());
    let rows = wait_for(&p, &ctx, &[sample()]);
    assert_eq!(rows.len(), 64);
    assert_eq!(rows, p.commands(&ctx, &[sample()]));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let next = [sample().with_extension("different")];
    assert!(p.commands(&ctx, &next).is_empty());
    assert_ne!(rows, wait_for(&p, &ctx, &next));
}

#[test]
fn slow_and_panicking_providers_do_not_block_other_providers() {
    let ctx = egui::Context::default();
    let (release, wait) = std::sync::mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    let slow = Provider::new(Duration::from_millis(1), move |_, _| {
        wait.lock().unwrap().recv().unwrap();
        Ok(vec![Command::new("late", "Discard")])
    });
    let panic = Provider::new(Duration::from_secs(1), |_, _| panic!("broken provider"));
    let ok = Provider::new(Duration::from_secs(3), |_, _| {
        Ok(vec![Command::new("ok", "Ready")])
    });
    assert!(slow.commands(&ctx, &[sample()]).is_empty());
    assert!(panic.commands(&ctx, &[sample()]).is_empty());
    assert_eq!(wait_for(&ok, &ctx, &[sample()])[0].id, "ok");
    thread::sleep(Duration::from_millis(5));
    release.send(()).unwrap();
    thread::sleep(Duration::from_millis(30));
    assert!(slow.commands(&ctx, &[sample()]).is_empty());
    assert!(panic.commands(&ctx, &[sample()]).is_empty());
}
