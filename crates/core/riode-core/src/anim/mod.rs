//! Time-based interpolation, independent of the UI tree.
//!
//! This module answers one question: *given a target that moves, what value should we show
//! right now?* Everything here is pure math over seconds — no nodes, no layout, no pixels.
//! The reactive layer ([`crate::reactive`]) feeds these curves time; the tree binds their
//! outputs to whatever should move.
//!
//! There are two flavors of motion, and picking the wrong one is the most common animation
//! bug in this engine:
//!
//! - **Timed** ([`Tween`] + [`Ease`]): "get there in exactly N seconds along this curve."
//!   Use it for choreography — fades, entrances, anything with a deadline.
//! - **Physics** ([`Spring`], [`track::ScalarTrack`]): "settle toward the target like a
//!   physical spring." Use it for anything the user can interrupt mid-flight — drags,
//!   toggles, FLIP reorder — because a spring adopts live position *and* velocity when
//!   retargeted, so grabbing a moving card never teleports it.
//!
//! [`Transition`] is the adapter that binds either flavor to a signal: the target says
//! *where to go*, the transition decides *how*, and the frame loop supplies the time.
//!
//! # Showcase
//!
//! ```ignore
//! use riode::prelude::*;
//!
//! #[component]
//! fn SlidingPanel(open: Signal<bool>) -> impl IntoElement {
//!     // One target, two personalities: the panel eases open on a deadline…
//!     let x_ease = Transition::ease(0.35).out_cubic().bind(open.map(|o| if o { 0.0 } else { -320.0 }));
//!     // …while the handle follows the pointer with spring physics.
//!     let x_spring = Spring::snappy().bind(open.map(|o| if o { 0.0 } else { -320.0 }));
//!     group().width(320.0).height(480.0).x(x_ease).children([
//!         group().width(24.0).height(480.0).x(x_spring),
//!     ])
//! }
//! ```
//!
//! # Module map
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`clock`] | [`Clock`]: the single frame clock, fixed 120 Hz quantum stepping |
//! | [`ease`] | [`Ease`]: named easing curves (linear, cubic, quint, expo) |
//! | [`spring`] | [`Spring`]/[`SpringState`]: spring parameters + substepped simulation |
//! | [`track`] | [`track::ScalarTrack`]: stateful settling toward a moving target |
//! | [`transition`] | [`Transition`], [`transition::TransitionCell`], [`ControllerHandle`]: signal adapters + playback control |
//! | [`tween`] | [`Tween`], [`tween::Millis`]: duration-bounded interpolation |
//!
//! # Pitfalls
//!
//! - A tween replays from its start on every retarget; a spring continues from where it
//!   is. If your animation "jumps" when the target changes mid-flight, you wanted a spring.
//! - [`ControllerHandle`] (pause/resume/restart/seek) only exists for playbacks created with
//!   [`Transition::playback`] — a `.track()` or `.bind()` transition is fully driven by its
//!   target signal and needs no handle.

mod imports {
    pub(super) use crate::reactive::{
        Animated, Computed, Effect, IntoProp, Prop, Readable, ReactiveRuntime, Signal, Ticker,
    };
    pub(super) use crate::reactive::hooks::current_scope;
    pub(super) use crate::foundation::narrow::{self, Rounding};
    #[cfg(test)]
    pub(super) use crate::reactive::{ambient_guard, tick, use_signal};
    #[cfg(test)]
    pub(super) use crate::reactive::hooks::Cx;
}

pub mod clock;
pub mod config;
mod keyframes;
#[cfg(test)]
mod keyframes_tests;
pub mod ease;
pub mod gate;
pub mod position;
pub mod spring;
pub mod target;
pub mod scrub;
pub mod segment;
pub mod scroll_range;
mod snap;
pub mod stagger;
pub mod timeline;
mod timeline_state;
pub mod timeline_seq;
pub mod track;
pub mod transition;
pub mod variant;
pub mod tween;

#[cfg(test)]
#[path = "transition_tests.rs"]
mod transition_tests;

#[cfg(test)]
#[path = "gate_tests.rs"]
mod gate_tests;

#[cfg(test)]
#[path = "ease_tests.rs"]
mod ease_tests;

#[cfg(test)]
#[path = "target_tests.rs"]
mod target_tests;

#[cfg(test)]
#[path = "snap_tests.rs"]
mod snap_tests;

pub use clock::Clock;
pub use ease::{Curve, Ease};
pub use position::Position;
pub use segment::Segment;
pub use spring::{Spring, SpringState};
pub use stagger::{Stagger, StaggerFrom};
pub use track::{RectTrack, RectVector, ScalarTrack};
pub use target::AnimTarget;
pub use timeline::TimelineHandle;
pub use scrub::{Scrub, scrub_with};
pub use timeline_seq::{animate, animate_with, scrub, timeline};
pub use transition::{ControllerHandle, PlayState, Repeat, Transition, TransitionCell};
pub use variant::{VariantFactory, VariantMachine, bind_variants};
pub use tween::{Millis, Tween};
