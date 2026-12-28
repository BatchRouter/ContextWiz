//! One exact selection per submenu. A short reuse window avoids re-querying
//! the desktop when the pointer leaves and immediately re-enters the submenu.
use super::*;

struct Request<T> {
    paths: Vec<PathBuf>,
    started: Instant,
    result: OnceLock<Result<Arc<T>, String>>,
}

pub(crate) fn installed<T: Send + Sync + 'static>(
    ui: &mut egui::Ui,
    paths: &[PathBuf],
    discover: impl FnOnce(&[PathBuf]) -> Result<T, String> + Send + 'static,
) -> Option<Arc<T>> {
    static DISCOVERY: Queue = OnceLock::new();
    let id = ui.id().with("contextwiz-installed");
    let frame = ui.ctx().cumulative_frame_nr();
    let mut request = ui
        .data(|d| d.get_temp::<(u64, Arc<Request<T>>)>(id))
        .filter(|(last, r)| {
            r.paths == paths
                && (frame <= last.saturating_add(1)
                    || r.started.elapsed() < Duration::from_secs(15))
        })
        .map(|(_, r)| r);
    if request.is_none() {
        let pending = Arc::new(Request {
            paths: paths.to_vec(),
            started: Instant::now(),
            result: OnceLock::new(),
        });
        let handle = Arc::downgrade(&pending);
        let repaint = ui.ctx().clone();
        let viewport = repaint.viewport_id();
        let job = move || {
            let Some(current) = handle.upgrade() else {
                return;
            };
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| discover(&current.paths)))
                    .unwrap_or_else(|_| Err("Couldn’t check installed actions.".into()));
            let _ = current.result.set(result.map(Arc::new));
            repaint.request_repaint_of(viewport);
        };
        if !enqueue(&DISCOVERY, "contextwiz-actions", Box::new(job)) {
            let _ = pending
                .result
                .set(Err("Installed actions are busy. Try again shortly.".into()));
        }
        request = Some(pending);
    }
    let current = request?;
    ui.data_mut(|d| d.insert_temp(id, (frame, current.clone())));
    let timeout = Duration::from_secs(8);
    match current.result.get() {
        Some(Ok(result)) => return Some(result.clone()),
        Some(Err(message)) => ui.weak(message),
        None if current.started.elapsed() >= timeout => {
            ui.weak("Checking installed actions timed out.")
        }
        None => {
            ui.ctx()
                .request_repaint_after(timeout.saturating_sub(current.started.elapsed()));
            ui.weak("Checking installed actions…")
        }
    };
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn queries_once_off_thread_and_never_uses_another_selection() {
        let ctx = egui::Context::default();
        let calls = Arc::new(AtomicUsize::new(0));
        let ui_thread = thread::current().id();
        let paint = |path: &str| {
            let mut answer = None;
            let _ = ctx.run_ui(Default::default(), |ui| {
                let count = calls.clone();
                answer = installed(ui, &[path.into()], move |selection| {
                    assert_ne!(thread::current().id(), ui_thread);
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok(selection[0].clone())
                });
            });
            answer
        };
        for path in ["/first", "/second"] {
            let deadline = Instant::now() + Duration::from_secs(5);
            while paint(path).is_none() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(paint(path).unwrap().as_path(), Path::new(path));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
