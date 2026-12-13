// Responsibility: What a fake host is asked for and what it handed out — the frames a surface took, and the record a test reads.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use super::imports::*;
use super::{Backend, BackendStartupInfo, Present, PresentOutcome, PresentReport};

/// Frames each fake rasterizer was handed, by surface.
///
/// A `static` because a backend factory is a plain `fn` with nowhere to keep state, and per surface
/// because two tests run at once in one process: a single counter would let one test read the other's
/// frames and call it proof.
fn presented() -> &'static Mutex<Vec<(SurfaceId, usize)>> {
    static PRESENTED: OnceLock<Mutex<Vec<(SurfaceId, usize)>>> = OnceLock::new();
    PRESENTED.get_or_init(|| Mutex::new(Vec::new()))
}

/// How many frames the fake rasterizer on `surface` presented.
pub(super) fn frames_on(surface: SurfaceId) -> usize {
    let Ok(frames) = presented().lock() else {
        return 0;
    };
    frames
        .iter()
        .find(|(id, _)| *id == surface)
        .map_or(0, |(_, count)| *count)
}

/// Records one frame for `surface`.
fn note_frame(surface: SurfaceId) {
    let Ok(mut frames) = presented().lock() else {
        return;
    };
    match frames.iter_mut().find(|(id, _)| *id == surface) {
        Some((_, count)) => *count += 1,
        None => frames.push((surface, 1)),
    }
}

/// A rasterizer that rasterizes nothing.
///
/// Presenting is where a device would be, and the loop's job is to call it once per due frame — so a
/// counter here is the whole proof that a frame travelled the real path.
struct FakeBackend {
    surface: SurfaceId,
}

impl Backend for FakeBackend {
    fn resize(&mut self, _width: u32, _height: u32) {}

    fn tag(&self) -> &'static str {
        "fake"
    }

    fn startup_info(&self) -> BackendStartupInfo {
        BackendStartupInfo {
            renderer: self.tag().to_owned(),
            ..BackendStartupInfo::default()
        }
    }

    fn present(&mut self, _frame: Present<'_>) -> Result<PresentOutcome, BackendError> {
        note_frame(self.surface);
        Ok(PresentOutcome::Presented(PresentReport::default()))
    }
}

/// The backend factory the boot calls.
pub(super) fn factory(
    surface: Arc<dyn Surface>,
    _width: u32,
    _height: u32,
) -> Result<Box<dyn Backend>, BackendError> {
    Ok(Box::new(FakeBackend {
        surface: surface.id(),
    }))
}

/// Everything a test reads after a run, held once and shared with the host.
///
/// One `Rc` rather than nine handles threaded through two types: what the loop did is one record of
/// it, and the host only ever appends to it.
#[derive(Default)]
pub(super) struct Records {
    /// Every surface the host handed out, in open order — a window, then its popups.
    pub(super) opened: RefCell<Vec<SurfaceId>>,
    /// The arcs themselves, so a test can ask afterwards whether the loop let a surface go.
    pub(super) surfaces: RefCell<Vec<Arc<dyn Surface>>>,
    /// Every popup the loop asked this host for, in the order it asked.
    pub(super) popups: RefCell<Vec<PopupRequest>>,
    /// Whether the loop asked to exit.
    pub(super) exited: AtomicBool,
    /// How often a worker woke the loop. An `Arc` because the waker a host hands out is `'static`.
    pub(super) woke: Arc<AtomicUsize>,
    /// The last wake handle the loop asked this host for, so a test can pull it afterwards.
    pub(super) handed: RefCell<Option<Waker>>,
    /// Every sleep the loop asked for.
    pub(super) slept: RefCell<Vec<Option<Instant>>>,
    /// How many times an app was told a popup was dismissed from outside.
    pub(super) dismissed: Arc<AtomicUsize>,
}

