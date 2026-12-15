// Responsibility: proof that a paint word with no table row (`blur`) is spellable under an arm on a
// component tag, by the same rule a `<g>` uses to resolve its marker.

//! `if @open { fill=… }` on a component tag resolves the slot's marker absolutely, because the table
//! carries a row for `fill`. A paint word the table does not carry — `blur`, `glass`, `tint` — is
//! spelled by the marker the author has in scope, exactly as `<g blur=8>` is, and the lowering named
//! `::riode_primitives::props::blur` for it: a path that does not exist, in a crate the author never
//! wrote. One rule, two doors: the marker table decides, not the tag.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::SceneCommand;
use riode_macros::{axes, component};
use riode_primitives_macros::view;
// The marker `blur` needs to be in scope — the same import `<g blur=8>` needs, and the same one the
// absolute path made unnecessary for `fill`. A paint word is named by its author's `use`.
use riode_primitives::props::*;

mod probe {
    use super::*;

    #[axes]
    pub struct CardAxes {
        open: bool,
    }

    /// A box that states no paint of its own: whatever the call site arms is the only thing on it.
    ///
    /// The group is splatted, not exposed: an `expose!` here would bind `open` to a signal of the
    /// body's own, and the call site's `@open={true}` would write a bit nothing reads.
    #[component]
    fn Card(#[axe(group)] axes: CardAxes) -> impl IntoElement {
        view! {
            <g @=axes w=100.0 h=40.0 fill=0x333333 />
        }
    }

    /// The arm under test, held true by the override: the component declares `open`, so the call
    /// site may write it, and the arm reads the same bit.
    #[component]
    fn Blurred() -> impl IntoElement {
        view! {
            <g w=200.0 h=100.0>
                <Card @open={true} if @open { blur=8.0 } />
            </g>
        }
    }

    /// The control: the same component, the same override, an arm writing a table-carried slot.
    #[component]
    fn PaintedFill() -> impl IntoElement {
        view! {
            <g w=200.0 h=100.0>
                <Card @open={true} if @open { fill=0xFF0000 } />
            </g>
        }
    }

    /// Builds one root under a build window — a component body calls hooks, so it cannot be built
    /// before the window opens.
    fn run(root: fn() -> Element) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let el = cx.enter_keyed("root", root);
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(el)
            .width(200)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    fn blurred() -> Element {
        view! {
            <Blurred />
        }
        .into_element()
    }

    fn painted_fill() -> Element {
        view! {
            <PaintedFill />
        }
        .into_element()
    }

    /// The paint stages the compiled scene asks for, as `(surface, composite)` counts.
    fn stages(engine: &Engine) -> (usize, usize) {
        let mut surface = 0;
        let mut composite = 0;
        for chunk in engine.scene().iter() {
            for command in chunk.commands.iter() {
                if let SceneCommand::BeginLayer { paint, .. }
                | SceneCommand::DrawSurface { paint, .. } = command
                {
                    surface += usize::from(paint.surface.is_some());
                    composite += usize::from(paint.composite.is_some());
                }
            }
        }
        (surface, composite)
    }

    #[test]
    fn a_marker_less_paint_word_reaches_the_root_node() {
        let (_, composite) = stages(&run(blurred));
        assert!(
            composite > 0,
            "`if @open {{ blur=8.0 }}` on the component tag did not reach the box: no composite stage"
        );
    }

    #[test]
    fn a_table_carried_slot_still_resolves_absolutely() {
        let (surface, composite) = stages(&run(painted_fill));
        // `fill` needs no import at the call site — that is the row the table carries — and it lands
        // on the surface. It is written as a composite stage by nothing, so a composite here means
        // the two slots were confused.
        assert_eq!(
            (surface, composite),
            (1, 0),
            "the `fill` arm did not reach the box's surface"
        );
    }
}
