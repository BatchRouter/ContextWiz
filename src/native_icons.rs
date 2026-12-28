//! Native artwork is optional. Only enqueue visible rows and keep textures in
//! the egui context that owns them. Shell lookup and decoding run off the UI.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, mpsc},
    thread,
    time::{Duration, Instant},
};

use egui::{Context, Id, TextureHandle};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

type Task = Box<dyn FnOnce() + Send>;
type Queue = OnceLock<Option<mpsc::SyncSender<Task>>>;

// Keep native calls out of egui's locks. A slow provider can occupy one
// worker without blocking the next item or starting unbounded threads.
fn enqueue(queue: &'static Queue, name: &'static str, task: Task) -> bool {
    let sender = queue.get_or_init(|| {
        let (sender, receiver) = mpsc::sync_channel::<Task>(32);
        let receiver = Arc::new(Mutex::new(receiver));
        let mut started = false;
        for _ in 0..2 {
            let jobs = receiver.clone();
            started |= thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    loop {
                        let job = jobs.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        let Ok(job) = job else { break };
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    }
                })
                .is_ok();
        }
        started.then_some(sender)
    });
    sender.as_ref().is_some_and(|s| s.try_send(task).is_ok())
}

#[derive(Clone)]
struct Artwork {
    program: PathBuf,
    started: Instant,
    texture: Arc<OnceLock<Option<TextureHandle>>>,
}

/// Request a program's native artwork without blocking the calling thread.
/// Pass the executable or application path, or a Linux icon name. Call for
/// visible rows on each paint. Returns None while pending or if unavailable.
/// The owning viewport repaints when the result arrives.
pub fn program_icon(ctx: &Context, program: &Path) -> Option<TextureHandle> {
    static ICONS: Queue = OnceLock::new();
    if program.as_os_str().is_empty() {
        return None;
    }
    let id = Id::new("contextwiz-program-icons");
    let mut launch = false;
    let entry = ctx.data_mut(|data| {
        let cache = data.get_temp_mut_or_default::<VecDeque<Artwork>>(id);
        if let Some(i) = cache.iter().position(|item| item.program == program)
            && let Some(item) = cache.remove(i)
        {
            let ttl = match item.texture.get() {
                Some(Some(_)) => 300,
                _ => 15,
            };
            if item.started.elapsed() < Duration::from_secs(ttl) {
                cache.push_front(item.clone());
                return item;
            }
        }
        let item = Artwork {
            program: program.to_owned(),
            started: Instant::now(),
            texture: Arc::default(),
        };
        launch = true;
        cache.truncate(127);
        cache.push_front(item.clone());
        item
    });
    if launch {
        let request = entry.clone();
        let repaint = ctx.clone();
        let viewport = ctx.viewport_id();
        let job = move || {
            if Arc::strong_count(&request.texture) == 1 {
                return;
            }
            let image = std::panic::catch_unwind(|| load(&request.program))
                .ok()
                .flatten();
            let texture = image.map(|pixels| {
                repaint.load_texture("contextwiz-program", pixels, egui::TextureOptions::LINEAR)
            });
            let _ = request.texture.set(texture);
            repaint.request_repaint_of(viewport);
        };
        if !enqueue(&ICONS, "contextwiz-artwork", Box::new(job)) {
            // A full queue is temporary. Let the next paint retry this row.
            ctx.data_mut(|d| {
                d.get_temp_mut_or_default::<VecDeque<Artwork>>(id)
                    .retain(|a| !Arc::ptr_eq(&a.texture, &entry.texture));
            });
        }
    }
    entry.texture.get().cloned().flatten()
}

#[cfg(target_os = "linux")]
use linux::load;
#[cfg(target_os = "macos")]
use macos::load;
#[cfg(windows)]
use windows::load;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn load(_: &Path) -> Option<egui::ColorImage> {
    None
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn png(bytes: &[u8]) -> Option<egui::ColorImage> {
    use image::{ImageFormat, ImageReader, Limits};
    let mut reader = ImageReader::with_format(std::io::Cursor::new(bytes), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.thumbnail_exact(32, 32).into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([32, 32], &image))
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
mod discovery;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use discovery::installed;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn visible_icon(ui: &egui::Ui, program: &Path) -> Option<TextureHandle> {
    let next = ui.next_widget_position();
    let row = egui::Rect::from_min_size(
        next,
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y.max(25.0)),
    );
    if !ui.is_rect_visible(row) {
        return None;
    }
    program_icon(ui.ctx(), program)
}
