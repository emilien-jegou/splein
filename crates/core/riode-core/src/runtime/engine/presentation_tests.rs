// Responsibility: Proof that a deferred frame is owed again — the whole viewport of it — and that the
// flag which says so belongs to the frame that reported it.

use super::Engine;
use super::super::incident::serial;

/// An engine with an empty tree, which is enough: nothing in this file reads the tree.
fn engine() -> Engine {
    let mut engine = Engine::headless(120, 80);
    engine.mount(super::super::super::dsl::Element::empty());
    engine.advance(1.0 / 60.0);
    engine
}

#[test]
fn a_frame_reports_no_deferral_until_one_happens() {
    let _serial = serial();
    let mut engine = engine();
    engine.frame();
    assert!(!engine.present_deferred());
}

#[test]
fn a_deferred_present_is_reported_until_the_next_frame() {
    let _serial = serial();
    let mut engine = engine();
    engine.frame();
    engine.defer_present();
    assert!(engine.present_deferred());
    // The flag belongs to the frame that reported it; the frame after it says for itself.
    engine.frame();
    assert!(!engine.present_deferred());
}

#[test]
fn a_deferred_present_owes_the_whole_viewport_again() {
    let _serial = serial();
    let mut engine = engine();
    engine.frame();
    engine.defer_present();
    // One frame later, the repaint has to cover everything: a backend that deferred may already
    // have painted part of its canvas before it gave up, and its own damage rects do not say where.
    engine.frame();
    let damage = engine.current_damage();
    let viewport = damage
        .rects()
        .iter()
        .any(|rect| rect.x <= 0.0 && rect.y <= 0.0 && rect.width >= 120.0 && rect.height >= 80.0);
    assert!(
        viewport,
        "a deferred frame owes the whole viewport, got {:?}",
        damage.rects()
    );
}
