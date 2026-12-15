// Responsibility: Audit that every conditional (`*_when`) group setter exists, and prove a false
// condition leaves the layout alone.

//! The schema marks a group property `GATED` when it can be applied under a runtime condition, and
//! that is the whole answer: the arm *is* the plain assignment taken under `GroupElement::gated`, so
//! there is one door and no `*_when` twin. Nothing in the build notices when a name loses the flag —
//! the attribute simply stops being accepted conditionally, quietly — so every gated setter is called
//! here on one builder: removing one is a compile error.
//!
//! The second half is the other direction. A conditional setter that applied its argument
//! unconditionally would pass the audit above and still be wrong, so a `never`-conditioned clip is
//! read back out of the compiled scene and must push no scissor at all.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{
    Alignment, Anchor, Distribution, Pack, Place, Size, Track, Transform, Wrap,
};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::command::SceneCommand;
use riode_primitives::group::{group, GroupElement};

fn always() -> bool {
    true
}

fn never() -> bool {
    false
}

/// One call per schema-`GATED` group property. `prop_when` is generic over user props, so it is not
/// a schema property and is not enumerated here.
fn every_conditional_setter() -> GroupElement {
    group()
        .gated(always, |g| g.w(Size::Fixed(320.0)))
        .gated(always, |g| g.h(Size::Fixed(180.0)))
        .gated(always, |g| g.x(4.0))
        .gated(always, |g| g.y(8.0))
        .gated(always, |g| g.z(2))
        .gated(always, |g| {
            g.transform(Transform::from_translation(1.0, 0.0))
        })
        .gated(always, |g| g.visible(true))
        .gated(always, |g| g.clip(true))
        .gated(always, |g| g.clip_x(true))
        .gated(always, |g| g.clip_y(true))
        .gated(always, |g| g.is_overlay(true))
        .gated(always, |g| g.absolute(true))
        .gated(always, |g| {
            g.position(riode_core::foundation::Position::Absolute)
        })
        .gated(always, |g| g.anchor(Anchor::Center))
        .gated(always, |g| g.aspect_ratio(1.5))
        .gated(always, |g| g.isolate_children(true))
        .gated(always, |g| g.scrollable(true))
        .gated(always, |g| g.scroll_offset_x(12.0))
        .gated(always, |g| g.scroll_offset_y(24.0))
        .gated(always, |g| g.overscroll(40.0))
        .gated(always, |g| g.wrap(Wrap::Auto))
        .gated(always, |g| g.pack(Pack::Masonry))
        .gated(always, |g| g.col())
        .gated(always, |g| g.row())
        .gated(always, |g| {
            g.place(Place::single("center").expect("center parses"))
        })
        .gated(always, |g| g.justify(Distribution::SpaceBetween))
        .gated(always, |g| g.items(Alignment::Stretch))
        .gated(always, |g| g.self_align(Alignment::End))
        .gated(always, |g| g.self_justify(Alignment::End))
        .gated(always, |g| g.self_place(Alignment::End))
        .gated(always, |g| g.cols(3u32))
        .gated(always, |g| g.rows(3u32))
        .gated(always, |g| g.auto_cols(Track::Fixed(240.0)))
        .gated(always, |g| g.auto_rows(Track::Fixed(160.0)))
        .gated(always, |g| g.content(Distribution::SpaceBetween))
        .gated(always, |g| g.gap(6.0))
        .gated(always, |g| g.gap_x(6.0))
        .gated(always, |g| g.gap_y(6.0))
        .gated(always, |g| g.p(10.0))
        .gated(always, |g| g.px(10.0))
        .gated(always, |g| g.py(10.0))
        .gated(always, |g| g.pt(10.0))
        .gated(always, |g| g.pb(10.0))
        .gated(always, |g| g.pl(10.0))
        .gated(always, |g| g.pr(10.0))
        .gated(always, |g| g.m(10.0))
        .gated(always, |g| g.mx(10.0))
        .gated(always, |g| g.my(10.0))
        .gated(always, |g| g.mt(10.0))
        .gated(always, |g| g.mb(10.0))
        .gated(always, |g| g.ml(10.0))
        .gated(always, |g| g.mr(10.0))
}

/// How many clips the compiled scene pushes for a group configured by `configure`.
fn clip_pushes(condition: impl Fn() -> bool + 'static) -> usize {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .col()
            .w(Size::Fixed(240.0))
            .h(Size::Fixed(120.0))
            .child(
                group()
                    .w(Size::Fixed(200.0))
                    .h(Size::Fixed(40.0))
                    .gated(condition, |g| g.clip(true))
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(240)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut count = 0;
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if matches!(command, SceneCommand::PushClip { .. }) {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn every_schema_conditional_group_property_has_a_when_setter() {
    let mut element = every_conditional_setter();
    element = element.gated(never, |g| g.visible(false));
    let _ = element.into_element();
}

#[test]
#[should_panic(expected = "applied an arm without consulting the gate")]
fn an_arm_that_ignores_its_condition_is_refused() {
    // The other half of the same fact: a setter that writes its value without asking the gate would
    // apply an arm whose condition is false, and nothing downstream could tell. `gated` compares the
    // read count before and after the arm, so the mistake is a failed assertion at build time rather
    // than an arm that stands for the life of the page.
    let _ = group().gated(never, |g| g);
}

#[test]
fn the_audit_list_is_as_long_as_the_schema() {
    // Two facts have to agree: the table says which names may be written under `if`, and this file is
    // the only place every one of their setters is called. `gated()` now asserts that each setter
    // *composes* its arm, so the audit covers behaviour; this covers coverage — a row added without a
    // line here would otherwise leave the new setter untested and silent.
    let schema = riode_vocabulary::gated_names().count();
    // `w` and `h` answer through `size()`, not through a table row: their setters compose their arm
    // like every other name and are called in the same list.
    assert_eq!(
        schema + 2,
        52,
        "the schema's gated names plus the two sizes are the 52 lines of \
         `every_conditional_setter` — if this fails, add the new name there"
    );
}

#[test]
fn a_false_condition_leaves_the_layout_alone() {
    assert_eq!(
        clip_pushes(always),
        1,
        "a true condition has to reach the layout"
    );
    assert_eq!(
        clip_pushes(never),
        0,
        "a false condition has to be inert, or every `*_when` is a lie"
    );
}
