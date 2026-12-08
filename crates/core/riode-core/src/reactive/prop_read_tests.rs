// Responsibility: Pins what a prop read does to the dependency graph — `evaluate` subscribes, `peek` does not, `when` composes.

//! Three reads and one composition, each pinned because the difference between them is invisible at
//! the call site:
//!
//! - `evaluate` reads and subscribes, so the reader re-runs when the value moves;
//! - `peek` reads and subscribes to nothing, so a question ("what is it now?") cannot make its asker
//!   a dependent — this is what a devtools panel, a test assertion and a later `Axis::peek` need;
//! - `when` composes a conditional value, which is the whole of conditional props: there is no
//!   `_when` setter family and no schema flag, just a value that asks a question.

use std::cell::Cell;
use std::rc::Rc;

use crate::reactive::{
    ambient_guard, Effect, Prop, ReactiveRuntime, Signal,
};

fn runtime() -> Rc<std::cell::RefCell<ReactiveRuntime>> {
    Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn evaluate_subscribes_and_peek_does_not() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 1_u32);

    let evaluated = Prop::Dynamic(Rc::new(move || source.get()));
    let peeked = Prop::Dynamic(Rc::new(move || source.get()));

    let evaluate_runs = Rc::new(Cell::new(0));
    let peek_runs = Rc::new(Cell::new(0));
    let evaluated_counter = Rc::clone(&evaluate_runs);
    let peeked_counter = Rc::clone(&peek_runs);
    let _evaluating = Effect::new(Rc::clone(&runtime), move || {
        let _ = evaluated.evaluate();
        evaluated_counter.set(evaluated_counter.get() + 1);
    });
    let _peeking = Effect::new(Rc::clone(&runtime), move || {
        let _ = peeked.peek();
        peeked_counter.set(peeked_counter.get() + 1);
    });

    assert_eq!(evaluate_runs.get(), 1, "both effects ran once at creation");
    assert_eq!(peek_runs.get(), 1);

    source.set(2);

    assert_eq!(
        evaluate_runs.get(),
        2,
        "an evaluated prop is a dependency, so the reader re-runs"
    );
    assert_eq!(
        peek_runs.get(),
        1,
        "a peeked prop subscribes to nothing, so a write does not reach it"
    );
}

#[test]
fn when_picks_by_its_condition_and_re_reads_it() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let hovered = Signal::new(Rc::clone(&runtime), false);
    let condition = hovered;
    let width = Prop::Static(100.0_f32).when(move || condition.get(), 320.0);

    assert_eq!(width.evaluate(), 100.0, "the base holds while the condition is false");

    hovered.set(true);
    assert_eq!(
        width.evaluate(),
        320.0,
        "the arm's value applies while the condition holds"
    );

    hovered.set(false);
    assert_eq!(width.evaluate(), 100.0, "the base returns when the condition clears");
}

#[test]
fn when_nests_the_way_nested_conditions_do() {
    // `if @a { if @b { … } }` is one composition over another, which is why nesting needs no
    // syntax of its own: the inner `when` is the value the outer one states.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let outer = Signal::new(Rc::clone(&runtime), false);
    let inner = Signal::new(Rc::clone(&runtime), false);

    let outer_flag = outer;
    let inner_flag = inner;
    let width = Prop::Static(100.0_f32)
        .when(move || outer_flag.get(), Prop::Static(200.0_f32).when(move || inner_flag.get(), 320.0));

    assert_eq!(width.evaluate(), 100.0);
    outer.set(true);
    assert_eq!(width.evaluate(), 200.0, "outer holds, inner does not");
    inner.set(true);
    assert_eq!(width.evaluate(), 320.0, "both hold, the inner arm wins");
}
