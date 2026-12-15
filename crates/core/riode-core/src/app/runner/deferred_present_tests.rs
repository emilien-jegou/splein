// Responsibility: Proof that a backend which could not present is asked again — the frame is re-owed,
// and exactly one presentation is recorded once the surface can take it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::frame_flow::present_one;
use super::imports::*;
use crate::app::extension::AppExtension;
use crate::runtime::FrameDiagnostics;
use super::{Backend, BackendStartupInfo, Present, PresentOutcome, PresentReport};

/// A rasterizer with no surface for its first `defer` presents, and one after that.
///
/// The shape of a window whose surface formats are not back yet: `present` is called, nothing is
/// painted, and the display keeps the frame it already had. Presenting is where a device would be, so
/// the call count here is the whole record of what the loop asked for.
struct LateSurface {
    defer: Rc<Cell<u32>>,
    attempts: Rc<Cell<u32>>,
}

impl Backend for LateSurface {
    fn resize(&mut self, _width: u32, _height: u32) {}

    fn tag(&self) -> &'static str {
        "late-surface"
    }

    fn startup_info(&self) -> BackendStartupInfo {
        BackendStartupInfo {
            renderer: self.tag().to_owned(),
            ..BackendStartupInfo::default()
        }
    }

    fn present(&mut self, _frame: Present<'_>) -> Result<PresentOutcome, BackendError> {
        self.attempts.set(self.attempts.get() + 1);
        let deferred = self.defer.get();
        if deferred > 0 {
            self.defer.set(deferred - 1);
            return Ok(PresentOutcome::Deferred);
        }
        Ok(PresentOutcome::Presented(PresentReport::default()))
    }
}

/// Records the `presented` verdict of every frame the loop finished.
///
/// The frame path reports through the extension seam rather than a return value, so this is where a
/// host would learn the same fact — and a deferred frame has to read as *not* presented there, or it
/// counts as a picture on screen that never reached one.
#[derive(Default)]
struct Recorder {
    presented: Rc<RefCell<Vec<bool>>>,
}

impl AppExtension for Recorder {
    fn on_frame(&mut self, diagnostics: &FrameDiagnostics) {
        self.presented.borrow_mut().push(diagnostics.presented);
    }
}

/// A deferred frame is re-owed and not recorded as displayed; the retry is the one that lands.
#[test]
fn a_backend_without_a_surface_is_asked_again_and_records_one_presentation() {
    let defer = Rc::new(Cell::new(1));
    let attempts = Rc::new(Cell::new(0));
    let mut backend = LateSurface {
        defer: Rc::clone(&defer),
        attempts: Rc::clone(&attempts),
    };
    let mut engine = Engine::headless(120, 80);
    engine.mount(Element::empty());
    let recorder = Recorder::default();
    let presented = Rc::clone(&recorder.presented);
    let mut extensions: Vec<Box<dyn AppExtension>> = vec![Box::new(recorder)];

    present_one()
        .engine(&mut engine)
        .backend(&mut backend)
        .extensions(&mut extensions)
        .scale_factor(1.0)
        .call();
    assert_eq!(attempts.get(), 1, "the loop asked the backend to present");
    assert_eq!(
        presented.borrow().as_slice(),
        &[false],
        "a frame that reached no surface must not read as presented"
    );
    assert!(
        engine.present_deferred(),
        "the engine owes the frame again, which is what a host paces on"
    );

    present_one()
        .engine(&mut engine)
        .backend(&mut backend)
        .extensions(&mut extensions)
        .scale_factor(1.0)
        .call();
    assert_eq!(attempts.get(), 2, "the retry is a present of its own");
    assert_eq!(
        presented.borrow().as_slice(),
        &[false, true],
        "one presentation, and it is the retry — not the deferral counted twice"
    );
    assert!(
        !engine.present_deferred(),
        "a landed frame clears the debt"
    );
}

/// The debt is the whole viewport, not the frame's own damage.
///
/// A backend that gave up may already have painted part of its canvas, and its own damage rects do
/// not say where — so the retry has to cover everything. Read here through the public damage ring,
/// which is the thing the renderer consumes.
#[test]
fn the_retry_repaints_the_whole_viewport() {
    let defer = Rc::new(Cell::new(1));
    let attempts = Rc::new(Cell::new(0));
    let mut backend = LateSurface {
        defer: Rc::clone(&defer),
        attempts: Rc::clone(&attempts),
    };
    let mut engine = Engine::headless(120, 80);
    engine.mount(Element::empty());
    let mut extensions: Vec<Box<dyn AppExtension>> = Vec::new();

    present_one()
        .engine(&mut engine)
        .backend(&mut backend)
        .extensions(&mut extensions)
        .scale_factor(1.0)
        .call();
    assert!(engine.present_deferred());
    present_one()
        .engine(&mut engine)
        .backend(&mut backend)
        .extensions(&mut extensions)
        .scale_factor(1.0)
        .call();
    let damage = engine.current_damage();
    assert!(
        damage.rects().iter().any(|rect| rect.x <= 0.0
            && rect.y <= 0.0
            && rect.width >= 120.0
            && rect.height >= 80.0),
        "a deferred frame owes the whole viewport, got {:?}",
        damage.rects()
    );
}
