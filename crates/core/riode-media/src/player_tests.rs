// Responsibility: Proves the playhead — the drop-late rule, the held frame at the end, the still pause.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::runtime::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_core::scene::image::ImageSource;

use super::decoder::{DecodedFrame, Decoder, Poll};
use super::playback::Playback;
use super::sound::Sound;
use super::source::{VideoError, VideoSource};

/// What a test asks the fake decoder afterwards.
#[derive(Clone, Default)]
struct Probe {
    polls: Rc<Cell<usize>>,
    seeks: Rc<RefCell<Vec<Duration>>>,
    /// The gain and the mute that reached the sink, oldest first.
    sounds: Rc<RefCell<Vec<Sound>>>,
    /// The play state that reached the sink, oldest first.
    playing: Rc<RefCell<Vec<bool>>>,
    /// Where the fake sink says it is. `None` is a clip with no sound flowing.
    clock: Rc<Cell<Option<Duration>>>,
}

/// What a fake answers once its scripted list is spent.
enum End {
    Idle,
    Ended,
    Failed,
}

/// A decoder that hands back a scripted list, so the clock can be tested without a codec.
struct Fake {
    frames: std::vec::IntoIter<DecodedFrame>,
    end: End,
    probe: Probe,
}

impl Fake {
    fn boxed(frames: Vec<DecodedFrame>, end: End, probe: Probe) -> Box<Self> {
        Box::new(Self {
            frames: frames.into_iter(),
            end,
            probe,
        })
    }
}

impl Decoder for Fake {
    fn poll(&mut self) -> Poll {
        self.probe.polls.set(self.probe.polls.get() + 1);
        match self.frames.next() {
            Some(frame) => Poll::Frame(frame),
            None => match self.end {
                End::Idle => Poll::Idle,
                End::Ended => Poll::Ended,
                End::Failed => Poll::Failed(VideoError::Failed("scripted".to_owned())),
            },
        }
    }

    fn seek(&mut self, to: Duration) -> Result<(), VideoError> {
        self.probe.seeks.borrow_mut().push(to);
        Ok(())
    }

    fn duration(&self) -> Option<Duration> {
        Some(Duration::from_secs(4))
    }

    fn size(&self) -> (u32, u32) {
        (1, 1)
    }

    fn set_playing(&mut self, playing: bool) {
        self.probe.playing.borrow_mut().push(playing);
    }

    fn set_sound(&mut self, sound: Sound) {
        self.probe.sounds.borrow_mut().push(sound);
    }

    fn clock(&self) -> Option<Duration> {
        self.probe.clock.get()
    }
}

/// A signal on a runtime nobody drives: the playhead is stepped by the test, not by a loop.
///
/// The runtime comes back too, and each test keeps it alive: a `Signal` is a `Copy` handle, so the
/// counter would outlive its engine and every frame write would panic.
fn signal() -> (Signal<u64>, Rc<RefCell<ReactiveRuntime>>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    (Signal::new(Rc::clone(&runtime), 0u64), runtime)
}

/// A frame whose red channel encodes its own timestamp in tenths of a second, so a test can name the
/// frame it sees: 0 s is 0, 500 ms is 5, 1 s is 10.
fn frame(pts: Duration) -> DecodedFrame {
    let shade = u8::try_from(pts.as_millis() / 100).unwrap_or(0);
    DecodedFrame {
        image: ImageSource::from_rgba8(1, 1, vec![shade, 0, 0, 255]),
        pts,
    }
}

fn playback(frames: Vec<DecodedFrame>, end: End) -> (Playback, Probe, Rc<RefCell<ReactiveRuntime>>) {
    let probe = Probe::default();
    let decoder = Fake::boxed(frames, end, probe.clone());
    let (ticks, runtime) = signal();
    let clip = Playback::from_decoder(VideoSource::bytes(Vec::new()), decoder, ticks);
    (clip, probe, runtime)
}

/// The red channel of the frame on screen.
fn shade(clip: &Playback) -> u8 {
    clip.image().frame().data.first().copied().unwrap_or(0)
}

#[test]
fn a_frame_is_shown_when_its_timestamp_is_due_and_never_before() {
    let (clip, _, _rt) = playback(
        vec![
            frame(Duration::ZERO),
            frame(Duration::from_secs(1)),
            frame(Duration::from_secs(2)),
        ],
        End::Ended,
    );

    clip.advance(0.016);
    assert_eq!(clip.position(), Duration::ZERO);

    // Early: the 1 s frame is handed over long before its second is up, so it is held, not shown —
    // the clock has moved half a second and the picture has not.
    clip.advance(0.5);
    assert_eq!(clip.position(), Duration::from_millis(500));
    assert_eq!(shade(&clip), 0);

    // Due: the playhead crosses 1 s and the frame appears.
    clip.advance(0.6);
    assert_eq!(clip.position(), Duration::from_secs(1));
    assert_eq!(shade(&clip), 10);
}

#[test]
fn a_late_frame_is_dropped_rather_than_shown_late() {
    // The decoder is far behind: a second and a half of frames inside one 2.5 s tick.
    let (clip, _, _rt) = playback(
        vec![
            frame(Duration::ZERO),
            frame(Duration::from_millis(500)),
            frame(Duration::from_secs(1)),
            frame(Duration::from_millis(1500)),
        ],
        End::Idle,
    );

    clip.advance(2.5);

    // Everything due is drained and the newest wins: the playhead is the clock's, not the queue's.
    assert_eq!(clip.position(), Duration::from_millis(1500));
    assert_eq!(shade(&clip), 15);
}

#[test]
fn the_last_frame_is_held_at_the_end_of_stream() {
    let (clip, _, _rt) = playback(vec![frame(Duration::ZERO)], End::Ended);

    clip.advance(0.016);
    clip.advance(0.016);
    clip.advance(0.016);

    assert!(clip.ended());
    assert_eq!(shade(&clip), 0);
    // Nothing more is asked for, so the loop goes back to sleeping.
    assert!(!clip.live());
}

#[test]
fn a_paused_clip_asks_for_nothing() {
    let (clip, probe, _rt) = playback(
        vec![frame(Duration::ZERO), frame(Duration::from_secs(1))],
        End::Idle,
    );

    clip.set_playing(false);
    clip.advance(1.0);

    // `advance` returns before it polls when nothing plays, so the decoder is not asked and the
    // playhead does not move: a paused clip costs the loop nothing.
    assert_eq!(probe.polls.get(), 0);
    assert_eq!(clip.position(), Duration::ZERO);
    assert_eq!(shade(&clip), 0);
    assert!(!clip.live());
}

#[test]
fn a_failing_decoder_reports_once_and_stops_the_clock() {
    let (clip, _, _rt) = playback(Vec::new(), End::Failed);

    clip.advance(0.016);

    assert_eq!(clip.error(), Some(VideoError::Failed("scripted".to_owned())));
    assert!(!clip.live());
}

#[test]
fn a_seek_moves_the_playhead_and_asks_the_decoder_too() {
    let (clip, probe, _rt) = playback(vec![frame(Duration::ZERO)], End::Idle);

    clip.seek(Duration::from_millis(1200));
    assert_eq!(clip.position(), Duration::from_millis(1200));

    // Clamped to the stream the fake reports as four seconds long, and the decoder is told each time.
    clip.seek(Duration::from_secs(30));
    assert_eq!(clip.position(), Duration::from_secs(4));
    assert_eq!(
        *probe.seeks.borrow(),
        vec![Duration::from_millis(1200), Duration::from_secs(4)]
    );
}

#[test]
fn playing_again_after_the_end_starts_over() {
    let (clip, _, _rt) = playback(vec![frame(Duration::ZERO)], End::Ended);
    clip.advance(0.016);
    assert!(clip.ended());

    clip.set_playing(true);

    assert!(!clip.ended());
    assert_eq!(clip.position(), Duration::ZERO);
}

#[test]
fn a_source_with_no_backend_is_inert_and_says_why() {
    // Nothing installs a backend in this binary, so the door answers `NoDecoder` rather than panicking.
    let (ticks, _runtime) = signal();
    let clip = Playback::open(VideoSource::file("/nonexistent/clip.mp4"), ticks);

    assert_eq!(clip.error(), Some(VideoError::NoDecoder));
    assert!(!clip.live());
    assert_eq!(clip.size(), (0, 0));
}

#[test]
fn the_sink_is_the_master_clock_and_the_frame_ticks_are_not() {
    let (clip, probe, _rt) = playback(
        vec![frame(Duration::ZERO), frame(Duration::from_secs(1))],
        End::Idle,
    );

    // The sink is 400 ms in after one sixteenth of a second of frame ticks: the playhead is the
    // sound's, so the second-long frame is not due however many ticks have gone by.
    probe.clock.set(Some(Duration::from_millis(400)));
    clip.advance(0.016);
    assert_eq!(clip.position(), Duration::from_millis(400));
    assert_eq!(shade(&clip), 0);

    // The sound crosses the second, and the frame that was waiting becomes due.
    probe.clock.set(Some(Duration::from_secs(1)));
    clip.advance(0.016);
    assert_eq!(clip.position(), Duration::from_secs(1));
    assert_eq!(shade(&clip), 10);
}

#[test]
fn silencing_the_sink_hands_the_clock_back_without_a_seek() {
    let (clip, probe, _rt) = playback(vec![frame(Duration::ZERO)], End::Idle);

    probe.clock.set(Some(Duration::from_millis(700)));
    clip.advance(0.016);
    assert_eq!(clip.position(), Duration::from_millis(700));

    clip.set_sound(Sound::default().with_muted(true));

    // Silenced, and the playhead did not move: the mute reached the sink and nothing was asked for.
    assert_eq!(clip.sound().volume, 1.0);
    assert!(clip.sound().muted);
    assert_eq!(clip.position(), Duration::from_millis(700));
    assert!(probe.seeks.borrow().is_empty());
    assert_eq!(
        probe.sounds.borrow().last(),
        Some(&Sound::default().with_muted(true))
    );

    // The frame ticks are the clock again, and they carry on from where the sink had got to rather
    // than from the frame on screen.
    clip.advance(0.1);
    // A hair over, because the fallback clock is seconds as an `f32`: a millisecond is the unit the
    // player is read in, and it is as exact as this clock gets.
    assert_eq!(clip.position().as_millis(), 800);

    // And unmuting takes the sound back as the master.
    clip.set_sound(Sound::default());
    probe.clock.set(Some(Duration::from_millis(950)));
    clip.advance(0.016);
    assert_eq!(clip.position(), Duration::from_millis(950));
}

#[test]
fn the_sound_and_the_picture_stop_together() {
    let (clip, probe, _rt) = playback(vec![frame(Duration::ZERO)], End::Idle);

    // The decoder is told the player's state the moment it is adopted — a new sink starts playing.
    assert_eq!(*probe.playing.borrow(), vec![true]);

    clip.set_playing(false);
    assert_eq!(*probe.playing.borrow(), vec![true, false]);

    clip.set_playing(true);
    assert_eq!(*probe.playing.borrow(), vec![true, false, true]);
}

#[test]
fn the_volume_is_clamped_to_what_a_sink_accepts() {
    let (clip, probe, _rt) = playback(vec![frame(Duration::ZERO)], End::Idle);

    clip.set_sound(Sound::default().with_volume(2.5));
    assert_eq!(clip.sound().volume, 1.0);

    clip.set_sound(Sound::default().with_volume(-1.0));
    assert_eq!(clip.sound().volume, 0.0);
    // Silence is not mute, but it is not the master clock either.
    assert!(!clip.sound().audible());
    // Every change reached the sink, and the last one is what it is holding.
    assert_eq!(
        probe.sounds.borrow().last(),
        Some(&Sound::default().with_volume(0.0))
    );
}
