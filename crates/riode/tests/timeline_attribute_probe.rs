// Responsibility: Proof that `from=` + `timeline=` on the box is the whole scroll-driven motion —
// both literals checked while compiling, one value lowered, no Rust at the call site.

use riode::prelude::*;

/// The pair lowers to the one value the engine reads, with the pose and the band both intact.
#[test]
fn the_two_attributes_lower_to_one_timeline() {
    let def = view! { <g w=200 h=120 from="opacity 0 y 24" timeline="view entry 0% cover 40%" /> }
        .into_def();
    let timeline = def.scroll_timeline.as_ref().expect("the pair declared a motion");
    assert_eq!(timeline.from.opacity, Some(0.0));
    assert_eq!(timeline.from.y, Some(24.0));
    // 40% of the whole crossing, so the motion is complete at four tenths of the travel.
    assert_eq!(timeline.range.at(0.4, 100.0, 300.0), 1.0);
    assert_eq!(timeline.range.at(0.2, 100.0, 300.0), 0.5);
}

/// A box that declares neither is a box that sits where it lands.
#[test]
fn no_declaration_is_no_motion() {
    let def = view! { <g w=200 h=120 /> }.into_def();
    assert!(def.scroll_timeline.is_none());
}

/// The setter is the other spelling of the same pair — `from=`/`timeline=` are not a second
/// mechanism, they are a second way to write it.
#[test]
fn the_setters_lower_what_the_attributes_lower() {
    let declared = view! { <g from="opacity 0" timeline="view entry" /> }.into_def();
    let built = group::build().from("opacity 0").timeline("view entry").into_def();
    assert_eq!(declared.scroll_timeline, built.scroll_timeline);
}

/// Half a declaration is not a declaration, and `view!` refuses it at the literal — `from=` with
/// no band never compiles, so this test can only reach the half-declaration through the hand-built
/// element. That path drops it rather than animating something nobody asked for, because a box
/// that silently does nothing is the hardest bug to see.
#[test]
fn a_pose_without_a_band_lowers_to_nothing() {
    let def = group::build().from("opacity 0").into_def();
    assert!(def.scroll_timeline.is_none());
}
