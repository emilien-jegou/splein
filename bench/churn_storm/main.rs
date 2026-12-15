// Responsibility: Runs the churn workload and records its measured frame window.

mod view;

use riode::foundation::Point;
use riode::input::{GesturePhase, WheelInfo};
use riode::prelude::*;

use view::Arm;

fn main() {
    // Taken before anything is read or allocated: startup is measured from here.
    let process_started_at = std::time::Instant::now();
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let mut run = riode_bench::BenchRun::from_env(process_started_at)
        .expect("the benchmark environment riode-bench run provides");
    let arm = Arm::of(&run.scenario);
    let boxes = view::boxes();
    let rows = view::rows();
    let cards = view::cards();
    run.handle
        .set_metadata("churn_arm", arm.name())
        .expect("record the arm");
    run.handle
        .set_metadata("churn_boxes", boxes)
        .expect("record the box count");
    run.handle
        .set_metadata("churn_rows", rows)
        .expect("record the row count");
    run.handle
        .set_metadata("churn_cards", cards)
        .expect("record the card count");
    if matches!(arm, Arm::Burst) {
        // A high-rate device against a frame that cannot keep up: the driver hands the engine the
        // input a hundred-hertz pointer and a trackpad between two presents, and every one of those
        // events is dispatched on its own.
        let (moves, wheels) = (view::moves(), view::wheels());
        run.handle
            .set_metadata("churn_moves_per_frame", moves)
            .expect("record the pointer burst");
        run.handle
            .set_metadata("churn_wheels_per_frame", wheels)
            .expect("record the wheel burst");
        run.extension.drive_with(move |engine| {
            for sample in 0..moves {
                let x = sweep(sample, 37) * 1000.0;
                let y = sweep(sample, 71) * 740.0;
                engine.queue_pointer_move(x, y);
            }
            for notch in 0..wheels {
                let x = sweep(notch, 53) * 1000.0;
                let y = sweep(notch, 29) * 740.0;
                engine.queue_wheel_event(wheel(nudge(notch, 19) * 6.0, x, y));
            }
        });
    }

    App::config()
        .title("Forcefloat Riode churn storm benchmark")
        .size(1024, 760)
        .resizable(false)
        .background(0x0A0C12)
        .backend_factory(riode_engine_wgpu::create_backend)
        // The embedded face only: a host's font set changes advances and raster cost.
        .system_fonts(false)
        .fps_limit(if run.pacing_hz == 0 {
            FpsLimit::Uncapped
        } else {
            FpsLimit::Custom(run.pacing_hz)
        })
        .extension(run.extension)
        .run(move || view::Page(arm, boxes, rows, cards).into_element());
    run.handle.finish();
}

/// A deterministic sample position in `0.0 .. 1.0`, cheap enough to sit inside the frame.
///
/// Deterministic on purpose: two runs of the same rung must dispatch the same events, or the comparison
/// between them is a comparison of two different workloads.
#[expect(
    clippy::cast_precision_loss,
    reason = "a modulo of two small whole numbers, scaled into a window coordinate"
)]
fn sweep(sample: usize, stride: usize) -> f32 {
    let span = 977_usize;
    ((sample.wrapping_mul(stride).wrapping_add(31)) % span) as f32 / span as f32
}

/// A small signed step for the wheel delta, in lines.
fn nudge(sample: usize, stride: usize) -> f32 {
    let step = (sample.wrapping_mul(stride) % 5) as f32;
    if step < 2.5 {
        step + 1.0
    } else {
        -(step + 1.0)
    }
}

/// One notched wheel delta at a position: no phases, no release velocity, no modifiers.
fn wheel(lines: f32, x: f32, y: f32) -> WheelInfo {
    WheelInfo {
        position: Point::new(x, y),
        delta_x: 0.0,
        delta_y: lines,
        phase: GesturePhase::Moved,
        precise: false,
        release: None,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}
