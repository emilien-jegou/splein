// Responsibility: The native file picker a view asks for — its options, its live state, and the hook head.

use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::RefCell;
use riode_toolkit_common::{Availability, BridgeSender, Subscription};
use std::path::PathBuf;
use std::rc::Rc;

use crate::picker_request;

/// One entry of the dialog's file-type dropdown.
///
/// `patterns` are globs, exactly as the portal spells them: `*.png`, `*` for "everything". An empty
/// pattern list is the portal's "any file", which is also what no filter at all means.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileFilter {
    /// What the dropdown shows, e.g. "Images".
    pub label: String,
    /// The globs the entry accepts.
    pub patterns: Vec<String>,
}

impl FileFilter {
    /// A filter called `label` accepting `patterns`.
    #[must_use]
    pub fn new(label: impl Into<String>, patterns: impl IntoIterator<Item = String>) -> Self {
        Self {
            label: label.into(),
            patterns: patterns.into_iter().collect(),
        }
    }
}

/// What the dialog is asked for.
///
/// Builder methods rather than a constructor with eight arguments: a picker is configured once, in a
/// view, and `.filter(..).multiple()` reads as the sentence it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickerOptions {
    /// The dialog's title.
    pub title: String,
    /// Whether more than one file may be chosen.
    pub multiple: bool,
    /// Whether the dialog chooses a folder instead of a file.
    pub directory: bool,
    /// The type dropdown; empty means "any file".
    pub filters: Vec<FileFilter>,
    /// The confirm button's label, when the app wants to say "Open" or "Use this folder".
    pub accept_label: Option<String>,
    /// The name a save dialog starts with.
    pub current_name: Option<String>,
}

impl PickerOptions {
    /// Options for a dialog titled `title`.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Lets the user choose more than one file. Ignored by a save dialog.
    #[must_use]
    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// Chooses a folder instead of a file. Ignored by a save dialog.
    #[must_use]
    pub fn directory(mut self) -> Self {
        self.directory = true;
        self
    }

    /// Adds one entry to the type dropdown.
    #[must_use]
    pub fn filter(mut self, label: &str, patterns: &[&str]) -> Self {
        self.filters.push(FileFilter::new(
            label,
            patterns.iter().map(|pattern| (*pattern).to_string()),
        ));
        self
    }

    /// Names the confirm button.
    #[must_use]
    pub fn accept_label(mut self, label: impl Into<String>) -> Self {
        self.accept_label = Some(label.into());
        self
    }

    /// The file name a save dialog opens with.
    #[must_use]
    pub fn current_name(mut self, name: impl Into<String>) -> Self {
        self.current_name = Some(name.into());
        self
    }
}

/// What a dialog answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    /// The user chose these paths. Length is 2+ only when the dialog allowed it.
    Files(Vec<PathBuf>),
    /// The user dismissed the dialog. Not a failure: nothing happened.
    Cancelled,
    /// The dialog could not run — no portal on the bus, no backend in the sandbox, or the desktop
    /// refused. The string is the detail, and a view should offer a fallback path in this case.
    Failed(String),
}

impl Picked {
    /// The chosen paths, empty when nothing was chosen.
    #[must_use]
    pub fn files(&self) -> &[PathBuf] {
        match self {
            Self::Files(paths) => paths,
            Self::Cancelled | Self::Failed(_) => &[],
        }
    }

    /// The one chosen path, when exactly one was.
    #[must_use]
    pub fn file(&self) -> Option<&PathBuf> {
        match self {
            Self::Files(paths) if paths.len() == 1 => paths.first(),
            _ => None,
        }
    }
}

/// The picker as a view reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PickState {
    /// Nothing has been asked for yet.
    #[default]
    Idle,
    /// The dialog is on screen, waiting on the user.
    Choosing,
    /// The dialog answered. The value stays until the next `open`, so a view can render the result
    /// long after the dialog closed.
    Answered(Picked),
}

/// A native file dialog, live: ask for one, and read what it answered.
///
/// The dialog is the desktop's, not the app's — `xdg-desktop-portal` draws it, so it looks and
/// behaves like every other file dialog on the machine, works inside a Flatpak sandbox, and gives the
/// app a path it may not otherwise be allowed to see (the portal opens the door, not the sandbox).
#[derive(Clone)]
pub struct FilePicker {
    state: Signal<PickState>,
    available: Availability,
    sender: BridgeSender<Picked>,
    /// The pump registration, held for its `Drop`.
    _lease: Option<Subscription>,
}

impl FilePicker {
    /// The detached head: no bus, no pump. Tests drive [`FilePicker::apply`] directly.
    #[must_use]
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        let (_, sender) = riode_toolkit_common::Bridge::<Picked>::channel();
        Self {
            state: Signal::new(Rc::clone(&runtime), PickState::Idle),
            available: Availability::degraded(runtime),
            sender,
            _lease: None,
        }
    }

    /// Takes the lease on this head's pump: the registration ends with the head.
    #[must_use]
    pub(crate) fn with_lease(mut self, lease: Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// Hands the head the sender its backend thread answers through.
    #[must_use]
    pub(crate) fn with_sender(mut self, sender: BridgeSender<Picked>) -> Self {
        self.sender = sender;
        self
    }

    /// What the dialog is doing, as one signal.
    ///
    /// One signal rather than three booleans: "choosing" and "answered" are the same fact seen at two
    /// moments, and a view that read them separately could render a result while a second dialog was
    /// still opening.
    #[must_use]
    pub fn state(&self) -> Signal<PickState> {
        self.state
    }

    /// Whether a portal is present. Turns true the first time a dialog answers, and false when one
    /// could not run — the honest signal for "this machine has no desktop portal".
    #[must_use]
    pub fn available(&self) -> Availability {
        self.available.clone()
    }

    /// Asks for a file (or, with [`PickerOptions::directory`], a folder).
    pub fn open(&self, options: PickerOptions) {
        self.start(picker_request::Request::Open, options);
    }

    /// Asks where to save, and under what name.
    pub fn save(&self, options: PickerOptions) {
        self.start(picker_request::Request::Save, options);
    }

    /// Sends the dialog's answer to the state, from whichever thread it came on.
    ///
    /// The runner of a backend thread calls this through the bridge; a test calls it directly. It is
    /// the one writer of [`PickState`], which is why the transition — chosen or refused, available or
    /// not — lives here and not at the call sites.
    pub fn apply(&self, picked: &Picked) {
        match picked {
            Picked::Failed(_) => self.available.set_available(false),
            Picked::Files(_) | Picked::Cancelled => self.available.set_available(true),
        }
        self.available.set_ready(true);
        self.state.set(PickState::Answered(picked.clone()));
    }

    /// Refuses a second dialog while one is up, then runs the request on its own thread.
    ///
    /// The thread blocks on the portal — the call does not return until the user answers — so it must
    /// not be the reactive thread, and one per request is the whole lifetime of the work.
    fn start(&self, request: picker_request::Request, options: PickerOptions) {
        if matches!(self.state.get(), PickState::Choosing) {
            tracing::warn!("xdg: a file dialog is already open; the second request is dropped");
            return;
        }
        self.state.set(PickState::Choosing);
        let sender = self.sender.clone();
        let spawned = std::thread::Builder::new()
            .name("riode-xdg-picker".into())
            .spawn(move || {
                sender.emit(picker_request::ask(request, &options));
            });
        if let Err(error) = spawned {
            self.apply(&Picked::Failed(format!("cannot start the picker thread: {error}")));
        }
    }
}
