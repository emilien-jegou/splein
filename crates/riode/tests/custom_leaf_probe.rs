// Responsibility: Gate that an application can define its own primitive element — measure it, paint it, place it.

//! The row this answers (`missing-features.md` §4, "an app-defined layout") says the canvas door is a
//! *leaf* that measures and paints itself. That door is `#[derive(LeafElement)]` plus
//! `PrimitiveShape`, and the claim that it is open is only worth something from outside the crates
//! that define it — so this probe is an application: one import line, `riode::prelude::*`, and nothing
//! from `riode_primitives` or `riode_core`.
//!
//! What it proves, in order: the derive is exported; the generated plumbing names only public items; a
//! leaf's `measure` decides the box it asks for; and a leaf's `paint` reaches the scene as real
//! commands, positioned in the box the solver gave it. The last two are the ones a custom canvas
//! actually needs — a leaf that could be declared but not measured would be a type, not an element.
//!
//! What it deliberately does not prove: that a leaf can lay out *children*. A leaf draws; a container
//! places — that is `arrange=` and `custom_layout_probe.rs`, one file over. Here the app draws its own
//! shapes.
//!
//! Two leaves in one module are also proven here, because the derive used to emit a **free** `build()`
//! and two of those collide: an application discovered the limit by compiler error. `build()` is an
//! associated function now, and the fluent setters a field opts into make an app's element configure
//! the way a shipped one does.

// The `spark` module below is private because this file is a test binary, not a library: an
// application would write `pub mod spark` and get no warning. The demonstration is the same either
// way, and silencing the lint here is more honest than making the module and its types crate-visible
// for no reason.
#![allow(unreachable_pub)]

use riode::dsl::primitive_def::PrimitiveDef;
use riode::foundation::path::PathData;
use riode::foundation::{Constraints, IntrinsicSize, Px, ResolvedRect};
use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::{
    chunk_base, lower_chunk, PlacedClip, PlacedGlyphs, PlacedImage, PlacedPath, SceneCommand,
    SceneSink,
};
use riode::tree::{MeasureCtx, NodeState, NodeStyle, PaintCall};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The application's own primitives, in a module of their own.
///
/// Two of them, on purpose: `build()` is an associated function, so a second leaf in this module is
/// not a name collision.
mod spark {
    use super::*;

    /// One bar: a colour and a share of the height the data asks for.
    #[derive(Clone, PartialEq)]
    pub struct Bar {
        /// The bar's weight in the chart, `0.0..=1.0` of the intrinsic height.
        pub share: f32,
        /// What it is painted with.
        pub fill: Option<Color>,
    }

    /// What the leaf keeps between frames.
    #[derive(Clone, PartialEq)]
    pub struct SparkConfig {
        pub bars: Vec<Bar>,
        /// The intrinsic height the shares are a fraction of.
        pub height: f32,
        /// The gap between bars.
        pub gap: f32,
    }

    /// The rendering behaviour: how big the bars make it, and how it draws them.
    ///
    /// A `PrimitiveShape` with no state of its own is the shape of every custom leaf: the config is the
    /// data, the shape is the code.
    pub struct SparkShape;

    impl PrimitiveShape for SparkShape {
        type Config = SparkConfig;

        fn measure(
            &self,
            config: &Self::Config,
            _style: &NodeStyle,
            _state: &mut NodeState,
            _ctx: &MeasureCtx,
        ) -> IntrinsicSize {
            let count = config.bars.len() as f32;
            let width = (count * BAR_WIDTH + (count - 1.0).max(0.0) * config.gap).max(0.0);
            IntrinsicSize::of(Px::saturating(width), Px::saturating(config.height))
        }

        /// Draws the bars across whatever box the solver gave this leaf.
        ///
        /// Across the *box*, not at the intrinsic width: a leaf whose paint ignored `bounds` would draw
        /// at its own size inside a box of another, which is the mistake a custom canvas makes first.
        fn paint(&self, config: &Self::Config, input: PaintCall<'_, '_, '_, '_>) {
            let count = config.bars.len() as f32;
            if count == 0.0 {
                return;
            }
            let gaps = (count - 1.0).max(0.0) * config.gap;
            let bar_width = ((input.bounds.width - gaps) / count).max(0.0);
            let mut x = input.bounds.x;
            for bar in &config.bars {
                let height = input.bounds.height * bar.share.clamp(0.0, 1.0);
                let rect = ResolvedRect {
                    x,
                    y: input.bounds.y + input.bounds.height - height,
                    width: bar_width,
                    height,
                };
                input.ctx.command(SceneCommand::DrawPath {
                    rect,
                    path: Arc::clone(column()),
                    fill: bar.fill,
                    stroke: None,
                });
                x += bar_width + config.gap;
            }
        }
    }

    /// The width a bar asks for when nobody declares one.
    const BAR_WIDTH: f32 = 8.0;

    /// The unit square every bar is drawn with: one path, shared by identity, sized by its rect.
    fn column() -> &'static Arc<PathData> {
        static COLUMN: std::sync::OnceLock<Arc<PathData>> = std::sync::OnceLock::new();
        COLUMN.get_or_init(|| {
            Arc::new(PathData::parse("M0 0 H1 V1 H0 Z").expect("the unit square parses"))
        })
    }

    /// The application's own element. `#[leaf_element(core = riode)]` is what makes the generated code
    /// name `riode::dsl::…` rather than an internal path, which is the whole of why this compiles out
    /// of crate.
    #[derive(Clone, LeafElement)]
    #[leaf_element(core = riode)]
    pub struct SparkElement {
        /// The layout and paint every leaf shares: `w`, `h`, `fill`, `rounded`, `clip`, `key`.
        pub props: PrimitiveProps,
        #[prop(default = Vec::new(), setter)]
        pub bars: Vec<Bar>,
        #[prop(default = 40.0, setter)]
        pub height: f32,
        #[prop(default = 2.0, setter)]
        pub gap: f32,
    }

    /// A second leaf in the same module: the spelling that used to collide.
    #[derive(Clone, LeafElement)]
    #[leaf_element(core = riode)]
    pub struct EmberElement {
        pub props: PrimitiveProps,
        /// The heat, as a fraction of the box.
        #[prop(default = 1.0, setter)]
        pub heat: f32,
    }

    impl EmberElement {
        /// The leaf the engine mounts — empty bars, so this second element is only a compile shape.
        pub fn into_leaf(self) -> PrimitiveDef {
            let config = SparkConfig {
                bars: Vec::new(),
                height: 0.0,
                gap: 0.0,
            };
            let mut def = PrimitiveDef::new(PrimitiveAdapter::new(SparkShape, config));
            def.props = self.props;
            def
        }
    }

    impl SparkElement {
        /// A chart from resolved data — the door an app's own primitive is built through.
        pub fn chart(bars: Vec<Bar>) -> Self {
            Self::build().bars(bars)
        }

        /// The leaf the engine mounts.
        pub fn into_leaf(self) -> PrimitiveDef {
            let config = SparkConfig {
                bars: self.bars,
                height: self.height,
                gap: self.gap,
            };
            let mut def = PrimitiveDef::new(PrimitiveAdapter::new(SparkShape, config));
            def.props = self.props;
            def
        }
    }
}

use spark::{Bar, EmberElement, SparkElement};

/// Records the paths the compiled scene stamps, with the rect each was drawn in.
#[derive(Default)]
struct PathProbe {
    paths: Vec<ResolvedRect>,
}

impl SceneSink for PathProbe {
    fn push_clip(&mut self, _clip: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn glyphs(&mut self, _g: &PlacedGlyphs) {}
    fn image(&mut self, _i: &PlacedImage) {}
    fn path(&mut self, placed: &PlacedPath) {
        self.paths.push(placed.rect);
    }
}

/// Mounts `build` at 200×200, runs a frame, and reports what the scene stamped.
fn run(build: impl FnOnce() -> Element) -> PathProbe {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build().into_element());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut probe = PathProbe::default();
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe
}

fn bars() -> Vec<Bar> {
    vec![
        Bar {
            share: 0.5,
            fill: Some(Color::hex(0x8AB4F8)),
        },
        Bar {
            share: 1.0,
            fill: Some(Color::hex(0x81C995)),
        },
        Bar {
            share: 0.75,
            fill: Some(Color::hex(0xFDD663)),
        },
    ]
}

/// The element compiles from an application's perspective and paints one path per bar.
#[test]
fn an_application_leaf_paints_through_the_scene() {
    let probe = run(|| SparkElement::chart(bars()).into_element());
    assert_eq!(
        probe.paths.len(),
        3,
        "one path per bar, through a leaf the app defined"
    );
}

/// The leaf's measure decides the box it asks for: three 8px bars, two 2px gaps, at the stated height.
#[test]
fn an_application_leaf_measures_itself() {
    let element = SparkElement::chart(bars());
    let intrinsic = spark::SparkShape.measure(
        &spark::SparkConfig {
            bars: element.bars.clone(),
            height: element.height,
            gap: element.gap,
        },
        &NodeStyle::default(),
        &mut NodeState::default(),
        &MeasureCtx {
            constraints: Constraints::UNCONSTRAINED,
            for_height: false,
            resize_window: false,
        },
    );
    assert!(
        (intrinsic.width.get() - 28.0).abs() < 0.5,
        "three 8px bars and two 2px gaps is 28px, got {}",
        intrinsic.width.get()
    );
    assert!((intrinsic.height.get() - 40.0).abs() < 0.5);
}

/// A declared size wins, and the paint follows the box the solver gave rather than the intrinsic one:
/// three bars across `w=120` span 120px, gaps included.
#[test]
fn a_declared_size_reaches_the_paint() {
    // A row, because a root leaf is stretched to the viewport: the box a declared size wins against is
    // the one a *container* gives its child.
    let probe = run(|| {
        let mut element = SparkElement::chart(bars());
        element.props.width = Some(Sizing::of(Size::fixed(120.0)));
        view! { <row h=200.0>{ element }</row> }.into_element()
    });
    let first = probe.paths.first().expect("a bar");
    let last = probe.paths.last().expect("a bar");
    let right = last.x + last.width;
    assert!(
        (right - (first.x + 120.0)).abs() < 0.5,
        "the bars span {}px of a 120px box",
        right - first.x
    );
}

/// A leaf with no data paints nothing and still measures to zero, which is what a chart of an empty
/// result must do rather than dividing by zero.
#[test]
fn an_empty_leaf_paints_nothing() {
    let probe = run(|| SparkElement::chart(Vec::new()).into_element());
    assert!(probe.paths.is_empty());
}

/// The element an app writes is configured the way a shipped one is: `Self::build()` plus the fluent
/// setters its fields opted into.
#[test]
fn an_application_leaf_takes_the_fluent_chain() {
    let element = SparkElement::build().bars(bars()).height(40.0).gap(4.0);
    assert_eq!(
        element.gap, 4.0,
        "the setter writes the field it is named for"
    );
    assert_eq!(element.bars.len(), 3);
    let probe = run(move || element.into_element());
    assert_eq!(probe.paths.len(), 3);
}

/// The same module holds a second leaf, which the free `build()` could not have.
#[test]
fn a_second_leaf_in_one_module_builds() {
    let ember = EmberElement::build().heat(0.5);
    assert_eq!(ember.heat, 0.5);
}
