// Responsibility: A frame list playing into one live image — the player an animated picture hands a box.

//! A GIF, an APNG and an app's own frame list differ in where the frames came from, not in what
//! showing them costs: one [`SceneImage`], one texture, one write per frame that is due.
//!
//! The player is a value, not a tag. [`use_animation`] is the hook that owns one — it remembers the
//! player across re-renders and registers a frame-driven pump, so a mounted animated picture keeps
//! the loop awake exactly as long as it is playing. The tag stays a leaf: `<image src={player} />`,
//! because the image leaf already takes either a still or a handle, and a player answers a handle.
//!
//! Two rules the implementation is built around:
//!
//! - **A due frame must dirty the tree.** Writing into the handle is invisible to the chunk cache
//!   until the leaf's config is rebuilt, which is why the player also bumps a counter signal that
//!   [`AnimatedImage::image`] reads: the view that asked for the handle re-runs, the leaf's config
//!   carries the new generation, and the chunk that draws it misses. Without that the first frame
//!   is the only frame, and it looks like a decoder that never delivered.
//! - **The pump answers `is_active` from cells only.** That question is asked while the runtime is
//!   borrowed (`Engine::has_active_motion`), so reading a signal there would panic — a rule this
//!   module inherits from the scroll pump beside it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use super::imports::*;

/// The frame list a player runs, and where its pixels land.
///
/// Cheap to clone: a clone is the same player, the same handle and the same playhead. Two boxes can
/// draw one animation, and a control bar can pause the picture beside it.
#[derive(Clone)]
pub struct AnimatedImage {
    inner: Rc<Inner>,
}

/// The state every clone of one player shares.
struct Inner {
    /// The list, replaceable: a second decode may hand the same player a different animation.
    animation: RefCell<Arc<Animation>>,
    /// Where the frames are drawn from.
    image: SceneImage,
    /// Seconds into the current pass.
    playhead: Cell<f32>,
    /// The frame currently written into `image`, `None` before the first write.
    index: Cell<Option<usize>>,
    playing: Cell<bool>,
    /// Whether a pump has ever been registered, and for which build generation.
    ///
    /// Two cells rather than one `Option`: outside a build window the generation is `None`, so
    /// "never attached" and "attached outside a build" would compare equal and the pump would never
    /// register at all.
    attached: Cell<bool>,
    generation: Cell<Option<u64>>,
    /// Bumped once per due frame; a view that reads it re-runs, which is what dirties the leaf.
    ticks: Signal<u64>,
}

impl Inner {
    /// A player over `animation`, showing its first frame before anything ticks.
    fn new(animation: Arc<Animation>, ticks: Signal<u64>) -> Self {
        let inner = Self {
            animation: RefCell::new(animation),
            image: SceneImage::new(),
            playhead: Cell::new(0.0),
            index: Cell::new(None),
            playing: Cell::new(true),
            attached: Cell::new(false),
            generation: Cell::new(None),
            ticks,
        };
        inner.show(0);
        inner
    }

    /// Whether a tick would move the picture: playing, and more than one frame.
    ///
    /// Read from cells and a non-signal borrow only — see the module note.
    fn live(&self) -> bool {
        self.playing.get() && {
            let animation = self.animation.borrow();
            animation.is_animated() && animation.duration_secs() > 0.0
        }
    }

    /// Advances by `dt` and writes the frame that became due, if any.
    fn advance(&self, dt: f32) {
        if !self.live() {
            return;
        }
        let animation = self.animation.borrow().clone();
        let total = animation.duration_secs();
        let mut t = self.playhead.get() + dt;
        if t >= total {
            // Folded even when it does not loop: `index_at` holds the last frame for a one-shot,
            // and the playhead stops growing so a finished clip cannot drift off its end.
            t = if animation.loops() { t % total } else { total };
        }
        self.playhead.set(t);
        self.show(animation.index_at(t));
    }

    /// Writes the frame at `index` into the handle, once.
    fn show(&self, index: usize) {
        if self.index.get() == Some(index) {
            return;
        }
        let source = {
            let animation = self.animation.borrow();
            let Some(frame) = animation.frame(index) else {
                return;
            };
            frame.source.clone()
        };
        self.index.set(Some(index));
        self.image.write(source);
        self.ticks.update(|count| *count = count.wrapping_add(1));
    }

    /// Adopts a different list, rewinding — a new picture starts at its first frame.
    fn adopt(&self, animation: Arc<Animation>) {
        if *self.animation.borrow() == animation {
            return;
        }
        self.index.set(None);
        self.playhead.set(0.0);
        *self.animation.borrow_mut() = animation;
        self.show(0);
    }
}

impl AnimatedImage {
    /// The handle to draw — `<image src={sticker} />` takes it directly.
    ///
    /// Reading this subscribes the calling build to the player's frames, so the box repaints when a
    /// new one is due. That side effect is the point: a handle cloned without it would keep showing
    /// the frame it happened to be holding.
    #[must_use]
    pub fn image(&self) -> SceneImage {
        let _ = self.inner.ticks.get();
        self.inner.image.clone()
    }

    /// The current frame's size in device px, `(0, 0)` before the first write.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.inner.image.size()
    }

    /// How many frames the list holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.animation.borrow().len()
    }

    /// Whether the list holds no frame at all — only a failed decode produces this.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.animation.borrow().is_empty()
    }

    /// Whether there is anything to animate — a one-frame list is a still.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        self.inner.animation.borrow().is_animated()
    }

    /// Whether frames are being advanced.
    #[must_use]
    pub fn playing(&self) -> bool {
        self.inner.playing.get()
    }

    /// Starts or resumes playback.
    pub fn play(&self) {
        self.inner.playing.set(true);
    }

    /// Stops on whatever frame is on screen.
    pub fn pause(&self) {
        self.inner.playing.set(false);
    }

    /// Flips between playing and paused.
    pub fn toggle(&self) {
        self.inner.playing.set(!self.inner.playing.get());
    }

    /// Jumps to `seconds` into the pass and shows the frame due there.
    ///
    /// The write is immediate, so a scrubber does not wait a frame for the picture to catch up with
    /// the thumb.
    pub fn seek(&self, seconds: f32) {
        let total = self.duration();
        let clamped = seconds.clamp(0.0, total.max(0.0));
        self.inner.playhead.set(clamped);
        let index = self.inner.animation.borrow().index_at(clamped);
        self.inner.show(index);
    }

    /// Seconds into the current pass.
    #[must_use]
    pub fn position(&self) -> f32 {
        self.inner.playhead.get()
    }

    /// One pass through the list, in seconds.
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.inner.animation.borrow().duration_secs()
    }

    /// The index of the frame on screen.
    #[must_use]
    pub fn frame_index(&self) -> usize {
        self.inner.index.get().unwrap_or(0)
    }
}

/// The pump: one per player, advancing it once per frame while it plays.
struct AnimPump {
    cell: Weak<Inner>,
}

impl Ticker for AnimPump {
    fn advance(&mut self, dt: f32) -> bool {
        let Some(inner) = self.cell.upgrade() else {
            return false;
        };
        inner.advance(dt);
        // Retained while the player lives: `is_active` is what decides whether frames are asked
        // for, and a paused player that retired its ticker could never be resumed by a click.
        true
    }

    fn is_active(&self) -> bool {
        self.cell.upgrade().is_some_and(|inner| inner.live())
    }

    fn trace_name(&self) -> &'static str {
        "AnimatedImage"
    }
}

/// Hooks one animation to the calling scope: remembered across re-renders, pumped once per frame
/// while it plays.
///
/// A hook, so it is called from a component body like any other — `use_signal` below is what says so
/// with the reactive layer's own diagnosis if it is not. The player is remembered by slot, so a
/// re-render keeps the same handle, the same texture and the same playhead.
pub fn use_animation(animation: Animation) -> AnimatedImage {
    let animation = Arc::new(animation);
    // The counter is a hook in its own right: it is what a view reads to subscribe, and it is
    // declared first so a call from outside a component body fails here, where the message names
    // the mistake, rather than halfway through building a player nothing owns.
    let ticks = use_signal(0u64);
    let Some(scope) = current_scope() else {
        // No scope object to remember anything in: the player is a plain value that draws its first
        // frame and never advances, which is the honest answer rather than a silent pump.
        return AnimatedImage {
            inner: Rc::new(Inner::new(animation, ticks)),
        };
    };
    let slot = next_slot(&scope);
    let remembered = scope
        .is_stable()
        .then(|| recall_value::<Rc<Inner>>(&scope, slot))
        .flatten();
    let inner = match remembered {
        Some(inner) => {
            inner.adopt(animation);
            inner
        }
        None => {
            let fresh = Rc::new(Inner::new(animation, ticks));
            if scope.is_stable() {
                remember_value(&scope, slot, &fresh);
            }
            fresh
        }
    };
    ensure_pump(&inner);
    AnimatedImage { inner }
}

/// Registers the frame pump for this build generation, once.
fn ensure_pump(inner: &Rc<Inner>) {
    let runtime = inner.ticks.runtime();
    let generation = runtime.borrow().current_build_gen();
    if inner.attached.get() && inner.generation.get() == generation {
        return;
    }
    inner.ticks.register_ticker(Box::new(AnimPump {
        cell: Rc::downgrade(inner),
    }));
    inner.attached.set(true);
    inner.generation.set(generation);
}

impl From<AnimatedImage> for ImageData {
    fn from(player: AnimatedImage) -> Self {
        // The two identities the image leaf already draws: a player's frames are one place in the
        // scene, so they cross as the handle rather than as a snapshot of the frame it holds now.
        Self::Live(player.image())
    }
}

#[cfg(test)]
#[path = "player_tests.rs"]
mod player_tests;
