// Responsibility: Pins the one value channel — every widened prop takes a literal and a signal, and
// a signal's value is the value that lands.

//! `fill=0xE2E5EC` painted and `fill={ink}` did not, because a slot's literal door and its live door
//! were written in two places and one of them was forgotten. The doors are generated together now
//! (`riode_core::impl_live_prop!`), and this file is the audit that keeps them that way.
//!
//! Two halves, because a passing compile is not a passing value. The first walks the widened setters
//! with a `Signal` in hand: a prop that loses its live door stops compiling here rather than quietly
//! waiting for an author to ask "can I use a signal?" and find out at the call site. The second reads
//! the built value back, so a door that accepts a signal and never evaluates it is caught too — the
//! failure that motivated the sweep in the first place was not a type error, it was a prop that took
//! the signal and painted nothing.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::a11y::Role;
use riode_core::foundation::path::PathData;
use riode_core::foundation::{Chain, Color, ImageFit};
use riode_core::input::{CursorIcon, HitTest};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::scene::image::ImageSource;
use riode_core::tree::PrimitiveDirt;
use riode_primitives::config::ImageConfig;
use riode_primitives::group::group;
use riode_primitives::image::{ImageData, image};
use riode_primitives::primitives::Fill;
use riode_primitives::scroll::{ScrollSnap, ScrollerStyle, TrackClick};
use riode_primitives::text::text;
use riode_primitives::vector as vec;

type Runtime = Rc<RefCell<ReactiveRuntime>>;

fn runtime() -> Runtime {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// One `Signal` per slot shape, so the element below states each prop once.
struct Live {
    flag: Signal<bool>,
    count: Signal<i32>,
    width: Signal<f32>,
    ink: Signal<Fill>,
    /// A `Chain` slot: the scrollbar's thumb is a *pipeline*, not a paint, so a signal standing in
    /// for one is a `Signal<Chain>` — the shape the umbrella prop has to accept as well.
    chain: Signal<Chain>,
    role: Signal<Role>,
    cursor: Signal<CursorIcon>,
    hit: Signal<HitTest>,
    snap: Signal<ScrollSnap>,
    bar: Signal<ScrollerStyle>,
    track: Signal<TrackClick>,
    name: Signal<String>,
}

fn live(rt: &Runtime) -> Live {
    Live {
        flag: Signal::new(Rc::clone(rt), true),
        count: Signal::new(Rc::clone(rt), 2),
        width: Signal::new(Rc::clone(rt), 120.0),
        ink: Signal::new(Rc::clone(rt), Fill::solid(Color::hex(0xE2E5EC))),
        chain: Signal::new(Rc::clone(rt), Chain::empty()),
        role: Signal::new(Rc::clone(rt), Role::Button),
        cursor: Signal::new(Rc::clone(rt), CursorIcon::Pointer),
        hit: Signal::new(Rc::clone(rt), HitTest::Opaque),
        snap: Signal::new(Rc::clone(rt), ScrollSnap::Center),
        bar: Signal::new(Rc::clone(rt), ScrollerStyle::Overlay),
        track: Signal::new(Rc::clone(rt), TrackClick::Spot),
        name: Signal::new(Rc::clone(rt), String::from("Save")),
    }
}

/// The compile door. Every widened setter, each written with a `Signal`; nothing is asserted, because
/// the file compiling is the assertion. A prop that drops its live door takes this function with it.
#[test]
fn every_widened_group_prop_takes_a_signal() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);
    let l = live(&rt);

    let _ = group()
        .clip(l.flag)
        .clip_x(l.flag)
        .clip_y(l.flag)
        .disabled(l.flag)
        .selected(l.flag)
        .scrollable(l.flag)
        .visible(l.flag)
        .cursor(l.cursor)
        .hit_test(l.hit)
        .role(l.role)
        .label(l.name)
        .tab_index(l.count)
        .min_w(l.width)
        .max_w(l.width)
        .min_h(l.width)
        .max_h(l.width)
        .w(l.width)
        .h(l.width)
        .p(l.width)
        .gap(l.width)
        .z(l.count)
        .snap_offset(l.width)
        .scrollbar(l.bar)
        .snap(l.snap)
        .track_click(l.track)
        .thumb_fill(l.chain);
}

/// The value half, on the group: an a11y fact written with a signal is announced from the signal's
/// value, not from the prop's default. `settled_accessibility` is the one fold both the builder and
/// the def read, so this is also the check that the fold is not bypassed on one of the two paths.
#[test]
fn a_live_a11y_fact_is_announced_from_its_signal() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);
    let cx = Cx::new(Rc::clone(&rt));
    let l = live(&rt);

    let def = cx.enter_keyed("live-a11y", || {
        group()
            .role(l.role)
            .label(l.name)
            .tab_index(l.count)
            .disabled(l.flag)
            .into_def()
    });

    assert_eq!(def.accessibility.role, Some(Role::Button));
    assert_eq!(def.accessibility.label.as_deref(), Some("Save"));
    assert_eq!(def.accessibility.tab_index, Some(2));
    assert!(def.accessibility.state.disabled);
}

/// The same for a run: `z` is a prop now, and a live one is bound as well as read — the node's depth
/// is restated on a drain, so accepting the signal without the binding would paint the built level
/// forever.
#[test]
fn a_live_text_depth_is_read_and_bound() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);
    let cx = Cx::new(Rc::clone(&rt));
    let depth = Signal::new(Rc::clone(&rt), 7);

    let def = cx.enter_keyed("live-z", || text("deep").z(depth).into_leaf());

    assert_eq!(def.props.core.z, 7, "the first style is the signal's value");
    assert!(
        def.bindings.z_index.is_some(),
        "a live depth restates instead of freezing at the built level"
    );
    depth.set(9);
    let restated = def.bindings.z_index.as_ref().expect("bound")();
    assert_eq!(restated, 9, "the binding follows the signal");
}

/// The viewport words, read through the accessors the assembly itself uses. These are read once at
/// assembly rather than per frame, so the assertion is on the accessor rather than on a scene: what
/// this pins is that a signal reaches the value the assembly sees.
#[test]
fn the_viewport_words_evaluate_their_signal() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);
    let l = live(&rt);

    let element = group()
        .snap_offset(l.width)
        .scrollbar(l.bar)
        .snap(l.snap)
        .track_click(l.track)
        .thumb_fill(l.chain);
    let options = element.viewport.as_ref().expect("a viewport was stated");

    assert_eq!(options.snap_padding(), 120.0);
    assert_eq!(options.scroller_style(), ScrollerStyle::Overlay);
    assert_eq!(options.snap_mode(), ScrollSnap::Center);
    assert_eq!(options.track_click(), TrackClick::Spot);
    assert!(options.thumb_ink().is_some());

    // And the signal is the authority, not a value captured when the prop was written.
    l.bar.set(ScrollerStyle::Always);
    assert_eq!(options.scroller_style(), ScrollerStyle::Always);
}

/// The media leaves, compile half. `<svg>` and `<video>` are the same leaf behind their own tags, so
/// one builder states the door for all three.
///
/// `src` is in the set for the reason the roadmap item once doubted: a source is identity, so its live
/// form is read at build rather than drained, and the signal lands on the field the leaf carries.
#[test]
fn the_media_leaf_takes_a_signal() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);
    let fit = Signal::new(Rc::clone(&rt), ImageFit::Contain);
    let ink = Signal::new(Rc::clone(&rt), Color::hex(0x00FF00));
    let still = Signal::new(Rc::clone(&rt), ImageSource::from_rgba8(1, 1, vec![0u8, 0, 0, 255]));

    let leaf = image(ImageData::default()).fit(fit).tint(ink).src(still);
    assert!(
        matches!(leaf.source.as_ref(), Some(ImageData::Still(_))),
        "a signal of a still reaches the source field"
    );
}

/// The media leaves, value half — and the half that was the whole reason this item needed a drain
/// before it needed a setter. A live `tint` on a leaf with no `update_paint_bindings` would accept
/// the signal, paint the built value, and look like a working icon with a broken theme.
#[test]
fn a_live_tint_is_restated_on_the_drain() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);
    let ink = Signal::new(Rc::clone(&rt), Color::hex(0x00FF00));

    let def = image(ImageData::default())
        .fit(ImageFit::Fill)
        .tint(ink)
        .into_leaf();
    let drain = def
        .bindings
        .primitive_paint
        .clone()
        .expect("a live tint installs a drain");

    let mut config = ImageConfig {
        image: ImageData::default(),
        fit: ImageFit::Cover,
        tint: Color::WHITE,
    };
    assert_eq!(drain(&mut config), PrimitiveDirt::Paint);
    assert_eq!(config.tint, Color::hex(0x00FF00), "the built value is the signal's");
    assert_eq!(config.fit, ImageFit::Fill, "a static fit lands with the live tint");

    ink.set(Color::hex(0xFF0000));
    assert_eq!(drain(&mut config), PrimitiveDirt::Paint);
    assert_eq!(
        config.tint,
        Color::hex(0xFF0000),
        "the drain follows the signal, not the value the leaf was built with"
    );
}

/// A still image pays nothing for the channel: no writes, no binding, no drain per frame.
#[test]
fn a_static_image_installs_no_drain() {
    let def = image(ImageData::default())
        .fit(ImageFit::Fill)
        .tint(Color::hex(0x00FF00))
        .into_leaf();
    assert!(def.bindings.primitive_paint.is_none());
    assert!(!def.paint_dynamic);
}

/// A `<vec>` path, literal or live. The live read happens at build — new geometry is a re-stamp, not a
/// paint refresh — so what this pins is that the value lands on the element the same way `morph` and
/// `reveal` already put theirs there.
#[test]
fn a_vec_path_takes_a_literal_a_value_and_a_signal() {
    let rt = runtime();
    let _ambient = riode_core::reactive::ambient_guard(&rt);

    let literal = vec::build().d("M 0 0 L 100 0");
    assert!(
        literal.path.is_some(),
        "the string spelling parses in the door, so the field is filled"
    );

    let path = PathData::parse("M 0 0 L 50 0 L 50 50 Z").expect("parses");
    let value = vec::build().d(path.clone());
    assert_eq!(value.path.as_ref().map(|p| (**p).clone()), Some(path));

    let live = Signal::new(Rc::clone(&rt), PathData::parse("M 0 0 L 10 0").expect("parses"));
    let element = vec::build().d(live);
    assert_eq!(
        element.path.as_ref().map(|p| (**p).clone()),
        Some(PathData::parse("M 0 0 L 10 0").expect("parses")),
        "a signal reaches the same field, evaluated at build"
    );
}
