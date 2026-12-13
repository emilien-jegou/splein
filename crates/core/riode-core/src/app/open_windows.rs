// Responsibility: The keys of the windows on screen, as the one value a view reads to know what is open.

/// The keys of the windows on screen, as one signal a view can read.
///
/// A snapshot rather than a handle to [`Windows`], so that reading it is reactive: the runner writes
/// it whenever the set changes, and a view that maps it repaints. It carries keys rather than handles
/// because that is what an app writes in its own code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWindows(Vec<&'static str>);

impl OpenWindows {
    /// Builds a snapshot from the hub's current set.
    #[must_use]
    pub fn new(keys: Vec<&'static str>) -> Self {
        Self(keys)
    }

    /// Whether `key` is among them.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.0.contains(&key)
    }

    /// Every open key, in declaration order.
    #[must_use]
    pub fn keys(&self) -> &[&'static str] {
        &self.0
    }

    /// How many windows are open. Never zero for a running app: closing the last one ends the loop.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether no window is open, which is only true before the first frame.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
