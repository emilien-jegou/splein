// Responsibility: The sound head — nodes and defaults as reactive state, plus the verbs.

use crate::types::SoundNode;
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::rc::Rc;

/// Sound backend events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug)]
pub enum SoundEvent {
    /// A fresh `pw-dump` snapshot: every audio node and the default ids.
    Sync(Vec<SoundNode>, Option<String>, Option<String>),
    /// No PipeWire graph reachable; the head degrades.
    Gone,
}

/// The sound head: every audio node on the PipeWire graph, plus the default
/// sink/source, as reactive state. Nodes are DERIVED state — the dump is the
/// source of truth.
#[derive(Clone)]
pub struct Sound {
    nodes: Signal<Vec<SoundNode>>,
    default_sink: Signal<Option<String>>,
    default_source: Signal<Option<String>>,
    availability: Availability,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Sound {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: tests feed [`SoundEvent`]s through [`Sound::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            nodes: Signal::new(Rc::clone(&runtime), Vec::new()),
            default_sink: Signal::new(Rc::clone(&runtime), None),
            default_source: Signal::new(Rc::clone(&runtime), None),
            availability: Availability::new(runtime),
        }
    }

    /// Every audio node (sinks, sources, streams).
    pub fn nodes(&self) -> Signal<Vec<SoundNode>> {
        self.nodes
    }

    /// The default sink's node id (a wpctl/pw-cli id, not the serial).
    pub fn default_sink(&self) -> Signal<Option<String>> {
        self.default_sink
    }

    /// The default source's node id.
    pub fn default_source(&self) -> Signal<Option<String>> {
        self.default_source
    }

    /// Whether the backing source is alive and current.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &SoundEvent) {
        match event {
            SoundEvent::Sync(nodes, sink, source) => {
                self.availability.set_available(true);
                self.nodes.set(nodes.clone());
                self.default_sink.set(sink.clone());
                self.default_source.set(source.clone());
            }
            SoundEvent::Gone => {
                self.availability.set_available(false);
                self.nodes.set(Vec::new());
                self.default_sink.set(None);
                self.default_source.set(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::ambient_guard;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    #[test]
    fn a_sync_lands_on_the_head() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let sound = Sound::new(rt);
        let node = SoundNode::default();
        sound.handle(&SoundEvent::Sync(
            vec![node],
            Some("54".into()),
            Some("55".into()),
        ));
        assert_eq!(sound.nodes().get().len(), 1);
        assert_eq!(sound.default_sink().get().as_deref(), Some("54"));
        assert_eq!(sound.default_source().get().as_deref(), Some("55"));
        assert!(sound.availability().available().get());
    }

    #[test]
    fn gone_degrades_and_clears() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let sound = Sound::new(rt);
        sound.handle(&SoundEvent::Sync(
            vec![SoundNode::default()],
            Some("54".into()),
            Some("55".into()),
        ));
        sound.handle(&SoundEvent::Gone);
        assert!(sound.nodes().get().is_empty());
        assert_eq!(sound.default_sink().get(), None);
        assert_eq!(sound.default_source().get(), None);
        assert!(!sound.availability().available().get());
    }
}
