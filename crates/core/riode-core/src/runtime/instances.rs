// Responsibility: Records which component identities a build window registered.
//
// Engine state, not reload machinery: the reconciler's rebuild window asks which components a
// rebuild registered, and a reload is one reader of the same answer.

use std::cell::RefCell;

thread_local! {
    static PENDING_NOTES: RefCell<Vec<BuildNote>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub(crate) struct BuildNote {
    pub instance: Box<str>,
    #[cfg(feature = "hot-reload")]
    pub path: &'static str,
    #[cfg(feature = "hot-reload")]
    pub file: &'static str,
}

pub(crate) fn note_build(instance: Box<str>, path: &'static str, source_file: &'static str) {
    // The path and the source file are what a reload reports from; a build without the loop
    // keeps the instance and drops the rest, which is all its scheduler asks for.
    #[cfg(not(feature = "hot-reload"))]
    let _ = (path, source_file);
    PENDING_NOTES.with(|notes| {
        notes.borrow_mut().push(BuildNote {
            instance,
            #[cfg(feature = "hot-reload")]
            path,
            #[cfg(feature = "hot-reload")]
            file: source_file,
        })
    });
}

/// Drains the notes for a reload. Gated: the reload loop is the only drain there is.
#[cfg(feature = "hot-reload")]
pub(crate) fn take_build_notes() -> Vec<BuildNote> {
    PENDING_NOTES.with(|notes| std::mem::take(&mut *notes.borrow_mut()))
}

pub(crate) fn pending_note_len() -> usize {
    PENDING_NOTES.with(|notes| notes.borrow().len())
}

pub(crate) fn peek_note_instances_since(mark: usize) -> Vec<Box<str>> {
    PENDING_NOTES.with(|notes| {
        let notes = notes.borrow();
        notes
            .get(mark..)
            .unwrap_or(&[])
            .iter()
            .map(|note| note.instance.clone())
            .collect()
    })
}
