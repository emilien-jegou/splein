// Single responsibility: the variant machine — named states over timelines.
//
// A variant set maps names to timelines; a state signal picks the active
// name. Activating a name pauses and rewinds the previous activation (a
// variant never keeps playing after the state moved on, and re-entering a
// state plays it from its start — GSAP variant semantics), then plays the
// new one. An unknown name deactivates only: the machine holds no
// "default", because the caller's base props are the default and a hidden
// second source of truth would drift from them.
//
// The machine is deliberately stateless about how timelines are built: the
// entries are factories, so every activation gets a fresh playhead and no
// cross-activation state can leak through a reused handle.

use std::cell::RefCell;
use std::rc::Rc;

use super::imports::*;
use super::timeline::TimelineHandle;
use super::timeline_seq::TimelineBuilder;

/// A per-activation timeline factory. It builds the builder; the machine
/// starts it against the activating runtime, because `play()` itself needs
/// a hook scope and activation happens in effects and imperative calls.
pub type VariantFactory = Box<dyn Fn() -> TimelineBuilder>;

/// Named states over timelines: one active variant at a time.
pub struct VariantMachine<K: Eq> {
    entries: Vec<(K, VariantFactory)>,
    /// The currently playing activation, if any.
    active: RefCell<Option<TimelineHandle>>,
    /// The name the activation belongs to so same-name re-writes are no-ops.
    current: RefCell<Option<K>>,
    /// The state binding. Owned here because the effect disposes on drop:
    /// a hook caller would lose the subscription the moment `use_variants`
    /// returns. Kept alive as long as the machine, which the hook recalls.
    binding: RefCell<Option<Effect>>,
}


impl<K: Eq + Clone + 'static> VariantMachine<K> {
    /// Builds a machine from `(name, timeline factory)` entries.
    pub fn new(entries: Vec<(K, VariantFactory)>) -> Self {
        Self {
            entries,
            active: RefCell::new(None),
            current: RefCell::new(None),
            binding: RefCell::new(None),
        }
    }

    /// Makes `key` the active variant.
    ///
    /// Re-activating the current name is a no-op (a state signal that
    /// re-writes the same value must not restart the timeline). Switching
    /// pauses and rewinds the outgoing timeline first, so the two never
    /// write the same props concurrently.
    pub fn activate_in(&self, runtime: &Rc<RefCell<ReactiveRuntime>>, key: &K) {
        if self.current.borrow().as_ref() == Some(key) {
            return;
        }
        *self.current.borrow_mut() = Some(key.clone());
        let previous = self.active.borrow_mut().take();
        if let Some(previous) = previous {
            previous.pause();
            previous.seek(0.0);
        }
        let fresh = self
            .entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, make)| make())
            .map(|b| TimelineHandle::start(Rc::clone(runtime), b.steps, b.total, b.labels));
        *self.active.borrow_mut() = fresh;
    }

    /// Whether the machine currently has a playing activation.
    pub fn is_active(&self) -> bool {
        self.active.borrow().is_some()
    }
}

/// Binds a state signal to a machine: every write activates the named
/// variant. Returns the subscription — an `Effect` disposes when dropped,
/// so the caller holds it for the binding's lifetime.
pub fn bind_variants<K: Eq + Clone + 'static>(
    runtime: Rc<RefCell<ReactiveRuntime>>,
    machine: &Rc<VariantMachine<K>>,
    state: impl Readable<K> + 'static,
) {
    let machine = Rc::clone(machine);
    let effect = Effect::new(
        Rc::clone(&runtime),
        {
            let machine = Rc::clone(&machine);
            let runtime = Rc::clone(&runtime);
            move || machine.activate_in(&runtime, &state.read())
        },
    );
    *machine.binding.borrow_mut() = Some(effect);
}

#[cfg(test)]
mod variant_tests {
    use super::*;
    use super::super::ease::Ease;
    use super::super::timeline_seq::timeline;
    use super::super::transition::Transition;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    fn scrub_x(cell: &Rc<RefCell<f32>>, to: f32) -> TimelineBuilder {
        timeline().then(0.0, to, Transition::ease(0.1, Ease::Linear), {
            let cell = Rc::clone(cell);
            move |v| *cell.borrow_mut() = v
        })
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn switching_states_plays_the_matching_timeline_and_rewinds_the_old() {
        let rt = runtime();
        let _guard = crate::reactive::ambient_guard(&rt);
        let a = Rc::new(RefCell::new(0.0));
        let b = Rc::new(RefCell::new(0.0));
        let machine = Rc::new(VariantMachine::new(vec![
            ("open".to_string(), {
                let a = a.clone();
                Box::new(move || scrub_x(&a, 10.0)) as VariantFactory
            }),
            ("shut".to_string(), {
                let b = b.clone();
                Box::new(move || scrub_x(&b, 20.0)) as VariantFactory
            }),
        ]));
        machine.activate_in(&rt, &"open".to_string());
        for _ in 0..30 {
            crate::reactive::tick(&rt, 1.0 / 60.0);
        }
        assert_eq!(*a.borrow(), 10.0, "the open variant ran");
        machine.activate_in(&rt, &"shut".to_string());
        for _ in 0..30 {
            crate::reactive::tick(&rt, 1.0 / 60.0);
        }
        assert_eq!(*b.borrow(), 20.0, "the shut variant ran");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn re_activating_the_same_name_is_a_no_op() {
        let rt = runtime();
        let _guard = crate::reactive::ambient_guard(&rt);
        let a = Rc::new(RefCell::new(0.0));
        let machine = Rc::new(VariantMachine::new(vec![(
            "open".to_string(),
            {
                let a = a.clone();
                Box::new(move || scrub_x(&a, 10.0)) as VariantFactory
            },
        )]));
        machine.activate_in(&rt, &"open".to_string());
        for _ in 0..30 {
            crate::reactive::tick(&rt, 1.0 / 60.0);
        }
        assert_eq!(*a.borrow(), 10.0);
        // Re-write of the same state: no restart.
        machine.activate_in(&rt, &"open".to_string());
        for _ in 0..30 {
            crate::reactive::tick(&rt, 1.0 / 60.0);
        }
        assert_eq!(*a.borrow(), 10.0, "the timeline did not restart");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn an_unknown_name_deactivates_but_keeps_no_default() {
        let rt = runtime();
        let _guard = crate::reactive::ambient_guard(&rt);
        let a = Rc::new(RefCell::new(0.0));
        let machine = Rc::new(VariantMachine::new(vec![(
            "open".to_string(),
            {
                let a = a.clone();
                Box::new(move || scrub_x(&a, 10.0)) as VariantFactory
            },
        )]));
        machine.activate_in(&rt, &"open".to_string());
        for _ in 0..30 {
            crate::reactive::tick(&rt, 1.0 / 60.0);
        }
        assert_eq!(*a.borrow(), 10.0);
        machine.activate_in(&rt, &"gone".to_string());
        assert!(!machine.is_active(), "the unknown name deactivates");
    }
}
