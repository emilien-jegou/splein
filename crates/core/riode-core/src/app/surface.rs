// Responsibility: The native surface the loop drives, as a trait — what a host other than winit has to answer.

//! Nine questions and two handles.
//!
//! The loop drives one or more surfaces, and until this trait existed it drove `winit` windows: every
//! call it makes on a window is a `winit` call, so a shell `winit` cannot express — a layer surface, an
//! Android `ANativeWindow` handed over by the activity — had to re-implement the loop instead of
//! providing a surface. That is the whole content of `roadmap/platforms.md`, and this is its first
//! half: the loop asks a trait, and `winit` is one implementation.
//!
//! Three rules keep the trait small enough to be honest:
//!
//! - **It is what the loop asks, nothing more.** Not "a window": no title, no maximisation, no
//!   fullscreen. A layer surface can answer all of this and none of that.
//! - **The rasterizer's need is a supertrait.** `HasWindowHandle`/`HasDisplayHandle` are how any GPU
//!   API is handed a surface, so a `Surface` *is* the pair plus the loop's questions — and
//!   `Arc<dyn Surface>` therefore reaches `wgpu` with no adapter type in between.
//! - **A size arrives, it is not created.** `winit` gives a window a size at construction and a layer
//!   surface learns its size from a `configure` afterwards, so a size is read here and never assumed.

use std::sync::atomic::{AtomicU64, Ordering};

use super::imports::*;

/// The identity a surface routes by.
///
/// Allocated by the surface itself rather than derived from anything the platform reports: `winit`'s
/// `WindowId` is opaque and has no twin on a compositor, so an id has to be *ours* — unique for the
/// process's life, and never reused, because a map that recycled a key would route an event to a
/// window that no longer exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SurfaceId(u64);

impl SurfaceId {
    /// A freshly allocated id.
    #[must_use]
    pub fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// The id as a number, for a log line or a map key.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}

/// A surface the loop presents into and reads input from.
///
/// Implemented by the host: `winit`'s window here, a layer surface in a platform crate, an
/// `ANativeWindow` when one exists. Nothing in the loop may name a platform type again — that is what
/// the trait is for.
pub trait Surface: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static {
    /// The identity this surface routes by, stable for its life.
    fn id(&self) -> SurfaceId;

    /// Device px per logical px, as the output reports it.
    fn scale_factor(&self) -> f64;

    /// The surface's size in device px.
    fn size(&self) -> (u32, u32);

    /// The rate the output refreshes at, in millihertz, when the host knows it.
    ///
    /// `None` is honest rather than zero: a frame budget that guessed would either spin or sleep
    /// through a refresh, and the caller already defaults sensibly when it hears nothing.
    fn refresh_rate_millihertz(&self) -> Option<u32> {
        None
    }

    /// Asks for one more frame.
    fn request_redraw(&self);

    /// Shows or hides the surface.
    ///
    /// A window declared hidden is created that way and shown on its first frame; nothing else in the
    /// loop hides anything.
    fn set_visible(&self, visible: bool);

    /// Whether the surface is on screen, when the host can say.
    ///
    /// `None` is honest rather than `false`: a compositor does not always tell the client, and a
    /// window declared hidden is created invisible and answers `Some(false)` until its first frame
    /// shows it — which is the fact the bench records as "the window appeared".
    fn is_visible(&self) -> Option<bool>;

    /// Sets the pointer icon over this surface.
    fn set_cursor(&self, cursor: CursorIcon);

    /// Renames the surface, where a name means anything.
    ///
    /// A window has a title; a layer surface is named by the app that owns it and a mobile surface has
    /// none at all. The default does nothing, which is the honest answer for the two that cannot.
    fn set_title(&self, _title: &str) {}

    /// Asks the platform for a different size.
    ///
    /// A request, not an assignment: `winit` answers whether it was applied and a compositor answers
    /// with a `configure` that may disagree. Called once, when the hot-reload host re-dresses a hidden
    /// boot window with the chrome its UI declared.
    fn request_size(&self, _width: u32, _height: u32) {}

    /// Whether the platform's input method may compose into this surface.
    fn set_ime_allowed(&self, allowed: bool);

    /// Where the caret is, in logical px, so the input method's panel can avoid covering it.
    fn set_ime_area(&self, area: [f32; 4]);
}
