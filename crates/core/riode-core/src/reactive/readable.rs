// Single responsibility: Uniform read-and-register surface shared by signals and derivations.

use std::cell::RefCell;
use std::rc::Rc;

use super::prop::Prop;
use crate::reactive::computed::Computed;
use crate::reactive::runtime::ReactiveRuntime;
use crate::reactive::signal::Signal;
use crate::reactive::ticker::Ticker;

/// Read-only view of a reactive value — **the** capability a helper takes when it only reads.
///
/// Implemented by [`Signal`], [`Computed`] and [`Prop`], so one application hook compiles over a
/// component prop, a signal and a derived value without three implementations. The capability is
/// deliberately one method: a reader cannot mutate what it was handed, which is what makes
/// `impl SignalRead<T>` the least-privilege way to write a child or a generic helper.
///
/// A `Prop` participates through [`Prop::evaluate`], so a prop and a signal read alike *including*
/// how they track: a dynamic prop re-reads its source, a context-backed prop resolves against the
/// ambient evaluation node, and a static prop answers without subscribing to anything. A reader
/// that must not subscribe uses [`Prop::peek`] or `untracked`.
///
/// ```compile_fail,E0599
/// fn misuse(price: impl riode_core::reactive::SignalRead<f32>) {
///     // The capability has no writable method: a reader cannot write what it was lent.
///     price.set(1.0);
/// }
/// ```
pub trait SignalRead<T: Clone + 'static> {
    /// Reads the current value, subscribing the active observer.
    fn get(&self) -> T;
}

/// A property is a read capability: `prop.get()` is [`Prop::evaluate`], tracked exactly as a
/// signal read is.
impl<T: Clone + 'static> SignalRead<T> for Prop<T> {
    fn get(&self) -> T {
        self.evaluate()
    }
}

impl<T: Clone + 'static> SignalRead<T> for Signal<T> {
    fn get(&self) -> T {
        Signal::get(self)
    }
}

impl<T: Clone + 'static> SignalRead<T> for Computed<T> {
    fn get(&self) -> T {
        Computed::get(self)
    }
}

/// A value source an adapter can read **and drive** — reading is [`SignalRead`]'s job, and this
/// trait adds the two things only an animation needs: the owning runtime and a ticker.
///
/// The split is deliberate. A price formatter, a label builder, a validation helper — the ordinary
/// readers — take [`SignalRead`] and cannot reach the frame loop by accident. A spring, a scrub,
/// a flip needs to register itself with the runtime that will tick it, and that is this trait.
///
/// Both [`Signal`] and [`Computed`] implement it, so a caller can animate a value whether it was
/// declared directly or derived from other signals, with no adapter difference.
pub trait Readable<T: Clone + 'static>: SignalRead<T> {
    /// Reads the current value.
    ///
    /// Defaulted to the read capability: a source that can be read and driven has one read
    /// spelling, and an adapter written against `Readable` keeps working while a helper written
    /// against `SignalRead` gains the same source.
    fn read(&self) -> T {
        self.get()
    }

    /// The runtime owning this value.
    fn owner(&self) -> Rc<RefCell<ReactiveRuntime>>;

    /// Registers a frame-driven ticker on the owning runtime.
    fn attach(&self, ticker: Box<dyn Ticker>);

    /// Takes any motion hand-off attached to this source's most recent write.
    ///
    /// Defaults to `None`, so a source that cannot be written directly simply never carries
    /// one. Only a [`Signal`] can, because only a signal is something a gesture writes to.
    fn take_motion_handoff(&self) -> Option<f32> {
        None
    }
}

impl<T: Clone + 'static> Readable<T> for Signal<T> {
    fn owner(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.runtime()
    }

    fn attach(&self, ticker: Box<dyn Ticker>) {
        self.register_ticker(ticker);
    }

    fn take_motion_handoff(&self) -> Option<f32> {
        self.runtime().borrow_mut().take_motion_handoff(self.id())
    }
}

impl<T: Clone + 'static> Readable<T> for Computed<T> {
    fn owner(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.runtime_handle()
    }

    fn attach(&self, ticker: Box<dyn Ticker>) {
        self.runtime_handle().borrow_mut().register_ticker(ticker);
    }
}
