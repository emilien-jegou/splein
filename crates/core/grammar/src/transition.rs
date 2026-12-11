// Responsibility: The transition grammar's value types and its entry point — a spring preset,
// spring physics, or an eased duration, parsed into a `Spec` both consumers render.

use super::error::{Error, Result};
use super::Finite;

#[path = "transition_ease.rs"]
mod ease_branch;
#[path = "transition_spring.rs"]
mod spring_branch;
#[path = "transition_timed.rs"]
mod timed_branch;

pub use ease_branch::Ease;

/// The duration a timed transition uses when only a curve is named.
pub const DEFAULT_DURATION: Finite = Finite::constant(0.3);

/// The natural period a spring is built for when only `bounce=` is given.
pub const DEFAULT_SPRING_PERIOD: Finite = Finite::constant(0.6);

/// The mass a spring has when none is stated.
pub const DEFAULT_SPRING_MASS: Finite = Finite::constant(1.0);

/// The named spring shapes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Fast settle carrying a slight overshoot.
    Snappy,
    /// Playful settle with pronounced overshoot.
    Bouncy,
    /// Soft settle that never crosses its target.
    Smooth,
}

impl Preset {
    /// The preset words, as the error messages quote them.
    pub const VOCABULARY: &'static str = "`snappy`, `bouncy` or `smooth`";

    /// A preset from its word, case- and `_`-insensitive.
    pub fn parse(word: &str) -> Option<Self> {
        match super::text::normalize(word).as_str() {
            "snappy" | "default" => Some(Self::Snappy),
            "bouncy" => Some(Self::Bouncy),
            "smooth" => Some(Self::Smooth),
            _ => None,
        }
    }
}

/// The design pair as physics: `bounce` is the overshoot allowed (`0` critical, `1` undamped),
/// `duration` the natural period in seconds, for a mass of `1`.
///
/// Both spellings read this one function — `transition!("spring:bounce=0.4:duration=0.6")` and
/// `Spring::from_feel(0.4, 0.6)` — so the string and the constructor cannot solve to different
/// springs three months apart. `None` when the pair is not a spring: a period at or below zero, a
/// bounce outside `0..=1`, or a period so small that `ω²` is not a finite number.
pub fn feel_physics(bounce: f32, duration: f32) -> Option<Physics> {
    if !duration.is_finite() || duration <= 0.0 || !(0.0..=1.0).contains(&bounce) {
        return None;
    }
    // ζ = 1 - bounce, and critical damping is 2ζω; the natural period fixes ω.
    let omega = std::f32::consts::TAU / duration;
    Physics::new(
        omega * omega,
        2.0 * (1.0 - bounce) * omega,
        DEFAULT_SPRING_MASS.get(),
    )
}

/// A spring's resolved parameters.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Physics {
    /// Restoring force per unit displacement.
    pub stiffness: Finite,
    /// Velocity damping coefficient.
    pub damping: Finite,
    /// Inertial mass.
    pub mass: Finite,
}

impl Physics {
    /// Physics from three numbers, or `None` when one of them is not finite.
    ///
    /// The integrator divides by the mass and multiplies by the stiffness, so a
    /// non-finite parameter is a frame that never settles rather than a wrong
    /// value; the numbers are refused here, where they enter, and every field
    /// downstream is a `Finite` that cannot be.
    pub fn new(stiffness: f32, damping: f32, mass: f32) -> Option<Self> {
        Some(Self {
            stiffness: Finite::new(stiffness)?,
            damping: Finite::new(damping)?,
            mass: Finite::new(mass)?,
        })
    }
}

/// Where a spring came from: a named shape, or physics the author stated.
///
/// The split is deliberate. A preset stays a preset all the way down, so
/// `spring:snappy` compiles to `Transition::snappy()` and is retuned for every
/// app when the preset is — collapsing it to numbers here would freeze today's
/// constants into the caller's build.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Spring {
    /// One of the named shapes.
    Preset(Preset),
    /// Explicit parameters.
    Physics(Physics),
}

/// How a transition moves.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Mode {
    /// Physics: settles toward its target, keeps velocity when interrupted.
    Spring(Spring),
    /// Timed: reaches its target in exactly `duration` seconds along `ease`.
    Timed {
        /// Seconds from start to target.
        duration: Finite,
        /// The curve progress is bent along.
        ease: Ease,
    },
}

/// A parsed transition.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// Spring or timed.
    pub mode: Mode,
}

/// Parses the transition vocabulary (case-insensitive):
///
/// - `spring` — the snappy default.
/// - `spring:snappy` / `spring:bouncy` / `spring:smooth` — a named shape. `:`
///   or a space; both are the same grammar.
/// - `spring:stiffness=400:damping=34` (optionally `mass=`) — physics by name.
/// - `spring:400 34` / `spring:400 34 1` — physics in order.
/// - `spring:bounce=0.4:duration=0.6` — the design pair, resolved into physics.
/// - `ease-out 300ms` / `300ms ease-out` — a curve and a duration, either order.
/// - `cubic-bezier(0.4, 0, 0.2, 1) 250ms` — a custom curve and its duration.
/// - `300ms` — a duration alone, on the default curve.
///
/// `bounce` is the overshoot the spring is allowed: `0` is critically damped (no
/// overshoot), `1` is undamped. `duration` is the natural period — one full
/// oscillation for mass `1`, which is `2π / √stiffness`. Together they state the
/// spring `stiffness`/`damping` also state, so an author who thinks in design
/// terms never does the arithmetic.
pub fn parse(input: &str) -> Result<Spec> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::new(
            0,
            "expected a transition: `spring[:preset]`, `spring:bounce=…:duration=…`, `<ease> <duration>`, or `<duration>`",
        ));
    }
    match spring_parameters(trimmed) {
        Some(parameters) => {
            let base = trimmed.len() - parameters.len();
            Ok(Spec {
                mode: Mode::Spring(spring_branch::spring(parameters, base)?),
            })
        }
        None => timed_branch::timed(trimmed),
    }
}

/// Parses a spring's parameters alone — the vocabulary `spring:…` uses, for a
/// value that states only the spring (`snappy`, `400 34`,
/// `bounce=0.4:duration=0.6`).
pub fn spring(parameters: &str) -> Result<Spring> {
    spring_branch::spring(parameters, 0)
}

/// The parameters after a leading `spring`, or `None` when this is not a spring.
fn spring_parameters(input: &str) -> Option<&str> {
    const HEAD: &str = "spring";
    if !input.get(..HEAD.len())?.eq_ignore_ascii_case(HEAD) {
        return None;
    }
    let rest = &input[HEAD.len()..];
    match rest.chars().next() {
        None => Some(rest),
        Some(separator) if separator == ':' || separator.is_whitespace() => {
            Some(rest[separator.len_utf8()..].trim())
        }
        Some(_) => None,
    }
}

#[cfg(test)]
#[path = "transition_tests.rs"]
mod transition_tests;
