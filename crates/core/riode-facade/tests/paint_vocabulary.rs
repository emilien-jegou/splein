// Responsibility: Gate that the painted-slot vocabulary is nameable from the facade alone.

//! `fill={…}` used to accept nothing an app could spell: `Paint` and `Gradient` live in
//! `riode-primitives`, which is the macros' hidden crate, so the only way to paint dynamically was
//! the grammar string. This probe is the gate for `clunky.md`'s "`Paint` and `Fill` are nameable":
//! every source a painted slot accepts is compiled here from `riode` alone, and nothing in this
//! file names `riode_primitives`.

use riode::paint::props::{fill, stroke};
use riode::paint::{
    ColorMatrix, Fill, Gradient, MaskBox, OutsetStroke, Paint, PathStroke, Shadow, Stroke,
};
use riode::prelude::*;

/// The bound a `fill=` slot states, spelled out so the probe compiles the same conversion the
/// attribute does.
fn paint_slot(value: impl IntoProp<Paint>) -> Prop<Paint> {
    value.into_prop()
}

#[test]
fn every_paint_source_is_nameable_from_the_facade() {
    // The value the grammar spells as `fill="solid #1C1C22"`, built by hand.
    let _ = paint_slot(Paint::solid(0x1C1C22));
    // The conversions the attribute already accepted, now reachable beside the type.
    let _ = paint_slot(0x1C1C22u32);
    let _ = paint_slot(Color::WHITE);
    // The grammar string as a value: the same text `fill="…"` parses while compiling.
    let _ = paint_slot("linear-gradient(90deg, #fff, #000)");
    let _ = paint_slot(String::from("#101014, linear-gradient(90deg, #fff, #000)"));
    // A one-material list, the shape the grammar's comma form lowers to.
    let _ = paint_slot(Paint::List(vec![Paint::solid(Color::BLACK)]));

    // The stages a slot takes directly, each reachable at `riode::paint` and in the prelude.
    let _ = Fill::solid(Color::WHITE);
    let _ = Stroke::new(1.0, Color::WHITE);
    let _ = OutsetStroke::new(1.0, Color::WHITE, 2.0);
    let _: Option<Shadow> = None;
    let _: Option<ColorMatrix> = None;
    let _: Option<Gradient> = None;
    let _ = MaskBox::new(8.0);
    // A vector's stroke, at the same path: a stroke is one value, so it is a paint value.
    let _ = PathStroke::new(2.0, Color::BLACK);
    let _: PathStroke = "2 #ff0000".into();
}

#[test]
fn a_live_paint_has_a_name() {
    // The page about dynamic props had to reduce its live example to `opacity`: `fill` takes
    // `IntoProp<Paint>`, the dynamic conversions need `T = Paint`, and `Paint` was not a path an app
    // could name. It is — `riode::paint::Paint` — so a theme that switches a colour at run time is a
    // `Computed<Paint>` and nothing else.
    let runtime = std::rc::Rc::new(std::cell::RefCell::new(
        riode::reactive::ReactiveRuntime::new(),
    ));
    let accent = riode::reactive::Signal::new(std::rc::Rc::clone(&runtime), Color::WHITE);
    let theme = accent.map(|color| Paint::solid(color));
    let _ = paint_slot(theme);
    let _ = accent;
}

#[test]
fn the_panel_poses_compile_as_attributes() {
    // The spelling a page teaches, through the prelude and the paint namespace only.
    let panel = view! {
        <g w=200 h=120 fill={Paint::solid(0x1C1C22)}
           stroke={(1.0, Color::hex(0x33333A))}>
            "panel"
        </g>
    };
    let _ = panel;
}
