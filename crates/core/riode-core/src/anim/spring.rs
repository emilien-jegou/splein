// Single responsibility: Spring parameters and the stateful simulation that settles them.

use super::transition::Transition;
use super::imports::{narrow, Animated, Readable, Rounding, Signal};

/// Longest frame delta simulated, so a stalled frame cannot teleport a spring.
pub(super) const MAX_DELTA_SECS: f32 = 0.1;
/// Radians of oscillation per substep, well inside the integrator's stability bound of 2.
const RADIAN_BUDGET: f32 = 0.25;
/// Upper bound on substeps, which only engages for pathologically stiff springs.
const MAX_STEPS: u32 = 64;

/// Splits `dt` into numerically stable substeps for an explicit integration of `spring`.
pub(crate) fn stable_substeps(spring: Spring, dt: f32) -> (u32, f32) {
    if !dt.is_finite() {
        return (0, 0.0);
    }
    let dt = dt.min(MAX_DELTA_SECS);
    if dt <= 0.0 {
        return (0, 0.0);
    }
    let frequency = (spring.stiffness / spring.mass.max(f32::EPSILON)).sqrt();
    let budgeted = if frequency > 0.0 {
        RADIAN_BUDGET / frequency
    } else {
        dt
    };
    let steps = narrow::bounded(dt / budgeted, MAX_STEPS, Rounding::Ceil).max(1);
    (steps, dt / steps as f32)
}

/// Tunable spring governing physics-based settling.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spring {
    /// Restoring force in units per second squared per unit displacement.
    pub stiffness: f32,
    /// Velocity damping coefficient resisting motion.
    pub damping: f32,
    /// Inertial mass resisting acceleration.
    pub mass: f32,
    /// Velocity imparted the moment the spring starts moving.
    pub velocity: f32,
}

impl Spring {
    /// Fast settle carrying a slight overshoot.
    pub const fn snappy() -> Self {
        Self::new(400.0, 34.0, 1.0)
    }

    /// Playful settle with pronounced overshoot.
    pub const fn bouncy() -> Self {
        Self::new(250.0, 14.0, 1.0)
    }

    /// Soft settle that never crosses its target.
    pub const fn smooth() -> Self {
        Self::new(180.0, 30.0, 1.0)
    }

    /// Creates a spring from explicit physics parameters.
    pub const fn new(stiffness: f32, damping: f32, mass: f32) -> Self {
        Self {
            stiffness,
            damping,
            mass,
            velocity: 0.0,
        }
    }

    /// A spring authored in design terms: `bounce` is the overshoot it allows (`0` never crosses
    /// its target, `1` never stops crossing it) and `duration` the natural period in seconds.
    ///
    /// This is the Rust half of `transition!("spring:bounce=0.4:duration=0.6")`, and it solves
    /// through the grammar's own [`feel_physics`](riode_grammar::transition::feel_physics) — one
    /// conversion, so the string and the constructor cannot drift into different springs.
    ///
    /// `None` when the pair is not a spring: a period at or below zero, a bounce outside `0..=1`,
    /// or a period small enough that the stiffness is not a finite number.
    ///
    /// ```
    /// # use riode_core::anim::Spring;
    /// let soft = Spring::from_feel(0.0, 0.6).expect("a critically damped 600 ms spring");
    /// assert!((soft.damping_ratio() - 1.0).abs() < 1e-4);
    /// assert!(Spring::from_feel(0.0, 0.0).is_none(), "a zero period is not a spring");
    /// ```
    pub fn from_feel(bounce: f32, duration: f32) -> Option<Self> {
        let physics = riode_grammar::transition::feel_physics(bounce, duration)?;
        Some(Self::new(
            physics.stiffness.get(),
            physics.damping.get(),
            physics.mass.get(),
        ))
    }

    /// This spring as a transition — the one conversion every animation verb below goes
    /// through, so "a spring is a transition" is stated once rather than per method.
    pub fn transition(self) -> Transition {
        Transition::spring(self)
    }

    /// Returns a signal tracking `target` on this spring, and **claims no hook slot** — see
    /// [`Transition::track`].
    pub fn track(self, target: impl Readable<f32> + 'static) -> Signal<f32> {
        self.transition().track(target)
    }

    /// The spring hook: tracks `target` and recalls its cell across rebuilds — see
    /// [`Transition::bind`]. `Spring::snappy().bind(y)` is what `use_spring(y)` was.
    pub fn bind(self, target: impl Readable<f32> + 'static) -> Signal<f32> {
        self.transition().bind(target)
    }

    /// A value you write whose writes settle on this spring — `Spring::snappy().animate(0.0)`,
    /// the spelling `use_spring(0.0)` used to be.
    pub fn animate(self, initial: f32) -> Animated {
        self.transition().animate(initial)
    }

    /// Returns a copy launching with the given velocity, for gesture handoff.
    pub const fn with_velocity(self, velocity: f32) -> Self {
        Self {
            stiffness: self.stiffness,
            damping: self.damping,
            mass: self.mass,
            velocity,
        }
    }

    /// Damping ratio: below one overshoots, one is critical, above one is overdamped.
    pub fn damping_ratio(&self) -> f32 {
        let denominator = 2.0 * (self.stiffness * self.mass).sqrt();
        if denominator > 0.0 {
            self.damping / denominator
        } else {
            f32::INFINITY
        }
    }
}

impl Default for Spring {
    fn default() -> Self {
        Self::snappy()
    }
}

/// Stateful spring simulation integrating a position toward a target.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SpringState {
    /// Current simulated position.
    pub position: f32,
    /// Current simulated velocity in units per second.
    pub velocity: f32,
    /// Rest position the spring is pulled toward.
    pub target: f32,
    /// Parameters governing the pull.
    pub spring: Spring,
}

impl SpringState {
    /// Position error below which the spring counts as at rest.
    pub const POSITION_EPSILON: f32 = 0.005;
    /// Velocity below which the spring counts as at rest.
    pub const VELOCITY_EPSILON: f32 = 0.05;

    /// Starts a spring at `from` heading toward `to` with the spring's launch velocity.
    pub fn new(spring: Spring, from: f32, to: f32) -> Self {
        Self {
            position: from,
            velocity: spring.velocity,
            target: to,
            spring,
        }
    }

    /// Retargets in place, preserving instantaneous position and velocity on interruption.
    pub fn retarget(&mut self, to: f32) {
        self.target = to;
    }

    /// Integrates `dt` seconds, substepping so stiff springs stay numerically stable.
    pub fn advance(&mut self, dt: f32) {
        let (steps, step) = stable_substeps(self.spring, dt);
        for _ in 0..steps {
            self.integrate(step);
        }
    }

    /// Whether the spring has come to rest within tolerance of its target.
    pub fn is_settled(&self) -> bool {
        (self.position - self.target).abs() < Self::POSITION_EPSILON
            && self.velocity.abs() < Self::VELOCITY_EPSILON
    }

    /// Applies one explicit Euler step of `step` seconds.
    fn integrate(&mut self, step: f32) {
        let mass = self.spring.mass.max(f32::EPSILON);
        let force = self.spring.stiffness * (self.target - self.position)
            - self.spring.damping * self.velocity;
        self.velocity += (force / mass) * step;
        self.position += self.velocity * step;
    }
}

impl Spring {
    /// Parses the spring vocabulary — `snappy` (the default), `bouncy`,
    /// `smooth`, `stiffness damping [mass]`, and the design pair
    /// `bounce=…:duration=…`. Case-insensitive.
    ///
    /// The parse *is* `riode_grammar::transition::spring` — the same parser
    /// `transition!("spring:…")` runs at expansion — so this is a rendering, not a
    /// second implementation. The one that used to live here accepted numbers the
    /// grammar refuses: a non-finite stiffness, a negative mass, a density the
    /// integrator answers with `NaN` forever.
    pub fn parse(s: &str) -> Option<Self> {
        use riode_grammar::transition::{Physics, Preset, Spring as Parsed};
        match riode_grammar::transition::spring(s).ok()? {
            Parsed::Preset(Preset::Snappy) => Some(Self::snappy()),
            Parsed::Preset(Preset::Bouncy) => Some(Self::bouncy()),
            Parsed::Preset(Preset::Smooth) => Some(Self::smooth()),
            Parsed::Physics(Physics {
                stiffness,
                damping,
                mass,
            }) => Some(Self::new(stiffness.get(), damping.get(), mass.get())),
        }
    }
}

impl std::str::FromStr for Spring {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Self::parse(s).ok_or_else(|| format!("invalid spring `{s}`; expected snappy, bouncy, smooth, or `stiffness damping [mass]`"))
    }
}


#[cfg(test)]
mod spring_tests {
    use super::Spring;

    /// One parser: the core type renders the grammar, so a spring the grammar
    /// refuses is refused here too. `inf` and `NaN` used to be accepted by this
    /// path alone, and the integrator answers them with a position that never
    /// settles — a frame that repaints for the life of the app.
    #[test]
    fn spring_parse_refuses_non_finite_physics() {
        for word in ["inf 34", "400 nan", "400 34 inf", "400 -1", "400 34 0"] {
            assert_eq!(Spring::parse(word), None, "`{word}` is not a spring");
        }
        assert_eq!(Spring::parse("snappy"), Some(Spring::snappy()));
        assert_eq!(Spring::parse(""), Some(Spring::snappy()), "the default");
        assert_eq!(Spring::parse("400 34"), Some(Spring::new(400.0, 34.0, 1.0)));
        assert!(Spring::parse("bounce=0.4:duration=0.6").is_some(), "the pair");
    }

    /// The design pair reaches the same spring through both spellings, and the bounce it names is
    /// the damping it gets: `bounce` is the overshoot allowed, so `ζ = 1 - bounce`.
    #[test]
    fn the_design_pair_is_one_spring_however_it_is_written() {
        let from_rust = Spring::from_feel(0.4, 0.6).expect("a 600 ms spring with 40 % bounce");
        assert_eq!(
            Spring::parse("bounce=0.4:duration=0.6"),
            Some(from_rust),
            "the string form and the constructor read the same arithmetic"
        );
        assert!(
            (from_rust.damping_ratio() - 0.6).abs() < 1e-4,
            "bounce 0.4 is a ratio of 0.6, got {}",
            from_rust.damping_ratio()
        );
        for bounce in [0.0, 0.25, 0.5, 1.0] {
            let spring = Spring::from_feel(bounce, 0.6).expect("a valid pair");
            assert!(
                (spring.damping_ratio() - (1.0 - bounce)).abs() < 1e-4,
                "bounce {bounce} gave ratio {}",
                spring.damping_ratio()
            );
        }
    }

    /// A pair that is not a spring is refused where it is written, not by a frame that never
    /// settles: no zero period, no bounce outside the overshoot range, no overflowed stiffness.
    #[test]
    fn a_pair_that_is_not_a_spring_is_refused() {
        assert_eq!(Spring::from_feel(0.4, 0.0), None, "a zero period");
        assert_eq!(Spring::from_feel(0.4, -1.0), None, "a negative period");
        assert_eq!(Spring::from_feel(-0.1, 0.6), None, "negative overshoot");
        assert_eq!(Spring::from_feel(1.5, 0.6), None, "more than undamped");
        assert_eq!(Spring::from_feel(0.4, f32::MIN_POSITIVE), None, "ω² overflows");
        assert_eq!(
            Spring::parse("bounce=1.5:duration=0.6"),
            None,
            "the string refuses it too"
        );
    }
}
