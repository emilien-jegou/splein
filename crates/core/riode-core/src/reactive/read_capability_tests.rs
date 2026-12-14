// Responsibility: Probes for the shared read capability — one hook over a signal, a memo and a prop,
// with prop resolution staying honest.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::context::Ctx;
use super::hooks::Cx;
use super::memo::use_memo;
use super::prop::{IntoProp, Prop};
use super::readable::SignalRead;
use super::signal::Signal;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// The application hook the roadmap is about: written once, over the capability, so it serves a
/// component prop, a signal and a derived value with no second implementation.
fn price_label(price: impl SignalRead<f32>, currency: &'static str) -> String {
    format!("{:.2} {currency}", price.get())
}

#[test]
fn one_hook_serves_a_signal_a_memo_and_a_prop() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let price = Signal::new(Rc::clone(&runtime), 10.0_f32);

    let (from_signal, from_memo, from_static, from_dynamic) = cx.enter_named("Panel", || {
        let memo = use_memo(move || price.get() * 2.0);
        (
            price_label(price, "EUR"),
            price_label(memo, "EUR"),
            price_label(20.0_f32.into_prop(), "EUR"),
            price_label(Prop::dynamic(move || price.get() + 1.0), "EUR"),
        )
    });

    assert_eq!(from_signal, "10.00 EUR");
    assert_eq!(from_memo, "20.00 EUR");
    assert_eq!(from_static, "20.00 EUR");
    assert_eq!(from_dynamic, "11.00 EUR");
}

#[test]
fn a_read_through_the_capability_is_tracked() {
    // Not a peek: a derivation built over `impl SignalRead` re-derives when its source writes, for
    // every kind of source.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let price = Signal::new(Rc::clone(&runtime), 1.0_f32);
    let prop = Prop::dynamic(move || price.get() * 10.0);

    let (from_signal, from_prop) = cx.enter_named("Panel", move || {
        let signal_view = use_memo(move || price_label(price, "EUR"));
        let held = prop.clone();
        let prop_view = use_memo(move || price_label(held.clone(), "EUR"));
        (signal_view, prop_view)
    });

    assert_eq!(from_signal.get(), "1.00 EUR");
    assert_eq!(from_prop.get(), "10.00 EUR");
    price.set(3.0);
    assert_eq!(from_signal.get(), "3.00 EUR");
    assert_eq!(from_prop.get(), "30.00 EUR");
}

#[test]
fn a_static_prop_subscribes_to_nothing() {
    // The honest half of "props read like signals": a static value has no source, so a derivation
    // over it computes once and is never woken. The value is still correct.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let evaluations = Rc::new(Cell::new(0));

    let runs = Rc::clone(&evaluations);
    let label = cx.enter_named("Panel", move || {
        use_memo(move || {
            runs.set(runs.get() + 1);
            price_label(7.0_f32.into_prop(), "EUR")
        })
    });
    assert_eq!(label.get(), "7.00 EUR");
    assert_eq!(evaluations.get(), 1);
}

#[test]
fn a_prop_replacement_reaches_the_reader() {
    // Source replacement: the same slot, a new upstream. The reader follows because it re-reads,
    // not because it captured.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let first = Signal::new(Rc::clone(&runtime), 5.0_f32);
    let second = Signal::new(Rc::clone(&runtime), 9.0_f32);

    let view = cx.enter_named("Panel", move || {
        let prop: Prop<f32> = first.into_prop();
        use_memo(move || price_label(prop.clone(), "EUR"))
    });
    assert_eq!(view.get(), "5.00 EUR");

    let replaced = cx.enter_named("Panel", move || {
        let prop: Prop<f32> = second.into_prop();
        use_memo(move || price_label(prop.clone(), "EUR"))
    });
    assert_eq!(replaced.get(), "9.00 EUR");
}

#[test]
fn a_frame_driven_reader_is_a_separate_capability() {
    // Reading and being ticked are different powers: the ordinary helper above never needed
    // `Readable`, and an animation adapter still gets the runtime and the ticker it needs.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 1.0_f32);

    fn assert_reads<T: SignalRead<f32>>(value: T) -> f32 {
        value.get()
    }
    fn assert_drives<T: super::readable::Readable<f32>>(value: T) -> Rc<RefCell<ReactiveRuntime>> {
        value.owner()
    }

    assert_eq!(assert_reads(source), 1.0);
    assert_eq!(assert_drives(source).borrow().epoch, source.epoch());
    // A prop reads but is not drivable — the split, expressed as two bounds.
    assert_eq!(assert_reads(source.map(|v| v + 1.0)), 2.0);
}
