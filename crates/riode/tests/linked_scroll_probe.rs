// Responsibility: Gate that one scroll handle drives more than one viewport — what a table with a frozen header and column needs.

//! `missing-features.md` lists a data grid as a component every app writes, and says the layout for one
//! already exists (grid tracks, `at`/`span`, `ScrollTrack`). The fact that decides whether it exists at
//! all is a different one: can *several* viewports show one offset? A table is exactly that — the header
//! scrolls sideways with the body, the first column scrolls down with the body, and the corner moves not
//! at all. Three viewports, two channels.
//!
//! The witness is the compiled scene. A viewport translates its content group by a transform, so each
//! content box is placed with the translation its viewport applied. If the header's `ty` is not zero, the
//! header is scrolling vertically; if the column's `tx` is not zero, it is not frozen. Either one is the
//! bug this file exists to catch, and neither is visible from the handle's own signals — those say what
//! the physics believes, not what the frame drew.
//!
//! Written from outside the crates, deliberately: the surface under test is `riode::prelude::*`, and a
//! capability only an internal test can reach is not one an app has.

use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::{
    chunk_base, lower_chunk, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// The probe's grip on the shared handle: `use_scroll` returns to the view, not to the test.
    static HANDLE: RefCell<Option<ScrollHandle>> = const { RefCell::new(None) };
}

/// The views under test, in a module of their own: a `#[component]` publishes a dispatch macro named
/// after the function, so a second one in the same scope collides with the first.
mod table {
    use super::*;

    /// Two horizontal viewports over one handle: the header and the body. Both contents are 800 wide
    /// over a 400 viewport, so one travel range describes both and the question is only whether the
    /// second viewport reads the channel the first one moves.
    ///
    /// `handle={x.clone()}` twice, not `handle=x`: the prop takes the handle by value, so the second
    /// binding is a clone — and the clone shares the channels, which is where the offset lives. That is
    /// the whole mechanism a table leans on, and it is one word at the call site.
    #[component]
    pub fn Split() -> impl IntoElement {
        let x = use_scroll(0.0);
        HANDLE.with(|slot| *slot.borrow_mut() = Some(x.clone()));
        view! {
            <col w=400.0 h=200.0>
                <scroll axis="x" w=400.0 h=40.0 handle={x.clone()}>
                    <g w=800.0 h=40.0 fill="#FF0000" />
                </scroll>
                <scroll axis="x" w=400.0 h=160.0 handle={x.clone()}>
                    <g w=800.0 h=160.0 fill="#00FF00" />
                </scroll>
            </col>
        }
    }

    /// The four quadrants of a table, three viewports deep: a corner that never moves, a header that
    /// moves sideways only, a first column that moves down only, and a body that does both.
    ///
    /// One handle for all three, because the two channels are the two relationships: the header shares
    /// `x` with the body, the column shares `y`, and a viewport only ever moves the channels its `axis`
    /// names — so the header's binding cannot write `y` and the column's cannot write `x`. The
    /// corner is a plain box, which is the cheapest way to say "nothing here scrolls".
    #[component]
    pub fn Quadrants() -> impl IntoElement {
        let s = use_scroll(0.0);
        HANDLE.with(|slot| *slot.borrow_mut() = Some(s.clone()));
        view! {
            <col w=1000.0 h=300.0>
                <row h=40.0>
                    <g w=220.0 h=40.0 fill="#000000" />
                    <scroll axis="x" w=780.0 h=40.0 handle={s.clone()}>
                        <g w=1000.0 h=40.0 fill="#FF0000" />
                    </scroll>
                </row>
                <row h=260.0>
                    <scroll axis="y" w=220.0 h=260.0 handle={s.clone()}>
                        <g w=220.0 h=520.0 fill="#00FF00" />
                    </scroll>
                    <scroll axis="both" w=780.0 h=260.0 handle={s.clone()}>
                        <g w=1000.0 h=520.0 fill="#0000FF" />
                    </scroll>
                </row>
            </col>
        }
    }
}

use table::{QuadrantsProps, SplitProps};

/// Every material's translation, in the order the scene drew them.
struct TranslationProbe {
    offsets: Vec<(f32, f32)>,
}

impl SceneSink for TranslationProbe {
    fn push_clip(&mut self, _: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, m: &PlacedMaterial) {
        self.offsets.push((m.transform.tx, m.transform.ty));
    }
    fn glyphs(&mut self, _: &PlacedGlyphs) {}
    fn image(&mut self, _: &PlacedImage) {}
}

/// A mounted frame's translations, plus the handle's own reading.
struct Sample {
    offsets: Vec<(f32, f32)>,
    x: (f32, f32),
    y: (f32, f32),
}

/// Mounts one view at 1000×300, moves the handle, and reports what the frame drew and what the handle
/// says.
///
/// The handle is read *inside* the mount: a `ScrollHandle` names runtime slots, and a slot read after
/// its runtime is dropped is a stale id rather than a number.
fn sample(view: fn(&Cx) -> Element, size: (u32, u32), to: (f32, f32)) -> Sample {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("view", || view(&cx));
    let handle = HANDLE
        .with(|slot| slot.borrow().clone())
        .expect("the view mounted");
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(size.0)
        .height(size.1)
        .call();
    runtime.borrow_mut().end_build_window(true);
    settle(&mut engine);
    handle.x.scroll_to(to.0);
    handle.y.scroll_to(to.1);
    settle(&mut engine);
    let mut probe = TranslationProbe {
        offsets: Vec::new(),
    };
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    Sample {
        offsets: probe.offsets,
        x: (handle.x.offset.get(), handle.x.max.get()),
        y: (handle.y.offset.get(), handle.y.max.get()),
    }
}

/// Three frames: enough for the content to be measured, the range published and the translation applied.
fn settle(engine: &mut Engine) {
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
}

#[test]
fn one_handle_translates_every_viewport_that_binds_it() {
    let s = sample(
        |_| view! { <Split /> }.into_element(),
        (400, 200),
        (80.0, 0.0),
    );
    assert_eq!(
        s.offsets.len(),
        2,
        "expected both contents to paint: {:?}",
        s.offsets
    );
    assert!(
        s.offsets.iter().all(|(tx, _)| (tx + 80.0).abs() < 0.5),
        "the shared offset reached only some viewports: translations were {:?}, expected -80 twice",
        s.offsets
    );
}

#[test]
fn a_shared_handle_reports_the_travel_it_was_given() {
    // What this pins is the *sign and magnitude* a caller reads back, because a header drawn from
    // `offset.map(|o| -o.x)` depends on both.
    let s = sample(
        |_| view! { <Split /> }.into_element(),
        (400, 200),
        (80.0, 0.0),
    );
    assert!(
        (s.x.0 - 80.0).abs() < 0.5,
        "the handle reported {} after a scroll to 80",
        s.x.0
    );
    assert!(
        (s.x.1 - 400.0).abs() < 0.5,
        "800 of content in a 400 viewport allows 400 of travel, not {}",
        s.x.1
    );
}

#[test]
fn a_table_freezes_its_header_and_its_first_column() {
    let s = sample(
        |_| view! { <Quadrants /> }.into_element(),
        (1000, 300),
        (60.0, 120.0),
    );
    // Four painted boxes in layout order: the corner, the header at (220, 0), the first column at
    // (0, 40), the body at (220, 40). A viewport's transform is its content's own origin composed with
    // the scroll translation, so each pair below reads "where the box sits, minus what scrolled it".
    assert_eq!(
        s.offsets.len(),
        4,
        "expected four quadrant contents: {:?}",
        s.offsets
    );
    let expected = [(0.0, 0.0), (160.0, 0.0), (0.0, -80.0), (160.0, -80.0)];
    for (i, (seen, want)) in s.offsets.iter().zip(expected).enumerate() {
        assert!(
            (seen.0 - want.0).abs() < 0.5 && (seen.1 - want.1).abs() < 0.5,
            "quadrant {i} was placed at {seen:?}; the table needs {want:?} — the corner must not \
             move, the header must follow the body sideways and not down, and the first column down \
             and not sideways"
        );
    }
}

#[test]
fn the_shared_range_is_the_longest_content() {
    // The body is 520 tall in a 260 viewport and the column is too, so both binders agree on 260. This
    // is the property the composition rests on: a table's quadrants describe the same content, so the
    // one range they publish is not a race between them.
    let s = sample(
        |_| view! { <Quadrants /> }.into_element(),
        (1000, 300),
        (0.0, 120.0),
    );
    assert!(
        (s.y.1 - 260.0).abs() < 0.5,
        "the shared vertical range was {}",
        s.y.1
    );
}
