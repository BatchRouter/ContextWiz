use super::{Command, valid_selection};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

type Lookup = dyn Fn(&[PathBuf], Instant) -> Result<Vec<Command>, String> + Send + Sync;
const CACHE: Duration = Duration::from_secs(5);
const LIMIT: usize = 8;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

struct Permit;
impl Permit {
    fn acquire() -> Option<Self> {
        // A discarded permit immediately returns the extra slot.
        (ACTIVE.fetch_add(1, Ordering::AcqRel) < LIMIT).then_some(Self)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Entry {
    selection: Vec<PathBuf>,
    job: Option<Receiver<Vec<Command>>>,
    expires: Instant,
    rows: Vec<Command>,
}

/// A nonblocking source of menu rows. Keep one instance per menu source.
/// The callback runs off the UI thread, receives an absolute deadline and
/// should stop promptly at that deadline. The host owns activation by ID.
pub struct Provider {
    lookup: Arc<Lookup>,
    timeout: Duration,
    current: Mutex<Option<Entry>>,
}

impl Provider {
    /// Timeouts are clamped to 1 ms through 30 s. Use a distinct provider for
    /// each independent service so a stalled lookup cannot hold up its peers.
    pub fn new(
        timeout: Duration,
        lookup: impl Fn(&[PathBuf], Instant) -> Result<Vec<Command>, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            lookup: Arc::new(lookup),
            timeout: timeout.clamp(Duration::from_millis(1), Duration::from_secs(30)),
            current: Mutex::new(None),
        }
    }

    /// Poll each frame while the menu is visible. Pending lookups, errors,
    /// panics and timeouts contribute no rows. Late results are discarded.
    pub fn commands(&self, ctx: &egui::Context, paths: &[PathBuf]) -> Vec<Command> {
        if !valid_selection(paths) {
            return vec![];
        }
        let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(entry) = current.as_mut() {
            if let Some(job) = &entry.job {
                match job.try_recv() {
                    Err(TryRecvError::Empty) => return vec![],
                    result => {
                        entry.rows = result.unwrap_or_default();
                        entry.job = None;
                        entry.expires = now + CACHE;
                    }
                }
            }
            if entry.selection == paths && now < entry.expires {
                return entry.rows.clone();
            }
        }

        let Some(permit) = Permit::acquire() else {
            ctx.request_repaint_after(Duration::from_millis(250));
            return vec![];
        };
        let (send, job) = mpsc::sync_channel(1);
        let selection = paths.to_vec();
        let lookup = self.lookup.clone();
        let deadline = now + self.timeout;
        let repaint = ctx.clone();
        let worker = thread::Builder::new()
            .name("contextwiz-provider".into())
            .spawn(move || {
                let _permit = permit;
                let mut rows = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    lookup(&selection, deadline)
                }))
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
                if Instant::now() >= deadline {
                    rows.clear();
                }
                rows.truncate(64);
                rows.retain(|c| {
                    c.id.len() <= 128
                        && !c.id.is_empty()
                        && c.label.len() <= 512
                        && c.shortcut.len() <= 128
                });
                let _ = send.send(rows);
                repaint.request_repaint();
            });
        *current = Some(Entry {
            selection: paths.to_vec(),
            job: worker.ok().map(|_| job),
            expires: now + CACHE,
            rows: vec![],
        });
        vec![]
    }
}
