// Single responsibility: Frame-rate independent scroll motion — closed forms, regimes, and the exact per-frame step.

//! The autoscroll policy in code. Nothing here touches a signal, a layout pass or a clock: `step` is
//! a pure function of `(state, dt)`, which is why every acceptance value in §15.13 is a unit test.
//!
//! Two rules carry most of the quality:
//!
//! - **Closed forms, never `x += v * dt`.** The rectangle rule's error is largest exactly when a
//!   fling is fastest, and with an exact integral one `step` per frame is right at any refresh rate.
//! - **`Smooth` steers a position, `Drive` steers a velocity.** A wheel asks for *a place*; a fling
//!   and a drag-autoscroll ask for *a speed*. Conflating them is why a retarget normally kills a fling.

/// Wheel: τ = 100 ms, the rate that makes a notched wheel read as one gesture (Apple `.fast`).
pub const LAMBDA_WHEEL: f32 = 10.0;
/// Keys and reveal: a touch crisper than the wheel, because a key press is already discrete.
pub const LAMBDA_KEYS: f32 = 12.0;
/// Drag autoscroll ramp-up: τ = 125 ms, slow enough that a held drag does not lurch.
pub const LAMBDA_ACCEL: f32 = 8.0;
/// A thrown fling, left to itself.
pub const LAMBDA_FLING: f32 = 10.0;
/// A lifted finger's coast: τ = 500 ms, which is AppKit's own momentum (`decelerationRate` 0.998 per
/// millisecond). Five times longer than a throw's, because a trackpad flick is not a thrown drag — it
/// is a hand letting go of something already moving, and the content keeps going for half a second.
pub const LAMBDA_COAST: f32 = 2.0;
/// A deliberate stop: settled in under 100 ms, the budget a released drag gets.
pub const LAMBDA_BRAKE: f32 = 30.0;

/// Legibility cap on a position rule, in viewports per second. Not a feel parameter: past this a
/// jump is a blur rather than a move.
pub const INTENT_CAP: f32 = 4.0;
/// Autoscroll cap, in viewports per second: a screen a second, or the text is unreadable.
pub const AUTO_CAP: f32 = 0.9;
/// Cap on a measured release velocity, in viewports per second. Beyond it a fling is unreadable.
pub const GESTURE_CAP: f32 = 6.0;

/// Distance under which a position rule has arrived.
pub const EPS_X: f32 = 0.05;
/// Speed under which a velocity rule has stopped.
pub const EPS_V: f32 = 2.0;
/// Longest frame honoured. A hitch slows the motion instead of teleporting it.
pub const MAX_STEP_SECS: f32 = 0.1;
/// Apple's rubber-band coefficient, so overscroll resistance scales with the viewport.
pub const RUBBER_C: f32 = 0.55;
/// Rubber-band spring, critically damped: settles in ~200 ms and never bounces.
pub const OMEGA_RB: f32 = 20.0;
/// How long a band may sit untouched before it counts as released, in seconds.
///
/// A mouse wheel has no phases: each notch is one event and nothing ever says the roll has stopped,
/// so silence is the only end a wheel gesture has. `GesturePhase::Ended` covers a trackpad, which
/// reports where its fingers are; a wheel never does. 100 ms is longer than the gap between the
/// notches of a fast roll and short enough that the band starts home as the hand leaves the wheel.
pub const WHEEL_QUIET: f32 = 0.1;

/// Exponential approach of `x` toward `y`: 63 % of the gap closes every `1/λ` seconds.
///
/// Also the velocity law — `damp(v, 0.0, λ, dt)` is the decay of a speed — which is why there is one
/// primitive here and not two.
#[bon::builder]
pub fn damp(x: f32, y: f32, lambda: f32, dt: f32) -> f32 {
    y + (x - y) * (-lambda * dt).exp()
}

/// Exact `∫₀^dt v·e^(-λt) dt` — the distance a decaying speed covers in `dt`.
pub fn integral(v: f32, lambda: f32, dt: f32) -> f32 {
    v * (1.0 - (-lambda * dt).exp()) / lambda
}

/// What a regime is steering. The rate is a parameter, not part of the regime: a fling, a brake and a
/// drag autoscroll are one equation with a different λ and a different target speed.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Regime {
    /// Nothing to do.
    Idle,
    /// Steering a position: `x → target` at `λ`. Wheel, keys, reveal.
    Smooth,
    /// Steering a speed: `v → v_target` at `λ`, integrating `x`. Fling, brake, drag autoscroll.
    Drive,
    /// Out of bounds, springing back to the nearest end.
    Rubber,
}

/// A release the caller just created: what is steering, where it is, and how fast it is going.
///
/// The four values always travel together — a landing is meaningless without the regime that
/// produced it, and a stale velocity is exactly the bug that a loose `(x, v)` pair invites — so they
/// are one argument instead of four (`roadmap/signatures.md`, rule 1).
#[derive(Copy, Clone, Debug)]
pub struct Release {
    /// What is steering: `Drive` for a fling, `Idle` for a stopped drag.
    pub regime: Regime,
    /// Content offset at the moment of release, in logical px.
    pub at: f32,
    /// Speed in logical px/s. Ignored unless `regime` is `Drive`.
    pub velocity: f32,
    /// Decay constant of the regime. Ignored unless `regime` is `Drive`.
    pub lambda: f32,
}

impl Release {
    /// A fling: the offset, its speed, and the λ that decays it.
    pub const fn fling(at: f32, velocity: f32, lambda: f32) -> Self {
        Self {
            regime: Regime::Drive,
            at,
            velocity,
            lambda,
        }
    }

    /// A stopped drag: it lands where it stopped, whatever speed the tracker last saw.
    pub const fn stopped(at: f32) -> Self {
        Self {
            regime: Regime::Idle,
            at,
            velocity: 0.0,
            lambda: 1.0,
        }
    }

    /// Where the motion would come to rest on its own, ignoring the snap points.
    pub fn landing(&self) -> f32 {
        match self.regime {
            Regime::Drive => self.at + self.velocity / self.lambda,
            _ => self.at,
        }
    }
}

/// One axis of scroll motion.
#[derive(Copy, Clone, Debug)]
pub struct ScrollMotion {
    /// Offset in logical px. May leave `[0, max]` while held or mid-fling; [`shown`] maps that.
    pub x: f32,
    /// Speed in logical px/s, same sense as `x`.
    pub v: f32,
    /// Where a position rule is heading.
    pub target: f32,
    /// The speed a velocity rule is steering toward; `0` means "come to rest".
    pub v_target: f32,
    /// The rate the current regime steers with.
    pub lambda: f32,
    pub regime: Regime,
    /// Viewport extent along this axis, refreshed every frame: most caps are a fraction of it.
    pub viewport: f32,
    /// `content - viewport`, i.e. the largest legal offset.
    pub max: f32,
    /// The end a `Rubber` spring is returning to.
    rubber_bound: f32,
    /// Collapses every glide into a jump, in the same frame. §15.10.
    pub reduced_motion: bool,
    /// A pointer gesture owns the offset, so nothing may move it. §15.7.
    pub held: bool,
    /// This axis rubber-bands, refreshed with `max` and `viewport` every frame.
    pub bounce: bool,
    /// How long this axis has been sitting out of bounds with nothing pulling it, in seconds.
    ///
    /// The wheel's release: see [`WHEEL_QUIET`]. Reset by every pull and by anything that places or
    /// springs the offset, so it can only ever measure one band's silence.
    band_idle: f32,
    /// A wheel or a trackpad is pulling this axis past its end.
    ///
    /// A wheel is the one input that overscrolls. On macOS the content offset really does leave the
    /// bounds while the gesture is live — `shown` compresses the excess, and that compression *is*
    /// the band — so the aim has to be allowed out there, and `spring_back` on the gesture's end is
    /// what brings it home. Keys, a reveal and an app-driven offset stay inside.
    pulling: bool,
}

impl Default for ScrollMotion {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl ScrollMotion {
    pub fn new(viewport: f32) -> Self {
        Self {
            x: 0.0,
            v: 0.0,
            target: 0.0,
            v_target: 0.0,
            lambda: LAMBDA_WHEEL,
            regime: Regime::Idle,
            viewport: viewport.max(1.0),
            max: 0.0,
            rubber_bound: 0.0,
            // Read once here and re-read by `step`: the preference is a platform fact
            // that can change while a glide is in flight.
            reduced_motion: riode_core::foundation::reduced_motion(),
            held: false,
            bounce: false,
            pulling: false,
            band_idle: 0.0,
        }
    }

    /// The offset to hand to layout: `x` with Apple's rubber band applied outside the bounds.
    ///
    /// `(1 - 1/(over·c/V + 1))·V` is proportional to the viewport, so a 200 px and a 2000 px window
    /// resist the same way — which a fixed-pixel constant cannot do.
    pub fn shown(&self) -> f32 {
        let ceiling = self.max.max(0.0);
        let clamped = self.x.clamp(0.0, ceiling);
        let over = self.x - clamped;
        if over == 0.0 {
            return clamped;
        }
        let view = self.viewport.max(1.0);
        clamped + over.signum() * (1.0 - 1.0 / (over.abs() * RUBBER_C / view + 1.0)) * view
    }

    /// Movement head-room in px/s, from the live viewport. Never cached: a resize must change the feel
    /// continuously rather than at the next mount.
    pub fn intent_cap(&self) -> f32 {
        INTENT_CAP * self.viewport.max(1.0)
    }

    pub fn gesture_cap(&self) -> f32 {
        GESTURE_CAP * self.viewport.max(1.0)
    }

    /// Adds one wheel or trackpad increment to the aim, past the end when this axis bounces.
    ///
    /// Separate from [`Self::nudge`] because the two differ in exactly one fact — whether the aim may
    /// leave the bounds — and that fact is what makes a trackpad pull a band instead of a stop.
    /// `span` bounds the buffer ahead the same way, so a fast flick cannot aim a viewport and a half
    /// ahead and pay it back out over half a second.
    pub fn pull(&mut self, dx: f32, lambda: f32, span: f32) {
        if self.regime != Regime::Smooth {
            self.target = self.x;
        }
        let aim = (self.target + dx).clamp(self.x - span, self.x + span);
        self.target = aim;
        self.lambda = lambda;
        self.v_target = 0.0;
        self.pulling = true;
        self.band_idle = 0.0;
        self.regime = self.glide(Regime::Smooth);
    }

    /// Moves the offset by one *precise* delta: placed, not amortised.
    ///
    /// A notched wheel asks for a place and has to be smoothed into a gesture, which is what
    /// [`Self::pull`] and `LAMBDA_WHEEL` are for. A trackpad reports the finger's own distance, so
    /// there is nothing to smooth: the content goes where the hand went, in the frame the event
    /// arrives — the same thing [`crate::scroll::drag`] does with a drag, because a two-finger
    /// gesture and a drag are the same input wearing two names. Apple's own scrolling behaves this
    /// way; the glide a trackpad shows is momentum *after* the lift, which is a fling.
    ///
    /// The aim may still leave the bounds, so an overscroll is a band that [`Self::spring_back`]
    /// returns when the lift arrives.
    pub fn track(&mut self, dx: f32, span: f32) {
        if self.regime != Regime::Smooth {
            self.target = self.x;
        }
        let aim = (self.target + dx).clamp(self.x - span, self.x + span);
        self.x = aim;
        self.target = aim;
        self.pulling = true;
        self.band_idle = 0.0;
        self.regime = self.glide(Regime::Smooth);
    }

    /// Aims at a position: wheel, keys or a reveal.
    ///
    /// The target is *not* clamped here: a reveal can be asked for before the first layout pass knows
    /// the extent, and dropping it there would lose the scroll. `step` clamps every frame instead, so
    /// the bound that applies is the one that exists when the motion actually runs.
    pub fn aim(&mut self, target: f32, lambda: f32) {
        self.target = target;
        self.lambda = lambda;
        self.v_target = 0.0;
        self.pulling = false;
        self.regime = self.glide(Regime::Smooth);
    }

    /// Adds intent to the current aim: one wheel notch, one arrow press.
    ///
    /// Rebases on the live offset when the previous regime was a speed rule, so one notch after a
    /// fling moves one line instead of jumping to wherever a stale target sat. `span` bounds how far
    /// ahead the aim may buffer — a wheel flick must not queue a move that takes seconds to pay back.
    pub fn nudge(&mut self, dx: f32, lambda: f32, span: f32) {
        if self.regime != Regime::Smooth {
            self.target = self.x;
        }
        let aim = (self.target + dx).clamp(self.x - span, self.x + span);
        self.aim(aim, lambda);
    }

    /// Steers a speed with nothing to aim at: a released fling.
    pub fn fling(&mut self, v0: f32) {
        self.throw(v0, LAMBDA_FLING);
    }

    /// The same speed rule at a lifted finger's rate: the coast Apple's momentum describes.
    pub fn coast(&mut self, v0: f32) {
        self.throw(v0, LAMBDA_COAST);
    }

    /// A speed with nothing to aim at, decaying at `lambda`. One rule, two rates: a throw and a coast
    /// are the same motion let go of at different strengths.
    fn throw(&mut self, v0: f32, lambda: f32) {
        self.v = v0;
        self.v_target = 0.0;
        self.lambda = lambda;
        self.regime = self.glide(Regime::Drive);
    }

    /// Steers the current velocity deliberately to rest.
    ///
    /// §15.7: a stop is a brake and a throw is a fling, and they are two different rates — the brake is
    /// three times faster, which is what puts a released drag's stop inside the 100 ms budget.
    pub fn brake(&mut self) {
        self.v_target = 0.0;
        self.lambda = LAMBDA_BRAKE;
        if self.v != 0.0 {
            self.regime = self.glide(Regime::Drive);
        }
    }

    /// Steers toward a speed repeatedly fed by an input: drag autoscroll.
    ///
    /// Re-entry keeps `v`, so a pointer that keeps moving is a ramp and not a restart.
    pub fn crawl(&mut self, v_target: f32) {
        self.v_target = v_target;
        self.lambda = LAMBDA_ACCEL;
        if v_target != 0.0 || self.v != 0.0 {
            self.regime = self.glide(Regime::Drive);
        }
    }

    /// Ends a gesture: what a release *means*, in one place.
    ///
    /// Out of bounds, it is a band to return, and the speed it carries is the spring's initial
    /// velocity rather than a fling's — a fling that starts outside the bounds has nowhere to go.
    /// That branch is not conditioned on the speed: pulling the content past the top and stopping
    /// before letting go is the ordinary way to use a trackpad, and treating it as a click left the
    /// band where the finger released it, with no regime running and nothing left to bring it home.
    ///
    /// Inside the bounds the old distinction stands: no speed is a click that lands where the drag
    /// stopped, and speed is a throw.
    pub fn release(&mut self, velocity: f32, bounce: bool) {
        self.held = false;
        self.v = velocity.clamp(-self.gesture_cap(), self.gesture_cap());
        let out = self.x < 0.0 || self.x > self.max.max(0.0);
        if bounce && out {
            self.spring_back();
        } else if self.v == 0.0 {
            self.place(self.x);
        } else {
            self.fling(self.v);
        }
    }

    /// Springs back from an out-of-bounds offset: a gesture released past an end.
    pub fn spring_back(&mut self) {
        self.pulling = false;
        self.band_idle = 0.0;
        if self.x < 0.0 || self.x > self.max.max(0.0) {
            self.rubber_bound = if self.x > 0.0 { self.max.max(0.0) } else { 0.0 };
            self.regime = self.glide(Regime::Rubber);
        }
    }

    /// Places the offset directly, cancelling anything in flight: a drag, a jump, a jump-to-index.
    pub fn place(&mut self, x: f32) {
        self.x = x;
        self.target = x;
        self.pulling = false;
        self.band_idle = 0.0;
        self.v = 0.0;
        self.v_target = 0.0;
        self.regime = Regime::Idle;
    }

    /// Whether the offset is outside the bounds, which is the whole of what a band is.
    fn out_of_bounds(&self) -> bool {
        self.x < 0.0 || self.x > self.max.max(0.0)
    }

    /// Returns a band that nothing is holding any more.
    ///
    /// A band has exactly two owners: a finger, which sets `held` and is released by its own event,
    /// and a wheel, which reports nothing at all. So the wheel's release is derived here — an offset
    /// that has been outside the bounds, untouched, for [`WHEEL_QUIET`] is a gesture that ended. A
    /// held axis never reaches this (`step` returns for it first), and neither does a spring already
    /// running, so nothing can be sprung that something else is still holding.
    fn track_band(&mut self, dt: f32) {
        if self.regime == Regime::Rubber || !self.bounce || !self.out_of_bounds() {
            self.band_idle = 0.0;
            return;
        }
        self.band_idle += dt;
        if self.band_idle >= WHEEL_QUIET {
            self.spring_back();
        }
    }

    /// The range a position rule may aim within: the bounds, widened by one viewport of band while a
    /// wheel is pulling and this axis bounces.
    ///
    /// One viewport is where [`Self::shown`] saturates, so it is the most band a pull can produce:
    /// aiming further would only be paid back on release. An axis that does not bounce aims inside
    /// the bounds, which is also what an unreached reveal gets — `bounce` is only ever set by a
    /// resolve that has measured the viewport.
    fn aim_range(&self) -> (f32, f32) {
        let ceiling = self.max.max(0.0);
        if self.pulling && self.bounce {
            (-self.viewport, ceiling + self.viewport)
        } else {
            (0.0, ceiling)
        }
    }

    /// Whether motion should jump: the per-motion override, or the platform preference.
    ///
    /// The field stays an override so a caller (and a test) can force it for one
    /// scroller; the platform half is the process-wide preference, read at the moment
    /// the decision is made rather than cached at construction.
    pub fn reduced(&self) -> bool {
        self.reduced_motion || riode_core::foundation::reduced_motion()
    }

    /// Whether a glide would be invisible: reduced motion resolves in the frame it is asked for.
    fn glide(&self, regime: Regime) -> Regime {
        if self.reduced() {
            Regime::Idle
        } else {
            regime
        }
    }

    /// True while something still wants a frame: motion in flight, or a gap a position rule has not
    /// closed yet.
    pub fn is_active(&self) -> bool {
        self.regime != Regime::Idle || (self.x - self.target).abs() > EPS_X
    }

    /// One frame. Returns whether another is wanted.
    ///
    /// The ordering is the contract (§15.15): `dt` is clamped first, so a paused window is a strict
    /// no-op; the bounds re-aim happens *before* the integral, so no frame over-travels; and the
    /// `Smooth` cap is applied *after* the closed form, so the curve has no switch point to chatter at.
    pub fn step(&mut self, dt_raw: f32, max: f32, viewport: f32) -> bool {
        let dt = if dt_raw.is_finite() {
            dt_raw.clamp(0.0, MAX_STEP_SECS)
        } else {
            0.0
        };
        self.max = max.max(0.0);
        self.viewport = viewport.max(1.0);
        let (floor, ceiling) = self.aim_range();
        self.target = self.target.clamp(floor, ceiling);
        if dt == 0.0 {
            return self.is_active();
        }
        if self.reduced() {
            let goal = if self.regime == Regime::Drive {
                self.x
            } else {
                self.target
            };
            self.place(goal.clamp(0.0, self.max));
            return false;
        }
        if self.held {
            // The finger owns the offset, and owns it *whole*: the target follows `x` rather than the
            // bounds, or a held band reports itself as a gap still to close — a viewport asking for
            // every frame while nothing may move, which is what a lost pointer-up turns into.
            self.target = self.x;
            self.v = 0.0;
            return false;
        }
        self.track_band(dt);
        match self.regime {
            Regime::Idle => {}
            Regime::Smooth => self.step_smooth(dt),
            Regime::Drive => self.step_drive(dt),
            Regime::Rubber => self.step_rubber(dt),
        }
        self.is_active()
    }

    fn step_smooth(&mut self, dt: f32) {
        let before = self.x;
        let gap = self.target - before;
        let mut next = damp()
            .x(before)
            .y(self.target)
            .lambda(self.lambda)
            .dt(dt)
            .call();
        let limit = self.intent_cap() * dt;
        if (next - before).abs() > limit && gap.abs() > limit {
            next = before + gap.signum() * limit;
        }
        self.x = next;
        let asked = (self.lambda * gap.abs()).min(self.intent_cap());
        self.v = (next - before).signum() * asked * (-self.lambda * dt).exp();
        if (self.target - self.x).abs() < EPS_X {
            self.place(self.target);
        }
    }

    fn step_drive(&mut self, dt: f32) {
        if self.v_target == 0.0 && self.v != 0.0 {
            // Re-aim before moving, never clamp after: the shortened travel is then the whole frame,
            // so a fling lands on the bound with no correction frame.
            let landing = self.v / self.lambda;
            if self.x + landing > self.max {
                self.v = (self.max - self.x) * self.lambda;
            } else if self.x + landing < 0.0 {
                self.v = -self.x * self.lambda;
            }
        }
        let v0 = self.v;
        self.x += self.v_target * dt + integral(v0 - self.v_target, self.lambda, dt);
        self.v = damp()
            .x(v0)
            .y(self.v_target)
            .lambda(self.lambda)
            .dt(dt)
            .call();
        if self.x < 0.0 || self.x > self.max {
            // A crawl can ask for content that is not there; a fling cannot, it was re-aimed.
            self.x = self.x.clamp(0.0, self.max);
            self.v = 0.0;
            if self.v_target != 0.0 {
                self.brake();
            }
            return;
        }
        if self.v_target == 0.0 && self.v.abs() < EPS_V {
            // Settle where it would have stopped, not where the last frame left it: the asymptote is
            // the intended landing point, and stopping 0.2 px short of it is visible on a bound.
            self.place(self.x + self.v / self.lambda);
        }
    }

    fn step_rubber(&mut self, dt: f32) {
        let bound = self.rubber_bound;
        let d0 = self.x - bound;
        let e = (-OMEGA_RB * dt).exp();
        let k = self.v + OMEGA_RB * d0;
        self.x = bound + (d0 + k * dt) * e;
        self.v = (self.v - OMEGA_RB * k * dt) * e;
        let inside = self.x >= 0.0 && self.x <= self.max;
        if (inside || d0.abs() < EPS_X) && self.v.abs() < EPS_V {
            self.place(bound);
        }
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod motion_tests;
