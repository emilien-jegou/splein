// Responsibility: What a drag from another application carries over this window, as one value.

use std::path::PathBuf;

/// A file drag over the window: what is hovering, and what has landed.
///
/// The desktop's drag and drop has two halves and only one of them crosses the window edge in this
/// direction. *Incoming* is the platform's job — a file manager starts a drag, the compositor tells
/// the window that the pointer entered carrying data, and the window is handed paths. *Outgoing*
/// needs a drag source the window backend does not expose, so it stays absent
/// (`missing-features.md`).
///
/// One value, for the same reason [`ClipboardPayload`](crate::input::ClipboardPayload) is one: a
/// drag carries files or nothing, and "which of several formats do I prefer" is a question nobody
/// should answer twice.
///
/// **Two fields, two lifetimes.** `hovering` is *state*: set while a drag is over the window and
/// cleared when it leaves, so a drop zone can draw itself from it. `dropped` is a *delivery*: the
/// files the most recent drop landed, held until the next one — exactly as the clipboard holds the
/// last thing copied, and for the same reason, that a signal holds a value rather than emptying
/// itself the moment somebody might read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDrop {
    /// The file the drag is carrying, while the pointer is over the window.
    hovering: Option<PathBuf>,
    /// The files the last drop delivered: one list, because one drop is one gesture even when the
    /// platform reports it as several events.
    dropped: Vec<PathBuf>,
}

impl FileDrop {
    /// The value a window with no drag and no drop reports.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The file a drag is carrying over the window, if one is over it right now.
    ///
    /// A drag carrying several files names one of them here: the platform's hover event carries a
    /// single path, and the whole set is only known once it lands. [`Self::is_hovering`] is
    /// therefore the question a drop zone asks — "should I draw my highlight" — and this is what it
    /// can put in a label beside it.
    #[must_use]
    pub fn hovering(&self) -> Option<&std::path::Path> {
        self.hovering.as_deref()
    }

    /// Whether a drag is over the window, whatever it carries.
    #[must_use]
    pub fn is_hovering(&self) -> bool {
        self.hovering.is_some()
    }

    /// The files the last drop delivered. Empty until something lands.
    #[must_use]
    pub fn dropped(&self) -> &[PathBuf] {
        &self.dropped
    }

    /// Records that a drag carrying `path` is over the window, keeping the last delivery.
    pub fn hover_over(&mut self, path: PathBuf) {
        self.hovering = Some(path);
    }

    /// Records that the drag left without dropping, keeping the last delivery.
    pub fn leave(&mut self) {
        self.hovering = None;
    }

    /// Records what landed: the drop's paths replace the last delivery, and the hover ends because
    /// a drop finishes the drag.
    pub fn land(&mut self, paths: Vec<PathBuf>) {
        self.hovering = None;
        if !paths.is_empty() {
            self.dropped = paths;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hover_is_state_and_a_drop_clears_it() {
        let mut state = FileDrop::empty();
        state.hover_over(PathBuf::from("/tmp/a.png"));
        assert!(state.is_hovering());
        assert_eq!(state.hovering(), Some(std::path::Path::new("/tmp/a.png")));
        assert!(state.dropped().is_empty());

        state.land(vec![PathBuf::from("/tmp/a.png")]);
        assert!(!state.is_hovering(), "a drop ends the drag");
        assert_eq!(state.dropped().len(), 1);
    }

    #[test]
    fn a_cancelled_drag_keeps_what_the_last_drop_delivered() {
        let mut state = FileDrop::empty();
        state.land(vec![PathBuf::from("/tmp/b.pdf")]);
        state.hover_over(PathBuf::from("/tmp/c.txt"));
        state.leave();

        assert!(!state.is_hovering());
        assert_eq!(
            state.dropped(),
            [PathBuf::from("/tmp/b.pdf")],
            "the previous drop is still the last thing delivered"
        );
    }

    #[test]
    fn one_gesture_arrives_as_one_list() {
        // The platform reports a multi-file drop as several events; the runner folds them into the
        // one gesture they were, so a view never has to reassemble a drag.
        let mut state = FileDrop::empty();
        state.land(vec![PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.png")]);
        assert_eq!(state.dropped().len(), 2);
    }

    #[test]
    fn landing_nothing_does_not_erase_the_last_delivery() {
        let mut state = FileDrop::empty();
        state.land(vec![PathBuf::from("/tmp/a.png")]);
        state.land(Vec::new());
        assert_eq!(state.dropped().len(), 1);
    }
}
