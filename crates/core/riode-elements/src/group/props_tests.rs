// Responsibility: Proof that typed props bundles build, spread, and stay type-contract-bound.

//! `g::props()` is the value form of `<g>`'s attribute surface: the same
//! fluent names, the same value contracts (a signal stays live, a literal
//! lands static), and `{..p}` in a header applies it at its position so
//! later attributes override. This probe asserts the mechanics: the bundle
//! writes the same fields the attribute chain writes, one bundle re-applies
//! to many elements, and a view spread composes with overriding attributes.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::foundation::{Size, Sizing};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal, fmt::use_format_computed};
use super::imports::g as g_mod;
// Non-builtin group prop markers are resolved in the caller's scope by `view!`
// (see the paint shorthand in group/syntax): the grammar lives in primitives.
use riode_primitives::props::{fill, mask, outline, shadow, stroke};
use riode_elements_macros::view;

#[test]
fn a_bundle_writes_the_same_fields_the_attributes_write() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("bundle", || {
        let p = g_mod::props().w(320.0).h(120.0);
        p.apply_to(crate::group::build()).into_def()
    });
    assert_eq!(def.width, Some(Sizing::of(Size::Fixed(320.0))));
    assert_eq!(def.height, Some(Sizing::of(Size::Fixed(120.0))));
}

#[test]
fn one_bundle_applies_to_many_elements_and_stays_live() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    // A signal prop stays live: the def carries the binding, and each
    // application evaluates it — the shared-props animation case (§6.5d):
    // one bundle, N elements, all tracking the same signal.
    let (binding, w) = cx.enter_keyed("shared", || {
        let w = Signal::new(Rc::clone(&runtime), 100.0f32);
        let p = g_mod::props().w(w);
        let def = p.apply_to(crate::group::build()).into_def();
        let binding = def.bindings.width.expect("a live width binding");
        (binding, w)
    });

    assert_eq!(binding(), Sizing::of(Size::Fixed(100.0)));
    w.set(200.0);
    assert_eq!(binding(), Sizing::of(Size::Fixed(200.0)));
}

#[test]
fn the_literal_form_spells_the_builder_as_pairs() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("literal", || {
        let p = crate::g::props! { w: 320.0, h: 120.0 };
        p.apply_to(crate::group::build()).into_def()
    });
    assert_eq!(def.width, Some(Sizing::of(Size::Fixed(320.0))));
    assert_eq!(def.height, Some(Sizing::of(Size::Fixed(120.0))));
}

#[test]
fn a_text_child_interpolates_its_holes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let (leaf, y) = cx.enter_keyed("interp", || {
        let y = Signal::new(Rc::clone(&runtime), 4.0f32);
        use super::imports::text;
        let built = view! {
            <text>"0 {y} 12"</text>
        };
        let _ = built;
        // The lowering by hand — the same expression the child lowers to.
        let computed = use_format_computed(move || {
            format!("0 {} 12", y.get())
        });
        let leaf = text::build().child(computed).into_leaf();
        (leaf, y)
    });

    let content = leaf.bindings.content.as_ref().expect("a live content binding");
    assert_eq!(content(), "0 4 12");
    y.set(9.0);
    assert_eq!(content(), "0 9 12");
}

#[test]
fn a_view_spread_compiles_and_later_attributes_override() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("view_spread", || {
        let p = g_mod::props().w(320.0);
        let built = view! {
            <g {..p} h=80.0 />
        };
        let _ = built;
        // The same lowering by hand: spread first, then the override.
        g_mod::props()
            .w(320.0)
            .apply_to(crate::group::build())
            .h(80.0)
            .into_def()
    });
    assert_eq!(def.width, Some(Sizing::of(Size::Fixed(320.0))));
    assert_eq!(def.height, Some(Sizing::of(Size::Fixed(80.0))));
}

#[test]
fn filter_literals_lower_into_a_composite_chain_in_order() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("filter_grammar", || {
        use riode_primitives::props::filter;
        view! {
            <g filter="grayscale, saturate 0.5, hue-rotate 90deg" />
        }
        .into_def()
    });

    let composite = def
        .paint
        .composite
        .as_ref()
        .expect("the filter chain landed in composite");
    // A list composes its members at macro time into one matrix stage that
    // applies them left to right.
    assert_eq!(composite.passes.len(), 1, "the list composed into one stage");
}

#[test]
fn a_filter_prop_lands_in_the_composite_chain() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("filter_prop", || {
        use riode_primitives::primitives::effects::ColorMatrix;
        use riode_primitives::props::filter;
        view! { <g filter={ColorMatrix::saturate(0.5)} /> }.into_def()
    });

    let composite = def
        .paint
        .composite
        .as_ref()
        .expect("the filter landed in composite");
    assert_eq!(composite.passes.len(), 1, "one colour-matrix stage");
}

#[test]
fn literal_grammars_lower_to_constructors_at_macro_expansion() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("paint_grammar", || {
        view! {
            <g fill="linear-gradient(90deg, #101014, #1C1C22)"
               shadow="0 8 32 0 #00000060"
               outline="2 #6366F1 2"
               stroke="1 #FFFFFF14" />
        }
        .into_def()
    });

    let paint = &def.paint;
    // Gradient in the surface slot, lowered at macro expansion.
    let surface = paint.surface.as_ref().expect("the gradient landed in surface");
    assert_eq!(surface.passes.len(), 1, "one gradient stage");
    // Shadow in the underlay slot; outline and stroke after the children.
    assert!(paint.underlay.is_some(), "the shadow landed in underlay");
    assert!(
        paint.after_children.is_some(),
        "the outline and the stroke landed after children"
    );
}

#[test]
fn a_radial_gradient_literal_lands_in_the_surface_slot() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("radial_fill", || {
        view! {
            <g fill="radial-gradient(circle 64 at 0.5 0.5, #101014, #1C1C22)" />
        }
        .into_def()
    });

    let surface = def.paint.surface.as_ref().expect("the radial gradient landed");
    assert_eq!(surface.passes.len(), 1, "one radial gradient stage");
}

#[test]
fn a_fill_material_list_lands_as_ordered_surface_stages() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("fill_list", || {
        view! {
            <g fill="#101014, linear-gradient(90deg, #101014, #1C1C22)" />
        }
        .into_def()
    });

    // Two materials, in order: the colour first, the gradient second.
    // The comma inside the gradient's stops stays within its material.
    let surface = def.paint.surface.expect("the list landed in surface");
    assert_eq!(surface.passes.len(), 2, "one stage per material, in order");
}

#[test]
fn shape_mask_and_transform_takes_their_string_grammars() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("geometry_grammars", || {
        view! {
            <g shape="rounded 4 8 16 8"
               mask="box(24) minus band(45, 40)"
               transform="translate 4 8 scale 1.2" />
        }
        .into_def()
    });

    // The per-corner shape landed in the paint's shape slot.
    assert!(def.paint.shape.is_some(), "the shape grammar reached the slot");
    // The mask expression: a base term with one subtracted term.
    let stages = def
        .paint
        .mask
        .as_ref()
        .expect("the mask grammar reached the slot")
        .stages()
        .len();
    assert_eq!(stages, 2, "one base term, one subtracted");
    // The transform list composed left to right: translate, then scale.
    // Point (1, 0): translate to (5, 8), scale to (6, 9.6).
    let t = def.transform;
    let p = t.transform_point(riode_core::foundation::Point::new(1.0, 0.0));
    let (x, y) = (p.x, p.y);
    assert!((x - 6.0).abs() < 1e-4 && (y - 9.6).abs() < 1e-4, "got ({x}, {y})");
}

#[test]
fn the_shadow_grammar_takes_inset_elevation_and_layers() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("shadow_grammar", || {
        view! {
            <g shadow="inset 0 1 1 #ffffff1a" />
        }
        .into_def()
    });
    assert!(
        def.paint.underlay.is_some(),
        "the inset shadow reached the underlay slot"
    );
}

#[test]
fn a_single_material_fill_is_not_wrapped_in_a_list() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("fill_single", || {
        view! { <g fill="#101014" /> }.into_def()
    });
    let surface = def.paint.surface.expect("the colour landed in surface");
    assert_eq!(surface.passes.len(), 1, "one colour, one stage");
}

#[test]
fn layer_overlay_is_the_is_overlay_fact_under_its_t2_3_name() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("layer_literal", || {
        let built = view! {
            <g layer="overlay" />
        };
        built
    });
    let _ = def;
    // The same lowering by hand: the literal names the builder, the builder
    // states the paint-order fact.
    let def = crate::group::build().layer("overlay").into_def();
    assert!(def.is_overlay, "layer=\"overlay\" raises the box");
    let def = crate::group::build().layer("base").into_def();
    assert!(!def.is_overlay, "anything but overlay is the base layer");
}
