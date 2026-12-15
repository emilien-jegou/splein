// Responsibility: Proof that a phase's `scale` axis is drawn about the box's own centre and lands
// at the box's own size.

use super::super::imports::Transform;
use super::super::presence_exit::{Base, ExitRun};
use super::{ExitDeclaration, Transition};

/// A box 100 wide and 40 tall: a centre offset is then an exact number in an
/// assertion, so a corner origin cannot pass as centred by luck.
fn box_of() -> crate::foundation::ResolvedRect {
    crate::foundation::ResolvedRect {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 40.0,
    }
}

/// A scaled entrance: the box is drawn small at frame 0, grows to its own size,
/// and is scaled about its own centre rather than its corner.
#[test]
fn a_scaled_entrance_grows_from_the_centre() {
    let decl = ExitDeclaration::parse("opacity 0 scale 0.9", Transition::ease(0.2))
        .expect("a scaled entrance parses");
    assert_eq!(decl.targets.scale, Some(0.9));
    let mut run = ExitRun::start_entered()
        .transition(decl.transition)
        .targets(decl.targets)
        .base(Base::default())
        .stagger_secs(0.0)
        .call();
    assert_eq!(run.scale(), Some(0.9), "frame 0 is the declared size");
    let rect = box_of();
    let transform = run.paint(rect).1.expect("the scale is painted");
    assert!((transform.a - 0.9).abs() < 1e-4, "a = {}", transform.a);
    // Scaled about the centre: the left edge moves in by 5% of the width.
    assert!((transform.tx - 5.0).abs() < 1e-4, "tx = {}", transform.tx);
    assert!(run.advance(0.2), "lands at the transition's duration");
    assert_eq!(run.scale(), Some(1.0), "lands at the box's own size");
    assert_eq!(
        run.paint(rect).1,
        Some(Transform::IDENTITY),
        "a landed scale is the identity: the box is drawn at its own size"
    );
}
