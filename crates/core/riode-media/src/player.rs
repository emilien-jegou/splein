// Responsibility: The handle a box draws and a control bar drives, and the hook that owns one.

use std::rc::{Rc, Weak};
use std::time::Duration;

use riode_core::reactive::hooks::{current_scope, next_slot, recall_value, remember_value, use_signal};
use riode_core::reactive::ticker::Ticker;
use riode_core::scene::scene_image::SceneImage;

use super::playback::Playback;
use super::source::{VideoError, VideoSource};

/// A clip playing into one live image.
///
/// Cheap to clone: a clone is the same clip, the same handle and the same playhead. Two boxes can draw
/// one clip, and a control bar can pause the picture beside it — which is why this is a handle and not
/// a prop on the tag.
#[derive(Clone)]
pub struct VideoPlayer {
    inner: Rc<Playback>,
}

impl VideoPlayer {
    /// The handle to draw — `<video src={player.image()} />` takes it.
    ///
    /// Reading this subscribes the calling build to the clip's frames, so the box repaints when a new
    /// one is due. That side effect is the point: a handle cloned without it keeps drawing whatever
    /// frame it happened to hold.
    #[must_use]
    pub fn image(&self) -> SceneImage {
        let _ = self.inner.ticks.get();
        self.inner.image()
    }

    /// The current frame's size in device px, `(0, 0)` before the first frame.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.inner.size()
    }

    /// Where the playhead is.
    #[must_use]
    pub fn position(&self) -> Duration {
        self.inner.position()
    }

    /// The stream's length, when the container states one.
    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        self.inner.duration()
    }

    /// Whether frames are being advanced.
    #[must_use]
    pub fn playing(&self) -> bool {
        self.inner.playing()
    }

    /// Whether the stream reached its end. The last frame stays on screen.
    #[must_use]
    pub fn ended(&self) -> bool {
        self.inner.ended()
    }

    /// Why nothing is playing, when nothing is.
    ///
    /// [`VideoError::NoDecoder`] when the app never installed a backend: the box then draws nothing and
    /// the app can say so, instead of showing an empty rectangle it cannot explain.
    #[must_use]
    pub fn error(&self) -> Option<VideoError> {
        self.inner.error()
    }

    /// Starts or resumes. A finished clip starts over.
    pub fn play(&self) {
        self.inner.set_playing(true);
    }

    /// Stops on the frame that is on screen.
    pub fn pause(&self) {
        self.inner.set_playing(false);
    }

    /// Flips between playing and paused.
    pub fn toggle(&self) {
        self.inner.set_playing(!self.inner.playing());
    }

    /// Jumps to `to`, clamped to the stream.
    pub fn seek(&self, to: Duration) {
        self.inner.seek(to);
    }

    /// How loud the clip is, `0.0`..=`1.0`.
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.inner.sound().volume
    }

    /// Whether the clip is silenced.
    #[must_use]
    pub fn muted(&self) -> bool {
        self.inner.sound().muted
    }

    /// Sets the gain. A slider calls this on every drag, so it does no more than hand the number to
    /// the sink.
    pub fn set_volume(&self, volume: f32) {
        let sound = self.inner.sound().with_volume(volume);
        self.inner.set_sound(sound);
    }

    /// Silences or unsilences the clip.
    ///
    /// A muted clip stops being the master clock: the picture then runs on its own timestamps, which
    /// is what lets a player stay silent on a machine with no working audio device.
    pub fn set_muted(&self, muted: bool) {
        let sound = self.inner.sound().with_muted(muted);
        self.inner.set_sound(sound);
    }

    /// Flips the mute, which is what a speaker button does.
    pub fn toggle_muted(&self) {
        self.set_muted(!self.inner.sound().muted);
    }
}

/// The pump: one per clip, advancing it once per frame while it plays.
struct VideoPump {
    cell: Weak<Playback>,
}

impl Ticker for VideoPump {
    fn advance(&mut self, dt: f32) -> bool {
        let Some(inner) = self.cell.upgrade() else {
            return false;
        };
        inner.advance(dt);
        // Retained while the player lives: `is_active` decides whether frames are asked for, and a
        // paused clip that retired its ticker could never be resumed by a click.
        true
    }

    fn is_active(&self) -> bool {
        self.cell.upgrade().is_some_and(|inner| inner.live())
    }

    fn trace_name(&self) -> &'static str {
        "VideoPlayer"
    }
}

/// Hooks one clip to the calling scope: remembered across re-renders, pumped once per frame while it
/// plays.
///
/// A hook, so it is called from a component body like any other — which is also the only way a clip is
/// owned, because a player outside a scope would advance for nobody. The player is remembered by slot,
/// so a re-render keeps the same handle, the same texture and the same playhead; a *different* source
/// at the same slot starts a new clip and releases the old decoder.
pub fn use_video(source: VideoSource) -> VideoPlayer {
    // The counter is a hook in its own right: it is what a view reads to subscribe, and it is declared
    // first so a call from outside a component body fails here, where the message names the mistake,
    // rather than halfway through building a player nothing owns.
    let ticks = use_signal(0u64);
    let scope = current_scope();
    let slot = scope.as_ref().map(next_slot);
    let remembered = match (&scope, slot) {
        (Some(scope), Some(slot)) if scope.is_stable() => {
            recall_value::<Rc<Playback>>(scope, slot)
        }
        _ => None,
    };
    let inner = match remembered {
        Some(inner) => {
            inner.adopt(source);
            inner
        }
        None => {
            let fresh = Rc::new(Playback::open(source, ticks));
            if let (Some(scope), Some(slot)) = (&scope, slot) {
                if scope.is_stable() {
                    remember_value(scope, slot, &fresh);
                }
            }
            fresh
        }
    };
    ensure_pump(&inner);
    VideoPlayer { inner }
}

/// Registers the frame pump for this build generation, once.
fn ensure_pump(inner: &Rc<Playback>) {
    let runtime = inner.ticks.runtime();
    let generation = runtime.borrow().current_build_gen();
    if inner.attached.get() && inner.generation.get() == generation {
        return;
    }
    inner.ticks.register_ticker(Box::new(VideoPump {
        cell: Rc::downgrade(inner),
    }));
    inner.attached.set(true);
    inner.generation.set(generation);
}
