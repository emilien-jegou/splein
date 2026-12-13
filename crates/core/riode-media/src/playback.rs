// Responsibility: The playhead — what a player holds, and the drop-late rule that decides which frame is shown.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use riode_core::reactive::Signal;
use riode_core::scene::scene_image::SceneImage;

use super::decoder::{open_decoder, DecodedFrame, Decoder, Poll};
use super::sound::Sound;
use super::source::{VideoError, VideoSource};

/// How many frames one tick may drain before the clock is consulted again.
///
/// A decoder that is far ahead of the playhead (a seek forward, a stall and then a burst) has frames
/// queued; draining them all in one tick is what "drop late frames" means in practice, but the bound
/// keeps a decoder that never answers `Idle` from owning the frame.
const MAX_DRAIN: usize = 8;

/// Everything a player's clones share: the decoder, the handle it draws into, and the playhead.
pub(crate) struct Playback {
    /// The source this was opened for, so a second render can tell it is the same clip.
    source: RefCell<VideoSource>,
    /// `None` when the source could not be opened — the player then reports why and draws nothing.
    decoder: RefCell<Option<Box<dyn Decoder>>>,
    /// The one place its frames land.
    image: SceneImage,
    /// The timestamp of the frame on screen: the clock's base.
    base: Cell<Duration>,
    /// Seconds since `base`, accumulated from frame ticks. Reset whenever a frame is shown, which is
    /// what keeps the playhead on the stream's own clock instead of on wall time.
    elapsed: Cell<f32>,
    /// A frame that arrived early, held until its timestamp is due.
    pending: RefCell<Option<DecodedFrame>>,
    /// The gain and the mute the app asked for, applied to whatever decoder holds them.
    sound: Cell<Sound>,
    /// The last reading of the backend's clock, when the backend offers one. `Some` means sound is
    /// flowing and the sink is the master; `None` means the frame ticks are.
    master: Cell<Option<Duration>>,
    playing: Cell<bool>,
    ended: Cell<bool>,
    /// Why decoding stopped, when it did.
    error: RefCell<Option<VideoError>>,
    size: Cell<(u32, u32)>,
    duration: Cell<Option<Duration>>,
    /// Bumped once per shown frame; a view that reads it re-runs, which dirties the drawing box.
    pub(crate) ticks: Signal<u64>,
    /// Whether a pump has ever been registered, and for which build generation. Two cells rather than
    /// one `Option`: outside a build window the generation is `None`, so "never attached" and
    /// "attached outside a build" would compare equal and the pump would never register.
    pub(crate) attached: Cell<bool>,
    pub(crate) generation: Cell<Option<u64>>,
}

impl Playback {
    /// Opens `source` and shows nothing yet.
    ///
    /// A source that cannot be opened is kept, with its error, so the view can say why instead of
    /// showing a black box: the player is inert, not broken.
    pub(crate) fn open(source: VideoSource, ticks: Signal<u64>) -> Self {
        let playback = Self::bare(source, ticks);
        // Read out before loading: `load` takes the borrow mutably, and a temporary read held across
        // the call would panic on the same cell.
        let source = playback.source.borrow().clone();
        playback.load(source);
        playback
    }

    /// A playback around a decoder the caller already opened — the door the probes take, because a
    /// probe needs a decoder it can script and the global factory is one per process.
    #[cfg(test)]
    pub(crate) fn from_decoder(
        source: VideoSource,
        decoder: Box<dyn Decoder>,
        ticks: Signal<u64>,
    ) -> Self {
        let playback = Self::bare(source, ticks);
        playback.adopt_decoder(decoder);
        playback
    }

    /// The fields, with nothing opened.
    fn bare(source: VideoSource, ticks: Signal<u64>) -> Self {
        Self {
            source: RefCell::new(source),
            decoder: RefCell::new(None),
            image: SceneImage::new(),
            base: Cell::new(Duration::ZERO),
            elapsed: Cell::new(0.0),
            pending: RefCell::new(None),
            sound: Cell::new(Sound::default()),
            master: Cell::new(None),
            playing: Cell::new(true),
            ended: Cell::new(false),
            error: RefCell::new(None),
            size: Cell::new((0, 0)),
            duration: Cell::new(None),
            ticks,
            attached: Cell::new(false),
            generation: Cell::new(None),
        }
    }

    /// Takes a decoder as the one this playback drives.
    fn adopt_decoder(&self, mut decoder: Box<dyn Decoder>) {
        self.size.set(decoder.size());
        self.duration.set(decoder.duration());
        // A new decoder is a new sink: it starts audible and playing, so the player's own state is
        // put back on it here rather than remembered by the backend.
        decoder.set_sound(self.sound.get());
        decoder.set_playing(self.playing.get());
        *self.decoder.borrow_mut() = Some(decoder);
    }

    /// Opens `source` into this playback, replacing whatever was playing.
    pub(crate) fn load(&self, source: VideoSource) {
        self.release();
        *self.error.borrow_mut() = None;
        *self.source.borrow_mut() = source.clone();
        match open_decoder(&source) {
            Ok(opened) => self.adopt_decoder(opened),
            Err(error) => *self.error.borrow_mut() = Some(error),
        }
        self.base.set(Duration::ZERO);
        self.elapsed.set(0.0);
        self.master.set(None);
        self.ended.set(false);
    }

    /// Adopts a source: the same clip keeps its playhead, a different one starts over.
    pub(crate) fn adopt(&self, source: VideoSource) {
        if *self.source.borrow() == source {
            return;
        }
        self.load(source);
    }

    /// Closes the current decoder and forgets its frames.
    fn release(&self) {
        if let Some(decoder) = self.decoder.borrow_mut().as_mut() {
            decoder.close();
        }
        *self.decoder.borrow_mut() = None;
        *self.pending.borrow_mut() = None;
        self.size.set((0, 0));
        self.duration.set(None);
    }

    /// Whether a tick would move the picture.
    ///
    /// Read from cells only: this answers the pump's `is_active`, which is asked while the runtime is
    /// borrowed, so reading a signal here would panic. The same rule the animated player follows.
    pub(crate) fn live(&self) -> bool {
        self.playing.get()
            && !self.ended.get()
            && self.error.borrow().is_none()
            && self.decoder.borrow().is_some()
    }

    /// Advances the playhead by `dt` and shows the frame that became due, if one did.
    ///
    /// `dt` is only the clock of a *silent* clip. As soon as the backend offers one, the sink's
    /// position is the deadline and the frame ticks stop counting — which is what keeps a picture
    /// beside its sound instead of a minute ahead of it.
    pub(crate) fn advance(&self, dt: f32) {
        if !self.live() {
            return;
        }
        let mut decoder = self.decoder.borrow_mut();
        let Some(decoder) = decoder.as_mut() else {
            return;
        };
        // A silenced clip is not driven by a sink: `dt` counts again, from where the sink had got to.
        // The rule lives here rather than in each backend, so one implementation cannot disagree.
        let master = if self.sound.get().audible() {
            decoder.clock()
        } else {
            None
        };
        self.master.set(master);
        let deadline = match master {
            Some(at) => at,
            None => {
                self.elapsed.set(self.elapsed.get() + dt);
                self.base.get() + Duration::from_secs_f32(self.elapsed.get())
            }
        };
        for _ in 0..MAX_DRAIN {
            let frame = match self.pending.borrow_mut().take() {
                Some(held) => held,
                None => match decoder.poll() {
                    Poll::Frame(frame) => frame,
                    Poll::Idle => return,
                    Poll::Ended => {
                        // The last frame stays on screen; the pump is told by `live` that it is done.
                        self.ended.set(true);
                        return;
                    }
                    Poll::Failed(error) => {
                        tracing::error!(target: "riode::media", %error, "video decoder stopped");
                        *self.error.borrow_mut() = Some(error);
                        return;
                    }
                },
            };
            if frame.pts > deadline {
                // Early: hold it. The playhead does not move, so the clock stays the stream's.
                *self.pending.borrow_mut() = Some(frame);
                return;
            }
            self.show(frame);
        }
    }

    /// Writes `frame` into the handle and moves the clock onto it.
    fn show(&self, frame: DecodedFrame) {
        self.base.set(frame.pts);
        self.elapsed.set(0.0);
        self.size.set((frame.image.width, frame.image.height));
        self.image.write(frame.image);
        self.ticks.update(|count| *count = count.wrapping_add(1));
    }

    /// Jumps to `to` and lets the decoder refill from there.
    pub(crate) fn seek(&self, to: Duration) {
        let clamped = self.duration.get().map_or(to, |total| to.min(total));
        if let Some(decoder) = self.decoder.borrow_mut().as_mut() {
            if let Err(error) = decoder.seek(clamped) {
                tracing::warn!(target: "riode::media", %error, "video seek refused");
                return;
            }
        }
        *self.pending.borrow_mut() = None;
        self.base.set(clamped);
        self.elapsed.set(0.0);
        // The reading in hand describes where the stream used to be.
        self.master.set(None);
        self.ended.set(false);
    }

    pub(crate) fn image(&self) -> SceneImage {
        self.image.clone()
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size.get()
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.duration.get()
    }

    pub(crate) fn position(&self) -> Duration {
        // The sink's own reading when sound is flowing: the playhead is where the clock is, and the
        // frame on screen is allowed to be a frame behind it.
        if let Some(master) = self.master.get() {
            return master;
        }
        self.base.get() + Duration::from_secs_f32(self.elapsed.get())
    }

    pub(crate) fn playing(&self) -> bool {
        self.playing.get()
    }

    pub(crate) fn set_playing(&self, playing: bool) {
        // A finished clip that is asked to play again starts over, which is what every player does and
        // the only behaviour that does not look like a broken button.
        if playing && self.ended.get() {
            self.seek(Duration::ZERO);
        }
        self.playing.set(playing);
        // The backend owns a sink, so a paused clip has to be paused there too — a frozen picture with
        // a running soundtrack is the one bug this whole file exists to avoid.
        if let Some(decoder) = self.decoder.borrow_mut().as_mut() {
            decoder.set_playing(playing);
        }
    }

    /// The gain and the mute the player holds.
    pub(crate) fn sound(&self) -> Sound {
        self.sound.get()
    }

    /// Applies `sound` to the decoder holding the clip.
    ///
    /// Silencing also hands the clock back to the frames, and it does so *without seeking*: the
    /// fallback clock is anchored on the master's last reading, so the playhead carries on from where
    /// the sink had got to rather than jumping to the last frame's timestamp.
    pub(crate) fn set_sound(&self, sound: Sound) {
        self.sound.set(sound);
        if !sound.audible() {
            if let Some(master) = self.master.get() {
                self.base.set(master);
                self.elapsed.set(0.0);
            }
        }
        if let Some(decoder) = self.decoder.borrow_mut().as_mut() {
            decoder.set_sound(sound);
        }
    }

    pub(crate) fn ended(&self) -> bool {
        self.ended.get()
    }

    pub(crate) fn error(&self) -> Option<VideoError> {
        self.error.borrow().clone()
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Some(decoder) = self.decoder.get_mut().as_mut() {
            decoder.close();
        }
    }
}
