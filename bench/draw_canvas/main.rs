// Responsibility: Runs the draw-canvas workload — the demo's page, clicked by a scripted pointer — and
// records the frame window around the click.

//! The workload this reproduces is the demo's own: the same board, chrome, picker card and shapes, with
//! a pointer the harness drives instead of a person. What it measures is the frame that **first mounts
//! something the page has never drawn** — the picker card, then a placed shape — which is the
//! transition the demo reports as a click that "takes a second to register".
//!
//! The pointer is a driver, not a device, and that is deliberate: `riode-bench` owns the frame clock,
//! so a scripted press lands on a frame the recorder is counting rather than on whichever frame the
//! compositor happened to wake. `RIODE_BENCH_PARAM_CANVAS_CLICK_AT` moves the press; the scenario's
//! `warmup_frames` and the constant below are what keep it inside the measured window.
//!
//! Three arms, and the two deltas are the point: `idle` is the same page with no input at all, so
//! `open - idle` is the price of the card's first mount and nothing else.

mod board;
mod chrome;
mod controls;
mod edit;
mod grid;
mod icons;
mod picker;
mod selection;
mod shapes;
mod view;
mod world;

use riode::prelude::*;
use riode::runtime::Engine;

/// The frame, counted from the app's first, that the scripted pointer presses on.
///
/// A frame index rather than a duration, because the frames before the measured window are warmup and
/// their length is the workload's, not the clock's. `defs.ron` declares twenty warmup frames, so this
/// lands on the tenth measured frame of a hundred-and-twenty-frame window — early enough that the
/// frames before it are the page settling, late enough that the press is inside the window rather
/// than in the warmup where nothing is recorded.
const CLICK_AT: usize = 30;

/// How many frames after the press the pointer lifts, and after the card opens the shape is picked.
///
/// Not zero: a click is a press and a release in two frames, and a card that mounts on the press is a
/// different frame from one that mounts on the release. One frame apart is what a 60 Hz pointer does;
/// zero would test a burst no device sends.
const RELEASE_AFTER: usize = 1;

/// What the scripted pointer does in one run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arm {
    /// Nothing: the page as it steadies, which is what the other two are read against.
    Idle,
    /// One press on the shape button, which mounts the picker card.
    Open,
    /// The press above, then a press on the card's first cell: the shape mounts, the card closes and
    /// the selection ring appears together.
    Place,
}

impl Arm {
    /// The arm a scenario's last id segment names.
    fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("open") => Self::Open,
            Some("place") => Self::Place,
            _ => Self::Idle,
        }
    }

    /// The name this arm records as metadata.
    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Open => "open",
            Self::Place => "place",
        }
    }

    /// The frame the card is opened on, when this arm opens one.
    fn opens_at(self) -> Option<usize> {
        match self {
            Self::Idle => None,
            Self::Open | Self::Place => Some(click_at()),
        }
    }

    /// The frame a cell is picked on, when this arm picks one.
    fn picks_at(self) -> Option<usize> {
        // Far enough after the card's own mount that the two never overlap: a pick on the open frame
        // would be one frame of two first mounts, and neither would be attributable.
        matches!(self, Self::Place).then(|| click_at() + 8)
    }
}

/// The press frame, from the scenario's parameters when it has one.
fn click_at() -> usize {
    riode_bench::count_parameter("canvas_click_at", CLICK_AT)
}

/// The scripted pointer's own state: which frame it is on, and the point it is holding down.
#[derive(Default)]
struct Script {
    /// Frames the hook has run for, which is the count the recorder's warmup is measured in.
    frame: usize,
    /// The point waiting for its release.
    held: Option<(f32, f32)>,
    /// What the pointer's work left on the page, read once the frames after it have settled.
    outcome: Option<&'static str>,
}

impl Script {
    /// One word for what the scripted pointer achieved, read from the tree rather than assumed.
    ///
    /// A click that misses its target and a click that lands are the same events; only the node the
    /// page grew says which happened, and a workload that assumes the mount happened measures the
    /// wrong frame. `none` means the frame to observe had not arrived when the window closed.
    fn observe(&mut self, engine: &Engine, at: usize) -> Option<&'static str> {
        if self.outcome.is_some() || self.frame < at {
            return None;
        }
        Some(if engine.absolute_rect("selection-ring").is_some() {
            "placed"
        } else if engine.absolute_rect("picker").is_some() {
            "open"
        } else {
            "missed"
        })
    }
}

impl Script {
    /// Whether this frame is a frame the script lifts the button on.
    fn lifting(&self, open_at: Option<usize>, pick_at: Option<usize>) -> bool {
        [open_at, pick_at]
            .into_iter()
            .flatten()
            .any(|at| self.frame == at + RELEASE_AFTER)
    }

    /// The node this frame presses, if any.
    fn pressing(&self, open_at: Option<usize>, pick_at: Option<usize>) -> Option<&'static str> {
        if open_at == Some(self.frame) {
            Some("add-shape")
        } else if pick_at == Some(self.frame) {
            Some("cell-0")
        } else {
            None
        }
    }
}

/// The centre of the box carrying `key`, in window pixels.
fn centre(engine: &Engine, key: &str) -> Option<(f32, f32)> {
    engine
        .absolute_rect(key)
        .map(|rect| (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5))
}

fn main() {
    // Taken before anything is read or allocated: startup is measured from here.
    let process_started_at = std::time::Instant::now();
    // What turns a stall into a counted number; `bench/README.md` says why a bench process pays for it.
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let mut run = riode_bench::BenchRun::from_env(process_started_at)
        .expect("the benchmark environment riode-bench run provides");
    let arm = Arm::of(&run.scenario);
    run.handle
        .set_metadata("canvas_arm", arm.name())
        .expect("record the arm");
    run.handle
        .set_metadata("canvas_click_at", click_at() as u64)
        .expect("record the press frame");
    run.handle
        .set_metadata("canvas_outcome", "none")
        .expect("record what the pointer is expected to leave behind");

    // The scripted pointer. Every press is wrapped in a handle action, which is what lets the recorder
    // pair the click with the present that showed it: `action_to_present` is click-to-pixels latency,
    // measured at the boundary that queues the event rather than at the frame that dispatches it.
    let handle = run.handle.clone();
    let (open_at, pick_at) = (arm.opens_at(), arm.picks_at());
    let mut script = Script::default();
    let observe_at = pick_at.or(open_at).map_or(0, |at| at + 4);
    run.extension.drive_with(move |engine| {
        script.frame += 1;
        if let Some(outcome) = script.observe(engine, observe_at) {
            script.outcome = Some(outcome);
            drop(handle.set_metadata("canvas_outcome", outcome));
        }
        // A release is owed before anything else can be pressed, so it is taken first. The frame that
        // lifts the button is the frame the click handler fires on.
        if script.lifting(open_at, pick_at) {
            if let Some((x, y)) = script.held.take() {
                engine.queue_pointer_up(x, y);
            }
            return;
        }
        let Some(key) = script.pressing(open_at, pick_at) else {
            return;
        };
        let Some((x, y)) = centre(engine, key) else {
            return;
        };
        {
            let _action = handle.action(if key == "add-shape" {
                "open-picker"
            } else {
                "place-shape"
            });
            // A device sends the move before the press, and hit-testing is what the move settles.
            engine.queue_pointer_move(x, y);
            engine.queue_pointer_down(x, y);
            script.held = Some((x, y));
        }
    });

    App::config()
        .title("Forcefloat Riode draw-canvas benchmark")
        .size(1500, 940)
        .resizable(false)
        .background(0xFBFBFC)
        .backend_factory(riode_engine_wgpu::create_backend)
        // The embedded face only: a host's font set changes advances and raster cost.
        .system_fonts(false)
        .fps_limit(if run.pacing_hz == 0 {
            FpsLimit::Uncapped
        } else {
            FpsLimit::Custom(run.pacing_hz)
        })
        .extension(run.extension)
        .run(|| view::Page().into_element());
    run.handle.finish();
}
