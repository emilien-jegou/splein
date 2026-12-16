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
/// Not zero: a release in the same frame as its press is a burst no device sends. The card opens on the
/// press itself (`activate="down"` on both triggers), so this only spaces the gesture — and it is what
/// any release-time measurement must not mistake for engine cost: a driver that holds for one frame
/// makes a release click look one frame slower than a press click, on a path where the frame that
/// dispatches an event is the frame that paints it (`runtime/engine/frame.rs`, `runner/frame_flow.rs`).
const RELEASE_AFTER: usize = 1;

/// How many clicks the `burst` arm makes, and how far apart the events that make them land.
///
/// One *event* per millisecond, alternating press and release: a press that is queued with its own
/// release in the same drain never becomes a click (measured — the card does not mount), because a
/// click is a press the page has seen and a release after it. So a hundred clicks span two hundred
/// milliseconds, and that is the closest this engine can be driven to a click per millisecond.
const BURST_CLICKS: usize = 100;
const BURST_EVENT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1);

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
    /// A hundred presses on the shape button, one per millisecond.
    ///
    /// No device sends this and no person clicks it. The arm exists because the page can be *told*
    /// to do it: it asks whether the input queue backs up under a burst, whether a mount still
    /// waiting on a compile is re-entered, and whether anything on the first-mount path is
    /// quadratic in the number of mounts.
    Burst,
    /// The shape button pressed twice, thirty frames apart.
    ///
    /// The second press mounts a card whose compositions and pipelines this process has already
    /// built, so `reopen - open` is **the pipeline build and nothing else** — the one subtraction
    /// that separates "this frame is slow" from "this frame is the first to need this material".
    /// It is the arm that answers whether a mount costs anything once the material is resident.
    Reopen,
}

impl Arm {
    /// The arm a scenario's last id segment names.
    fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("open") => Self::Open,
            Some("place") => Self::Place,
            Some("reopen") => Self::Reopen,
            Some("burst") => Self::Burst,
            _ => Self::Idle,
        }
    }

    /// The name this arm records as metadata.
    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Open => "open",
            Self::Place => "place",
            Self::Reopen => "reopen",
            Self::Burst => "burst",
        }
    }

    /// The frame the card is opened on, when this arm opens one.
    fn opens_at(self) -> Option<usize> {
        match self {
            Self::Idle => None,
            Self::Open | Self::Place | Self::Reopen | Self::Burst => Some(click_at()),
        }
    }

    /// The frame the same button is pressed again, when this arm presses it twice.
    ///
    /// Spaced so the first mount has finished another way: the card is closed by a press on the
    /// same button, and thirty frames is longer than the eleven a first mount was measured at.
    fn reopens_at(self) -> Option<usize> {
        matches!(self, Self::Reopen).then(|| click_at() + 30)
    }

    /// The frame a cell is picked on, when this arm picks one.
    fn picks_at(self) -> Option<usize> {
        // Far enough after the card's own mount that the two never overlap: a pick on the open frame
        // would be one frame of two first mounts, and neither would be attributable.
        matches!(self, Self::Place).then(|| click_at() + 8)
    }
}

/// A press the script makes: which box it lands on, and the action name it is recorded under.
///
/// The name is part of the press rather than derived from the box because two presses on the same
/// box are different measurements — `open-picker` and `reopen-picker` are a first mount and a
/// repeat, and the store keeps their latencies apart only if they are named apart.
#[derive(Clone, Copy)]
struct Press {
    node: &'static str,
    action: &'static str,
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
    /// When the `burst` arm's first frame ran, and how many of its events have been queued.
    burst_started: Option<std::time::Instant>,
    burst_queued: usize,
    /// Where the burst presses, resolved once.
    ///
    /// Once, because the button is not always resolvable while the page is rebuilding, and a
    /// burst that gave up on those frames would be a burst of fewer clicks under a load it chose
    /// by accident.
    burst_point: Option<(f32, f32)>,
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
    ///
    /// Taken before anything else in the frame: a release is owed before the next press can land,
    /// so a frame that owes one does not also press.
    fn lifting(&self, arm: Arm) -> bool {
        if matches!(arm, Arm::Burst) {
            return false;
        }
        let click_at = click_at();
        [arm.opens_at(), arm.reopens_at(), arm.picks_at()]
            .into_iter()
            .flatten()
            .any(|at| self.frame == at + RELEASE_AFTER)
            || (self.frame == click_at + RELEASE_AFTER && arm.opens_at().is_some())
    }

    /// Queues every burst event this frame owes by the clock.
    ///
    /// Owed, not one-per-frame: the frame clock and the input clock are different clocks, and a
    /// burst drained at the frame's rate would be a different load — a different measurement with
    /// the same name. An even slot presses and an odd one releases, so each click is one slot of
    /// press and one of release.
    fn burst_due(&mut self) -> usize {
        let started = *self.burst_started.get_or_insert_with(std::time::Instant::now);
        let elapsed = started.elapsed();
        let slots = 2 * BURST_CLICKS;
        let due = ((elapsed.as_nanos() / BURST_EVENT_INTERVAL.as_nanos()) as usize).min(slots);
        let owed = due.saturating_sub(self.burst_queued);
        self.burst_queued = due;
        owed
    }

    /// The press this frame makes, if any.
    fn pressing(&self, arm: Arm) -> Option<Press> {
        let shape = Press {
            node: "add-shape",
            action: "open-picker",
        };
        if arm.opens_at() == Some(self.frame) {
            return Some(shape);
        }
        if arm.reopens_at() == Some(self.frame) {
            return Some(Press {
                node: "add-shape",
                action: "reopen-picker",
            });
        }
        if arm.picks_at() == Some(self.frame) {
            return Some(Press {
                node: "cell-0",
                action: "place-shape",
            });
        }
        None
    }
}

/// The centre of the box carrying `key`, in window pixels.
fn centre(engine: &Engine, key: &str) -> Option<(f32, f32)> {
    engine
        .absolute_rect(key)
        .map(|rect| (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5))
}

/// A per-frame readout, off unless `RIODE_DIAG` is set: the splits the store keeps aggregated,
/// printed frame by frame, without the frame trace's per-op overhead.
struct Cost;

impl riode::app::AppExtension for Cost {
    fn on_frame(&mut self, d: &riode::runtime::FrameDiagnostics) {
        if std::env::var_os("RIODE_DIAG").is_none() {
            return;
        }
        let ms = |nanos: Option<u64>| nanos.map_or(0.0, |n| n as f64 / 1e6);
        let t = &d.timings;
        let r = &d.renderer;
        eprintln!(
            "cost frame={} presented={} total={:.2} pre_encode={:.2} encode={:.2} acquire={:.2} present_call={:.2} ops={} passes={} draws={} events={} wait={:.2}",
            d.frame_index,
            d.presented,
            ms(Some(t.total.as_nanos() as u64)),
            ms(r.pre_encode_cpu_ns),
            ms(r.encode_submit_cpu_ns),
            ms(r.acquire_cpu_ns),
            ms(r.present_call_cpu_ns),
            r.scene_ops.unwrap_or(0),
            r.passes.unwrap_or(0),
            r.draw_calls.unwrap_or(0),
            d.input_events.total(),
            ms(d.input_wait.map(|wait| wait.as_nanos() as u64)),
        );
    }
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
    let mut script = Script::default();
    let burst = arm == Arm::Burst;
    let observe_at = arm
        .picks_at()
        .or(arm.reopens_at())
        .or(arm.opens_at())
        .map_or(0, |at| at + 4);
    run.extension.drive_with(move |engine| {
        script.frame += 1;
        if burst {
            // The burst owns the pointer once it starts: its presses are paced by the wall clock,
            // and a frame that owes none queues none.
            if script.burst_point.is_none() {
                script.burst_point = centre(engine, "add-shape");
            }
            let owed = script.burst_due();
            if owed > 0 {
                let Some((x, y)) = script.burst_point else {
                    return;
                };
                for _ in 0..owed {
                    let slot = script.burst_queued - owed + 1;
                    if slot % 2 == 1 {
                        let _action = handle.action("burst-picker");
                        engine.queue_pointer_move(x, y);
                        engine.queue_pointer_down(x, y);
                    } else {
                        engine.queue_pointer_up(x, y);
                    }
                }
            }
            if let Some(outcome) = script.observe(engine, observe_at) {
                script.outcome = Some(outcome);
                drop(handle.set_metadata("canvas_outcome", outcome));
            }
            return;
        }
        if let Some(outcome) = script.observe(engine, observe_at) {
            script.outcome = Some(outcome);
            drop(handle.set_metadata("canvas_outcome", outcome));
        }
        // A release is owed before anything else can be pressed, so it is taken first. The frame that
        // lifts the button is the frame the click handler fires on.
        if script.lifting(arm) {
            if let Some((x, y)) = script.held.take() {
                engine.queue_pointer_up(x, y);
            }
            return;
        }
        let Some(press) = script.pressing(arm) else {
            return;
        };
        let Some((x, y)) = centre(engine, press.node) else {
            return;
        };
        {
            let _action = handle.action(press.action);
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
        .extension(Cost)
        .run(|| view::Page().into_element());
    run.handle.finish();
}
