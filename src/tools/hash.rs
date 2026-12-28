use super::process;
use serde::Deserialize;
use std::{
    ffi::OsString,
    io::Read,
    path::Path,
    process::Stdio,
    sync::{
        Mutex,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::Duration,
};

const LIMIT: u64 = 1024 * 1024;
static JOB: Mutex<Option<Job>> = Mutex::new(None);

struct Job {
    cancel: mpsc::Sender<()>,
    receiver: Receiver<Result<String, String>>,
    result: Option<Result<String, String>>,
}

#[derive(Deserialize)]
struct Report {
    algorithm: String,
    files: Vec<Digest>,
    skipped: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Digest {
    path: String,
    digest: String,
}

fn format_report(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() as u64 > LIMIT {
        return Err("The HashWiz report exceeded 1 MiB. Select fewer files.".into());
    }
    let report: Report = serde_json::from_slice(bytes)
        .map_err(|_| "Could not read the HashWiz report. Check your installed version.")?;
    if !report.skipped.is_empty() || report.files.is_empty() {
        return Err("HashWiz could not read every selected file.".into());
    }
    let mut result = report.algorithm;
    for file in report.files {
        result.push_str(&format!(
            "\n{}  {}",
            file.digest,
            file.path.replace(char::is_control, "�")
        ));
    }
    Ok(result)
}

pub(super) fn start(program: &Path, args: Vec<OsString>) -> Result<(), String> {
    let mut slot = JOB.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return Err("Close the current HashWiz results before starting another job.".into());
    }
    let (send, receiver) = mpsc::channel();
    let (cancel, stop) = mpsc::channel();
    let mut command = process(program, args);
    command.stdout(Stdio::piped()).stderr(Stdio::null());
    thread::Builder::new()
        .name("contextwiz-hash".into())
        .spawn(move || {
            let _ = send.send(run(command, stop));
        })
        .map_err(|e| format!("Cannot start the HashWiz worker: {e}"))?;
    *slot = Some(Job {
        cancel,
        receiver,
        result: None,
    });
    Ok(())
}

fn run(mut command: std::process::Command, stop: Receiver<()>) -> Result<String, String> {
    let mut child = command
        .spawn()
        .map_err(|e| format!("Cannot start HashWiz: {e}"))?;
    let stdout = child.stdout.take().expect("piped stdout");
    // Drain concurrently so a full pipe cannot prevent cancellation.
    let reader = thread::Builder::new()
        .name("contextwiz-hash-output".into())
        .spawn(move || {
            let mut bytes = vec![];
            stdout
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map(|_| bytes)
        });
    let Ok(reader) = reader else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Cannot start the HashWiz report reader.".into());
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let bytes = reader
                    .join()
                    .ok()
                    .and_then(Result::ok)
                    .ok_or("Cannot read the HashWiz report.")?;
                if !status.success() {
                    return Err(format!(
                        "HashWiz failed ({status}). Check file access and your installed version."
                    ));
                }
                return format_report(&bytes);
            }
            Ok(None)
                if matches!(
                    stop.recv_timeout(Duration::from_millis(100)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) => {}
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("HashWiz stopped.".into());
            }
        }
    }
}

/// Draw the file hash report or cancellation control, including after the menu closes.
pub fn hash_results(ctx: &egui::Context) {
    let mut slot = JOB.lock().unwrap_or_else(|e| e.into_inner());
    let Some(job) = slot.as_mut() else {
        return;
    };
    if job.result.is_none() {
        match job.receiver.try_recv() {
            Ok(report) => job.result = Some(report),
            Err(TryRecvError::Disconnected) => {
                job.result = Some(Err("The HashWiz worker stopped.".into()))
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
        }
    }
    let mut open = true;
    let mut cancel = false;
    egui::Window::new("HashWiz")
        .open(&mut open)
        .default_width(540.0)
        .show(ctx, |ui| match &job.result {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Calculating file hashes…");
                    cancel = ui.button("Cancel").clicked();
                });
            }
            Some(Ok(report)) => {
                if ui.button("Copy results").clicked() {
                    ctx.copy_text(report.clone());
                }
                egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
                    ui.monospace(report);
                });
            }
            Some(Err(message)) => {
                ui.label(message);
            }
        });
    if !open || cancel {
        let _ = job.cancel.send(());
        *slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an installed HashWiz CLI"]
    fn installed_hashwiz_returns_a_real_file_digest() {
        let paths = [std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")];
        let ctx = egui::Context::default();
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while !crate::tools::commands(&ctx, &paths)
            .iter()
            .any(|row| row.id == "wiz.hash")
        {
            assert!(
                std::time::Instant::now() < deadline,
                "HashWiz was not discovered"
            );
            thread::sleep(Duration::from_millis(15));
        }
        assert!(
            crate::tools::cached_program(&ctx, "wiz.hash")
                .unwrap()
                .is_file()
        );
        crate::tools::launch("wiz.hash", &paths).unwrap();
        let job = JOB.lock().unwrap().take().unwrap();
        let report = job
            .receiver
            .recv_timeout(Duration::from_secs(15))
            .unwrap()
            .unwrap();
        assert!(report.contains("Cargo.toml"));
        assert!(report.contains("blake3"));
        assert_eq!(report.split_whitespace().nth(1).unwrap().len(), 64);
    }

    #[test]
    fn report_accepts_only_complete_bounded_results() {
        let report =
            br#"{"algorithm":"blake3","files":[{"path":"sample","digest":"abc"}],"skipped":[]}"#;
        assert_eq!(format_report(report).unwrap(), "blake3\nabc  sample");
        assert!(format_report(b"{}").is_err());
        assert!(format_report(&vec![0; LIMIT as usize + 1]).is_err());
        assert!(format_report(br#"{"algorithm":"blake3","files":[],"skipped":[{}]}"#).is_err());
    }
}
