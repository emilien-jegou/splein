// Single responsibility: Tests for the presence DSL hooks.

use super::super::imports::ChildSegment;
use super::super::imports::Mode;
use super::super::imports::{Engine, FrameReport, Key, Position, Transform};
use super::super::presence_exit::{Base, ExitRun};
use super::*;
use std::rc::Rc;

#[test]
fn the_exit_grammar_parses_pairs_and_refuses_garbage() {
    let decl = ExitDeclaration::parse("opacity 0 y -20", Transition::ease(0.2).out_cubic())
        .expect("valid pairs parse");
    assert_eq!(decl.targets.opacity, Some(0.0));
    assert_eq!(decl.targets.y, Some(-20.0));
    assert_eq!(decl.targets.x, None);
    assert!(ExitDeclaration::parse("opacity", Transition::ease(0.2).out_cubic()).is_none());
    assert!(ExitDeclaration::parse("opacity gone", Transition::ease(0.2).out_cubic()).is_none());
    assert!(ExitDeclaration::parse("spin 5", Transition::ease(0.2).out_cubic()).is_none());
    assert!(ExitDeclaration::parse("", Transition::ease(0.2).out_cubic()).is_none());
}

#[test]
fn the_grammar_takes_timing_words() {
    let decl = ExitDeclaration::parse(
        "opacity 0 y 20 ease 0.4 out stagger 0.05",
        Transition::ease(0.2),
    )
    .expect("timing words parse");
    assert_eq!(decl.targets.y, Some(20.0));
    match decl.transition.mode() {
        Mode::Timed(tween) => {
            assert_eq!(tween.duration, 0.4);
            assert_eq!(tween.ease, Ease::OutCubic);
        }
        Mode::Spring(_) => panic!("ease word overrides the transition"),
    }
    assert_eq!(decl.stagger, Some(0.05));
    // The bare ease word keeps the linear curve.
    let bare = ExitDeclaration::parse("opacity 1 ease 0.5", Transition::ease(0.2))
        .expect("bare ease parses");
    match bare.transition.mode() {
        Mode::Timed(tween) => assert_eq!(tween.ease, Ease::Linear),
        Mode::Spring(_) => panic!(),
    }
    // Unknown timing words invalidate the whole declaration.
    assert!(ExitDeclaration::parse("ease 0.3 sideways", Transition::ease(0.2)).is_none());
    assert!(ExitDeclaration::parse("stagger", Transition::ease(0.2)).is_none());
}

#[test]
fn the_enter_run_glide_starts_at_the_target_and_lands_at_the_base() {
    let decl = ExitDeclaration::parse("opacity 0 y 20", Transition::ease(0.2)).unwrap();
    let mut run = ExitRun::start_entered()
        .transition(decl.transition)
        .targets(decl.targets)
        .base(Base::default())
        .stagger_secs(0.0)
        .call();
    assert_eq!(run.alpha(), Some(0.0), "frame 0 is the declared from-state");
    assert_eq!(run.offset().1, Some(20.0));
    run.advance(0.1);
    assert!((run.alpha().unwrap() - 0.5).abs() < 1e-4);
    assert!((run.offset().1.unwrap() - 10.0).abs() < 1e-2);
    assert!(run.advance(0.1), "done at 0.2s");
    assert_eq!(run.alpha(), Some(1.0), "lands at the base");
    assert_eq!(run.offset().1, Some(0.0));
}

#[test]
fn stagger_delays_the_run() {
    let decl = ExitDeclaration::parse("opacity 0", Transition::ease(0.2)).unwrap();
    let mut run = ExitRun::start_entered()
        .transition(decl.transition)
        .targets(decl.targets)
        .base(Base::default())
        .stagger_secs(0.1)
        .call();
    run.advance(0.05);
    assert_eq!(run.alpha(), Some(0.0), "still held at the from-value");
    run.advance(0.05);
    assert!((run.alpha().unwrap() - 0.0).abs() < 1e-4, "just starting");
    run.advance(0.1);
    assert!(run.advance(0.1), "lands after delay + duration");
    assert_eq!(run.alpha(), Some(1.0));
}

#[test]
fn the_run_glides_from_the_sit_value_and_lands_on_the_target() {
    let mut run = ExitRun::start(
        Transition::ease(0.2),
        ExitTargets {
            opacity: Some(0.0),
            x: None,
            y: Some(-40.0),
            scale: None,
        },
        Base::default(),
    );
    assert_eq!(run.alpha(), Some(1.0));
    run.advance(0.1);
    assert!(
        (run.alpha().unwrap() - 0.5).abs() < 1e-4,
        "halfway at half time"
    );
    assert!((run.offset().1.unwrap() + 20.0).abs() < 1e-2);
    assert!(!run.advance(0.05), "not done at 0.15s of 0.2s");
    assert!(run.advance(0.1), "done at 0.25s");
    assert_eq!(run.alpha(), Some(0.0));
    assert!((run.offset().1.unwrap() + 40.0).abs() < 1e-4);
}

thread_local! {
    static EXIT_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// A 100x100 group with every field at its default except the three a presence probe names. One
/// literal, parameterised: a nested case is then one call, not a second copy of thirty fields.
fn group_def(
    key: Option<&str>,
    exit: Option<ExitDeclaration>,
    child_segments: Vec<ChildSegment>,
) -> crate::dsl::ContainerDef {
    crate::dsl::ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: key.map(Key::from),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(100.0),
        )),
        height: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(100.0),
        )),
        transform: Transform::IDENTITY,
        paint: Default::default(),
        layout: Default::default(),
        padding: Default::default(),
        clip: Default::default(),
        is_overlay: false,
        has_layer: false,
        scrollable: false,
        overscroll: 0.0,
        enter: None,
        scroll_timeline: None,
        layout_id: None,
        layout_motion: None,
        exit,
        isolate_children: false,
        disabled: false,
        selected: false,
        aspect_ratio: None,
        presence: Default::default(),
        visible: true,
        hit_test: Default::default(),
        activation: Default::default(),
        cursor: None,
        accessibility: crate::a11y::Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments,
        axes: None,
    }
}

fn exit_of(spec: &str, secs: f32) -> Option<ExitDeclaration> {
    ExitDeclaration::parse(spec, Transition::ease(secs).out_cubic())
}

fn leaver_element() -> Element {
    Element::new(group_def(
        Some("leaver"),
        EXIT_TEST
            .with(|e| e.get())
            .then(|| exit_of("opacity 0 y -20", 0.2).unwrap()),
        Vec::new(),
    ))
}

fn leaver_engine() -> (Engine, Signal<bool>) {
    let mut engine = Engine::headless(400, 300);
    let on = engine.signal(true);
    let watched = on;
    let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
        if watched.get() {
            vec![leaver_element()]
        } else {
            vec![]
        }
    }))];
    let bindings = crate::tree::binding::DynamicBindings {
        children: Some(segments.clone()),
        ..Default::default()
    };
    let root = Element::new(crate::dsl::ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: None,
        providers: Vec::new(),
        core: Default::default(),
        width: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(400.0),
        )),
        height: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(300.0),
        )),
        transform: Transform::IDENTITY,
        paint: Default::default(),
        layout: Default::default(),
        padding: Default::default(),
        clip: Default::default(),
        is_overlay: false,
        has_layer: false,
        scrollable: false,
        overscroll: 0.0,
        enter: None,
        exit: None,
        scroll_timeline: None,
        layout_id: None,
        layout_motion: None,
        isolate_children: false,
        disabled: false,
        selected: false,
        aspect_ratio: None,
        presence: Default::default(),
        visible: true,
        hit_test: Default::default(),
        activation: Default::default(),
        cursor: None,
        accessibility: crate::a11y::Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        child_segments: segments,
        bindings,
        axes: None,
    });
    engine.mount(root);
    engine.frame();
    (engine, on)
}

#[test]
fn a_removed_child_without_exit_purges_immediately() {
    EXIT_TEST.with(|e| e.set(false));
    let (mut engine, on) = leaver_engine();
    on.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("leaver")).is_none(),
        "gone without exit"
    );
    EXIT_TEST.with(|e| e.set(true));
}

#[test]
fn a_removed_child_with_an_exit_stays_mounted_then_purges() {
    let (mut engine, on) = leaver_engine();
    assert!(engine.rect(Key::from("leaver")).is_some(), "mounted");
    on.set(false);
    engine.advance(1.0 / 60.0);
    let FrameReport { .. } = engine.frame();
    assert!(
        engine.rect(Key::from("leaver")).is_some(),
        "kept mounted while the exit runs"
    );
    // Half a second of frames: the 0.2s exit must have landed and purged.
    for _ in 0..30 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("leaver")).is_none(),
        "purged once the exit reported done"
    );
}

#[test]
fn a_reentry_revives_the_leaver_instead_of_purging_it() {
    // The flip: removed, kept as a leaver, then taken back before the run lands. Reuse is the
    // only way a removal is undone, so it is the only place the revival can be missed — and when
    // it is, the run survives the re-entry and the presence step purges a live child.
    let (mut engine, on) = leaver_engine();
    on.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("leaver")).is_some(),
        "kept mounted while the exit runs"
    );
    on.set(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    // Well past the 0.2s exit: the run was cancelled, so nothing may purge the child.
    for _ in 0..30 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("leaver")).is_some(),
        "a re-entered child outlives the run its re-entry cancelled"
    );
}

#[test]
fn a_departure_is_inherited_and_the_purge_waits_for_the_subtree() {
    // The outer box declares no motion at all; the departure is the inner element's, declared in
    // the body — the case a component that animates itself out is made of. The outer run lands at
    // 120 ms and the inner one at 200 ms, so for 80 ms the subtree is the only thing still
    // departing, and the purge has to wait for it.
    let mut engine = Engine::headless(400, 300);
    let on = engine.signal(true);
    let watched = on;
    let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
        if watched.get() {
            vec![Element::new(group_def(
                Some("outer"),
                exit_of("opacity 0", 0.12),
                vec![ChildSegment::Static(vec![Element::new(group_def(
                    Some("inner"),
                    exit_of("opacity 0", 0.2),
                    Vec::new(),
                ))])],
            ))]
        } else {
            vec![]
        }
    }))];
    let root = Element::new(crate::dsl::ContainerDef {
        camera: None,
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        bindings: crate::tree::binding::DynamicBindings {
            children: Some(segments.clone()),
            ..Default::default()
        },
        child_segments: segments,
        ..group_def(None, None, Vec::new())
    });
    engine.mount(root);
    engine.frame();
    assert!(engine.rect(Key::from("inner")).is_some(), "mounted");

    on.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    // 150 ms: the outer run has landed, the inner one has not. Both boxes are still there.
    for _ in 0..9 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("inner")).is_some(),
        "the inner run outlives the outer one instead of being truncated by its purge"
    );
    // 250 ms: the inner one has landed too, so the whole subtree is gone — purged once.
    for _ in 0..12 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(engine.rect(Key::from("inner")).is_none(), "inner purged");
    assert!(engine.rect(Key::from("outer")).is_none(), "outer purged");
}
