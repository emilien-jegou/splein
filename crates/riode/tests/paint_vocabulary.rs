// Responsibility: Gate that the painted-slot vocabulary is nameable from the facade alone.

//! `fill={…}` used to accept nothing an app could spell: `Paint` and `Gradient` live in
//! `riode-primitives`, which is the macros' hidden crate, so the only way to paint dynamically was
//! the grammar string. This probe is the gate for `clunky.md`'s "`Paint` and `Fill` are nameable":
//! every source a painted slot accepts is compiled here from `riode` alone, and nothing in this
//! file names `riode_primitives`.

use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::paint::{
    Blur, ColorMatrix, Fill, Gradient, LightEnvironment, Mask, MaskBox, OutsetStroke, Paint, PathStroke,
    Shadow, Stroke, Transform, LIGHT,
};
use riode::foundation::Measure;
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

    // The three stage values that were the last of their kind: `blur`, `mask` and `transform` each
    // took a value an app could not name, so the only spelling was the grammar string — which made a
    // transform the one paint prop that could not follow a signal.
    let _ = Blur::new(8.0);
    let _: Option<Mask> = None;
    let _ = Transform::from_scale(1.1, 1.1);
    assert_eq!(Transform::IDENTITY, Transform::from_translation(0.0, 0.0));
}

#[test]
fn a_shadow_direction_is_declarable_from_the_facade() {
    // The page promised "one declaration feeds every glass surface in the subtree" and nothing consumed
    // one: the direction was `LightEnvironment::DEFAULT` inside the uniform writer, and the page had to
    // spell the type as `riode_primitives::foundation::LightEnvironment` to mention it at all. Both are
    // app surface now — the value, and the channel a provider hands it to, which is all a scene with two
    // lighting moods needs.
    let env = LightEnvironment::from_angles(120.0, 30.0);
    let (x, y) = env.offset_for(8.0);
    assert!(x < 0.0 && y > 0.0, "a light from upper-left casts down-right: ({x}, {y})");
    // The declaration site: `group().provider(Data::live(cx.signal(env)))`.
    let runtime = std::rc::Rc::new(std::cell::RefCell::new(riode::reactive::ReactiveRuntime::new()));
    let declared = Signal::new(std::rc::Rc::clone(&runtime), env);
    let _grant = Data::live(declared);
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
    let accent = Signal::new(std::rc::Rc::clone(&runtime), Color::WHITE);
    let theme = accent.map(Paint::solid);
    let _ = paint_slot(theme);
    let _ = accent;
}

#[test]
fn the_panel_poses_compile_as_attributes() {
    // The spelling a page teaches, through the prelude and the paint namespace only.
    let panel = view! {
        <g w=200 h=120 fill={Paint::solid(0x1C1C22)}
           stroke={(Measure::from(1.0), Color::hex(0x33333A))}>
            "panel"
        </g>
    };
    let _ = panel;
}

#[test]
fn a_rule_on_one_edge_compiles_as_an_attribute() {
    // Six spellings, one value: `stroke-x` is the same band asked for twice, which is why the two
    // edges of a corner never double up. The literal and the computed pair are the two doors, and
    // both keep the unit the author wrote.
    let row = view! {
        <col>
            <g stroke-b="1 #33333A" h=44>"a list row's separator"</g>
            <g stroke-x="1px #33333A" h=44>"a column rule"</g>
            <g stroke-t={(Measure::from(1.0), Color::BLACK)} h=44>"a table header's underline"</g>
            <g stroke-b={(Measure::from(2.0), Color::WHITE)} h=44>"stated in code"</g>
        </col>
    };
    let _ = row;
}

#[test]
fn the_declared_light_compiles_as_the_page_spells_it() {
    // The spelling `27LightEnvironment.mdx` teaches, compiled so the page cannot drift from the tree:
    // a direction declared once, an inner declaration that wins, and elevation shadows that read it.
    #[component]
    fn Page() -> impl IntoElement {
        let env = use_signal(LightEnvironment::from_angles(135.0, 55.0));
        let lamp = use_signal(LightEnvironment::from_angles(45.0, 20.0));
        view! {
            <Provider data={Data::live(env)}>
                <col gap=16>
                    <g rounded=16 w=220 h=120 fill="#FFFFFF" shadow={Shadow::elevation(8.0)} />
                    <Provider data={Data::live(lamp)}>
                        <g rounded=16 w=220 h=120 fill="#E8E8F0" shadow={Shadow::elevation(16.0)} />
                    </Provider>
                </col>
            </Provider>
        }
    }
    let _ = Page;
}
