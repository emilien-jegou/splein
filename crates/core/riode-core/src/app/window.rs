// Responsibility: What a declared window is — its key, its options, how to build its root — and the set that is open.

use crate::dsl::Element;
use rustc_hash::FxHashSet;
use std::cell::RefCell;
use std::rc::Rc;

/// Builds one window's root element.
///
/// Boxed and shared rather than a generic parameter, because a window is opened by the event loop
/// long after the app handed its closure over: the loop has one type for every window, and the
/// closure it calls is the one the app wrote.
pub type RootFactory = Rc<dyn Fn() -> Element>;

/// A declared window's handle.
///
/// It is an index into the app's declaration list, not a platform handle: the key is the identity
/// (`windows.md`), and the index is what a request and the open set carry so no string has to be
/// compared at runtime. Window `0` is always the one `App::config().run(|| …)` declared.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u16);

impl WindowId {
    /// The window `run(|| …)` declared — the one the process was started to show.
    pub const MAIN: Self = Self(0);

    /// The declaration position this handle names.
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The handle for a declaration position, if it fits the index.
    ///
    /// The only caller is [`Windows::declare`], which allocates the positions in order.
    fn at(index: usize) -> Option<Self> {
        u16::try_from(index).ok().map(Self)
    }
}

/// How a declared window is built, and how it looks when it appears.
///
/// A value, not a builder: it is stored in the app's declaration list and read by the event loop at
/// the moment the window is opened, so it must be cheap to copy out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowOptions {
    /// The title bar text.
    pub title: String,
    /// Logical width of the first frame.
    pub width: u32,
    /// Logical height of the first frame.
    pub height: u32,
    /// Whether the window manager may resize it.
    pub resizable: bool,
    /// Whether it appears the moment it is opened.
    ///
    /// `false` hides the window until the UI is built, which is what an app does when a half-drawn
    /// first frame is worse than a late one. The runner shows it on the first frame it presents.
    pub visible: bool,
    /// Whether it opens fullscreen.
    pub fullscreen: bool,
    /// Smallest width the window manager may resize it to, in logical px.
    ///
    /// A minimum is what stops a window whose content cannot reflow below a size from being dragged
    /// into a size that shows nothing.
    pub min_width: Option<u32>,
    /// Smallest height, in logical px.
    pub min_height: Option<u32>,
    /// Whether the window manager draws its title bar and frame.
    ///
    /// `false` is how an app draws its own chrome: the window keeps its handles, and the app paints
    /// and drags the bar itself.
    pub decorated: bool,
    /// The icon a window manager or a task switcher shows for this window.
    pub icon: Option<WindowIcon>,
}

/// An icon, as the pixels a platform can hand to a window manager.
///
/// Straight RGBA8 in row-major order, with no decoder on this side: an app that ships a PNG decodes
/// it where it already depends on a decoder, and a host hands the bytes to the platform. The length
/// is checked once, at construction, because a short buffer is a platform-specific failure that reads
/// as "the icon did not show".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowIcon {
    /// The pixels, RGBA8, row-major, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl WindowIcon {
    /// An icon from `width` × `height` RGBA8 pixels, or `None` when the buffer is the wrong size.
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (width > 0 && height > 0 && rgba.len() == expected).then_some(Self {
            rgba,
            width,
            height,
        })
    }
}

impl WindowOptions {
    /// Options for a window called `title`, `width` × `height` logical px, like every other window.
    #[must_use]
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            width: width.max(1),
            height: height.max(1),
            resizable: true,
            visible: true,
            fullscreen: false,
            min_width: None,
            min_height: None,
            decorated: true,
            icon: None,
        }
    }
}

/// One entry of the app's declaration list.
pub struct WindowDecl {
    /// What the app asks for this window by.
    ///
    /// `&'static str` on purpose: a key has to be resolvable from a view, a config entry and a log
    /// line alike, and none of those can own a `String` — the reactive graph is deliberately free of
    /// string identity, which is why an unknown key is a reported incident rather than a lookup that
    /// quietly finds nothing.
    pub key: &'static str,
    /// Title, size and visibility.
    pub options: WindowOptions,
    /// The closure that builds this window's root.
    pub root: RootFactory,
}

/// A view's ask, queued on the runtime and drained by the event loop after the frame.
///
/// A view cannot open a native surface: the only place a window may be created is the event loop,
/// which holds the platform's window target. So the request is a value, exactly like a clipboard
/// write, and the loop is what acts on it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WindowRequest {
    /// Open the window, building it if it has never been open.
    Show(WindowId),
    /// Close the window. Its state is dropped: reopening starts fresh.
    Hide(WindowId),
}

/// Every window an app declared, which of them are open, and what a view has asked for.
///
/// One of these exists per app and is shared by every window's runtime, because it is the one thing
/// that must cross a window boundary: a view in one window asks for another. Everything else — the
/// viewport, the focus tree, the clipboard mirror — is per-window, which is why the request queue
/// lives here rather than on a runtime.
pub struct Windows {
    decls: Vec<WindowDecl>,
    open: RefCell<FxHashSet<WindowId>>,
    requests: RefCell<Vec<WindowRequest>>,
    popup_requests: RefCell<Vec<super::popup::PopupAsk>>,
}

impl Windows {
    /// An app that has declared no windows yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            decls: Vec::new(),
            open: RefCell::new(FxHashSet::default()),
            requests: RefCell::new(Vec::new()),
            popup_requests: RefCell::new(Vec::new()),
        }
    }

    /// Appends a declared window and answers its handle.
    ///
    /// Two declarations cannot share a key: a second one is ignored and the first handle comes back,
    /// because a key that resolved to two windows would make `use_window().show(key)` a coin toss.
    pub fn declare(
        &mut self,
        key: &'static str,
        options: WindowOptions,
        root: RootFactory,
    ) -> WindowId {
        if let Some(existing) = self.id(key) {
            tracing::warn!("riode: window key {key:?} declared twice; the first declaration wins");
            return existing;
        }
        let index = self.decls.len();
        let id = WindowId::at(index).unwrap_or_else(|| {
            panic!("riode: {} declared windows is more than an id can name", index + 1)
        });
        self.decls.push(WindowDecl { key, options, root });
        id
    }

    /// The handle for a declared key.
    #[must_use]
    pub fn id(&self, key: &str) -> Option<WindowId> {
        self.decls
            .iter()
            .position(|decl| decl.key == key)
            .and_then(WindowId::at)
    }

    /// The declaration a handle names.
    #[must_use]
    pub fn decl(&self, id: WindowId) -> Option<&WindowDecl> {
        self.decls.get(id.index())
    }

    /// Every declared window, in declaration order — window `0` (the main one) first.
    #[must_use]
    pub fn decls(&self) -> &[WindowDecl] {
        &self.decls
    }

    /// Whether a window is on screen.
    #[must_use]
    pub fn is_open(&self, id: WindowId) -> bool {
        self.open.borrow().contains(&id)
    }

    /// The keys of the windows on screen, in declaration order.
    ///
    /// Declaration order rather than opening order: the set a view reads is the app's structure, and
    /// a list that reordered itself when a window was closed and reopened would make a derived signal
    /// fire on something that did not change.
    #[must_use]
    pub fn open_keys(&self) -> Vec<&'static str> {
        let open = self.open.borrow();
        self.decls
            .iter()
            .enumerate()
            .filter(|(index, _)| WindowId::at(*index).is_some_and(|id| open.contains(&id)))
            .map(|(_, decl)| decl.key)
            .collect()
    }

    /// Queues a request for the event loop to act on after the frame.
    pub fn request(&self, request: WindowRequest) {
        self.requests.borrow_mut().push(request);
    }

    /// Takes the queued requests, oldest first.
    pub fn take_requests(&self) -> Vec<WindowRequest> {
        std::mem::take(&mut *self.requests.borrow_mut())
    }

    /// Queues a popup for the event loop to open after the frame.
    ///
    /// Its own queue rather than a [`WindowRequest`] variant, because the two are not the same kind of
    /// thing: a window request names a declaration and is `Copy`, and a popup ask carries the content
    /// to draw and the geometry to place it by. Folding them would mean a `WindowRequest` that is
    /// neither cheap to copy nor comparable.
    pub fn request_popup(&self, ask: super::popup::PopupAsk) {
        self.popup_requests.borrow_mut().push(ask);
    }

    /// Takes the queued popup asks, oldest first.
    pub fn take_popup_requests(&self) -> Vec<super::popup::PopupAsk> {
        std::mem::take(&mut *self.popup_requests.borrow_mut())
    }

    /// Records that a window opened or closed, answering whether the set changed.
    ///
    /// The answer is what decides whether a published [`OpenWindows`] has to be written again: a
    /// request to show a window that is already open is not a change, and a signal written for it
    /// would rebuild every view reading the set.
    pub fn note_open(&self, id: WindowId, open: bool) -> bool {
        if open {
            self.open.borrow_mut().insert(id)
        } else {
            self.open.borrow_mut().remove(&id)
        }
    }
}

impl Default for Windows {
    fn default() -> Self {
        Self::new()
    }
}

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

/// What `use_window()` hands a view: ask for a window, and read which are up.
#[derive(Clone)]
pub struct WindowHandle {
    windows: Rc<Windows>,
    open: crate::reactive::Signal<OpenWindows>,
    /// The window whose runtime this handle was asked from, so a popup names its own parent.
    window: Option<WindowId>,
}

impl WindowHandle {
    /// Binds a handle to the app's declarations and to the signal this window publishes them on.
    pub(crate) fn new(
        windows: Rc<Windows>,
        open: crate::reactive::Signal<OpenWindows>,
        window: Option<WindowId>,
    ) -> Self {
        Self { windows, open, window }
    }

    /// The app's declarations, which is what an ask is queued on.
    pub(crate) fn hub(&self) -> Rc<Windows> {
        Rc::clone(&self.windows)
    }

    /// Which window this handle belongs to, or `None` in a runtime no app booted.
    ///
    /// This is the window whose runtime the view is built in — the one a `key` names, and the one a
    /// popup hangs off.
    #[must_use]
    pub fn window_id(&self) -> Option<WindowId> {
        self.window
    }

    /// Asks the event loop to open `key`, answering whether such a window is declared.
    ///
    /// The answer is about the *key*: `true` means the request was queued, not that a window
    /// appeared. Opening is lazy (`windows.md`), so a window built for the first time takes the
    /// engine's boot time before its first frame; `is_open` is the reactive fact to read.
    pub fn show(&self, key: &str) -> bool {
        self.ask(WindowRequest::Show, key)
    }

    /// Asks the event loop to close `key`, answering whether such a window is declared.
    ///
    /// A closed window's state is dropped: reopening rebuilds the root from scratch, so a half-typed
    /// form does not come back.
    pub fn hide(&self, key: &str) -> bool {
        self.ask(WindowRequest::Hide, key)
    }

    /// Whether `key` is on screen. Reactive: a view that reads it repaints when a window opens.
    ///
    /// Reading the signal in a component body is what subscribes the view. A view that only calls
    /// `show` never reads it and never rebuilds for it, which is the cheap case and the common one.
    #[must_use]
    pub fn is_open(&self, key: &str) -> bool {
        self.open.get().contains(key)
    }

    /// Every open window's key, in declaration order.
    #[must_use]
    pub fn open(&self) -> OpenWindows {
        self.open.get()
    }

    /// Every window the app declared, in declaration order.
    #[must_use]
    pub fn declared(&self) -> Vec<&'static str> {
        self.windows
            .decls()
            .iter()
            .map(|decl| decl.key)
            .collect()
    }

    /// Queues one request, reporting an undeclared key as an incident rather than as a no-op.
    ///
    /// Silence here would be a view that asks for a window nobody declared and gets nothing — the
    /// failure `39Gotchas.mdx` is a list of. The incident names the key and what the app declared.
    fn ask(&self, request: fn(WindowId) -> WindowRequest, key: &str) -> bool {
        match self.windows.id(key) {
            Some(id) => {
                self.windows.request(request(id));
                true
            }
            None => {
                tracing::warn!(
                    "riode: use_window asked for {key:?}, which the app never declared; declared: {:?}",
                    self.declared()
                );
                false
            }
        }
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod window_tests;
