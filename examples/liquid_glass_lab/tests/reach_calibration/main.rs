// Responsibility: Measures the minimum sampling reach each shipped port needs, against an oracle.

//! `Reach::sampling` is the one number a port can get wrong in silence.
//!
//! A capture is not a whole surface: `backdrop_rect` copies the layer's rect grown by the
//! reach its passes declare, and leaves the rest of the pooled snapshot holding whatever the
//! slot held before. A pass that taps beyond that region therefore reads *history*, and on a
//! page whose backdrop does not change from frame to frame the history is the same picture,
//! so the frame looks right. Nothing in a compile catches it and looking at it does not
//! either. The measuring scene therefore paints its history a colour no measured frame
//! contains: a tap outside the copied region lands on that colour and cannot hide.
//!
//! The oracle is the same port at a reach of `declared + 64`, which contains everything the
//! shader can read. The smallest reach whose frame equals the oracle's is the reach that port
//! actually needs, and the declared one is asserted against it — either too small (its
//! outermost band reads the slot's history) or too large (every card of the port captures and
//! builds a level chain for pixels it never reads). The backdrop is deliberately hostile:
//! 6 px stripes, narrower than any reach under test, so no offset lands in a flat expanse.
//!
//! `Tap` is measured alongside the ports on purpose: a shader that reads 20 px outward must
//! come out at 20, or the harness has gone blind and every other number here is meaningless.
//!
//! Two card sizes, because two of the four reach expressions scale with `geo.half_min()`: the
//! numbers are for the cards named in `CARDS` and are not constants of the port. Recorded at
//! `frost 20`, `refraction 60`, `depth 48`, `dispersion 30`, radius 28, on a 6 px stripe page,
//! `160x120` then `320x240`:
//!
//! ```text
//!     port   declares    clean at    blended until
//!  android    32 / 56     0 /  0        0 /  0
//!      kit    87 / 87     0 /  0        0 /  0
//!    mac26    65 / 77    26 / 58       18 / 34
//!    mac27   100 / 112   30 / 60       18 / 36
//! baseline    71 / 114    0 /  0        0 /  0
//! verbatim    50 / 93     0 /  0        0 /  0
//! ```
//!
//! Four ports read strictly inside their own box at this configuration: their lens moves the
//! sample point inward, so nothing they sample lies outside the layer rect. Their declared reach
//! is a bound for *other* parameter values of the same shader — `peak_displacement`, the
//! aberration and edge-bleed terms — and is therefore recorded here as slack rather than
//! removed. What the ratchet below forbids is that slack *growing*: a port that starts sampling
//! less than it used to is paying for a capture and a level chain nothing reads.

mod harness;
mod ports;
mod scene;

use harness::{measure, STEP};
use ports::{declared_reach, glass, Port, Tap, TAP};
use riode_primitives::primitives::glass::GlassBackend;
use scene::{Card, CARDS};

use liquid_glass_lab::labs::{LabAndroid, LabKit, LabMac26, LabMac27};

#[test]
fn every_shipped_port_declares_the_reach_it_needs() {
    let ports = [
        Port::of("android", [32.0, 56.0], || LabAndroid::new()),
        Port::of("kit", [87.0, 87.0], || LabKit::new()),
        Port::of("mac26", [47.0, 43.0], || LabMac26::new()),
        Port::of("mac27", [82.0, 76.0], || LabMac27::new()),
        Port::of("baseline", [71.0, 114.0], || {
            glass(20.0, GlassBackend::Baseline)
        }),
        Port::of("verbatim", [50.0, 93.0], || {
            glass(20.0, GlassBackend::Verbatim)
        }),
    ];
    // The harness' own calibration: a pass that reads 20 px outward must measure 20, or the
    // numbers below mean nothing.
    let tap = Port::of("tap", [0.0; 2], || Tap);
    for card in CARDS.map(|(w, h)| Card { w, h }) {
        let measured = measure(tap.name, declared_reach(&Tap, card), &tap.paint, card);
        let measured = measured.clean.unwrap_or(f32::INFINITY);
        assert!(
            (measured - TAP).abs() <= STEP + 0.5,
            "the harness has gone blind on {}x{}: a pass that reads {TAP} px outward measured \
             {measured} px, so every other number here is meaningless",
            card.w,
            card.h
        );
    }
    for (index, card) in CARDS.map(|(w, h)| Card { w, h }).into_iter().enumerate() {
        for port in &ports {
            let declared = (port.declared)(card);
            let needs = measure(port.name, declared, &port.paint, card);
            let clean = needs.clean.unwrap_or(f32::INFINITY);
            assert!(
                clean <= declared + 0.5,
                "{} at {}x{}: the frame is only clean at {clean} px but declares {declared} px — \
                 the capture stops inside the area its shader taps, so its outermost band reads \
                 the slot's history",
                port.name,
                card.w,
                card.h
            );
            let slack = declared - needs.blended.unwrap_or(declared);
            assert!(
                slack <= port.slack[index] + STEP + 0.5,
                "{} at {}x{}: the band is gone at {} px but declares {declared} px — {} px of \
                 capture and level chain no fragment reads, against a recorded {} px: the port \
                 started sampling less than it used to",
                port.name,
                card.w,
                card.h,
                needs.blended.unwrap_or(declared),
                slack,
                port.slack[index]
            );
        }
    }
}
