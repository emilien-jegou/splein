// Single responsibility: Reactive signal adapters turning target changes into animated values.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::anim::ease::Ease;
use crate::anim::spring::Spring;
use crate::anim::track::ScalarTrack;
use crate::anim::tween::Tween;
use crate::reactive::readable::Readable;
use crate::reactive::runtime::ReactiveRuntime;
use crate::reactive::signal::Signal;
use crate::reactive::ticker::Ticker;

/// How a playback runs once it reaches its target.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    /// Holds the target value and stops.
    #[default]
    Once,
    /// Runs to the target, then back to the start, forever.
    PingPong,
    /// Jumps back to the start and runs again, forever.
    Loop,
}

/// Lifecycle of a controllable animation.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum PlayState {
    /// Advancing on every frame.
    #[default]
    Playing,
    /// Holding its value while retaining progress.
    Paused,
    /// Reached the end of a non-repeating run.
    Finished,
}

/// How a transition produces values over time.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Mode {
    /// Fixed-duration interpolation under an easing curve.
    Timed(Tween),
    /// Physics-based settling that retains velocity across retargets.
    Spring(Spring),
}

impl Mode {
    /// The spring whose parameters govern this mode's settling.
    ///
    /// A tween has no spring of its own, so it integrates with the default one; the result is
    /// never used, because a tween's value comes from its easing curve rather than its track.
    /// The method exists so a caller holding a `TransitionCell` can seed a track without caring
    /// which mode the cell was built in.
    pub fn spring(&self) -> Spring {
        match self {
            Mode::Spring(spring) => *spring,
            Mode::Timed(_) => Spring::default(),
        }
    }
}

/// A declared animation, reusable across any number of signals.
///
/// `bind` adapts a target signal into an animated signal: the target says where to go, the
/// transition decides how, and the frame loop supplies the time. Nothing about the
/// transition reaches into the UI tree, so the same value drives layout, paint, or
/// anything else the caller binds it to.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Transition {
    mode: Mode,
    repeat: Repeat,
    from: Option<f32>,
    to: Option<f32>,
}

impl Transition {
    /// The mode this transition animates in — a timeline reads it to size its steps.
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// Declares a fixed-duration transition, linear by default.
    ///
    /// `Transition::ease(0.25)` *is* `Transition::ease(0.25).linear()`, and the curve is
    /// named only when naming it is the point. It used to take the curve as a second
    /// argument, which made every call site restate a default as if it were a decision —
    /// `ease(1.0, Ease::Linear)` reads as three choices on one line, two of them not
    /// choices. The curve methods below are the sweep that replaced it.
    pub const fn ease(duration: f32) -> Self {
        Self::ease_with(duration, Ease::Linear)
    }

    /// The same, with a duration of zero: every write lands before the next frame.
    ///
    /// Not a fourth mode — a timed transition whose duration is already spent, which is why the
    /// transition stays armed: the next `set` gets the same zero-duration answer, and a caller who
    /// wants the gliding back reaches for the transition they actually meant.
    pub const fn instant() -> Self {
        Self::ease_with(0.0, Ease::Linear)
    }

    /// The same, with the curve stated up front — what `transition!` and
    /// [`Transition::from_spec`] emit, and what a curve held in a variable needs.
    ///
    /// This is the *inner* form: it exists so a macro that already carries both values
    /// does not have to spell a chain, not as the spelling an author reaches for.
    pub const fn ease_with(duration: f32, ease: Ease) -> Self {
        Self {
            mode: Mode::Timed(Tween::new(duration, ease)),
            repeat: Repeat::Once,
            from: None,
            to: None,
        }
    }

    /// Bends a timed transition's progress along `ease`.
    ///
    /// A spring has no curve to bend — it is physics, and a shape applied to one would
    /// have to be ignored — so this leaves a spring alone rather than pretending.
    ///
    /// The custom-bezier spelling goes through the existing constructor rather than a
    /// chain method of its own: `ease(0.25).curve(Ease::curve(Curve { x1, y1, x2, y2 }))`.
    /// The named control points keep the curve readable, and `Ease::curve` clamps `x`
    /// to the spec.
    pub const fn curve(mut self, ease: Ease) -> Self {
        if let Mode::Timed(tween) = self.mode {
            self.mode = Mode::Timed(Tween::new(tween.duration, ease));
        }
        self
    }

    /// Unaccelerated — the shape `Transition::ease` already has.
    pub const fn linear(self) -> Self {
        self.curve(Ease::Linear)
    }

    /// Slow start, arriving at speed.
    pub const fn in_cubic(self) -> Self {
        self.curve(Ease::InCubic)
    }

    /// Fast start, decelerating into the target.
    pub const fn out_cubic(self) -> Self {
        self.curve(Ease::OutCubic)
    }

    /// Slow at both ends.
    pub const fn in_out_cubic(self) -> Self {
        self.curve(Ease::InOutCubic)
    }

    /// A sharper deceleration — the shape a snap wants.
    pub const fn out_quint(self) -> Self {
        self.curve(Ease::OutQuint)
    }

    /// The symmetric quintic.
    pub const fn in_out_quint(self) -> Self {
        self.curve(Ease::InOutQuint)
    }

    /// Almost all of the distance immediately, then a glide to rest.
    pub const fn out_expo(self) -> Self {
        self.curve(Ease::OutExpo)
    }

    /// Declares a physics-based transition that keeps velocity when interrupted.
    pub const fn spring(spring: Spring) -> Self {
        Self {
            mode: Mode::Spring(spring),
            repeat: Repeat::Once,
            from: None,
            to: None,
        }
    }

    /// The obvious spring: snappy, the engine default — fast, with a slight overshoot (damping
    /// ratio 0.85). `Transition::spring(Spring::snappy())`.
    pub const fn snappy() -> Self {
        Self::spring(Spring::snappy())
    }

    /// The obvious spring: soft landing with overshoot. `Transition::spring(Spring::bouncy())`.
    pub const fn bouncy() -> Self {
        Self::spring(Spring::bouncy())
    }

    /// The obvious spring: overdamped glide, settling without crossing. `Transition::spring(Spring::smooth())`.
    pub const fn smooth() -> Self {
        Self::spring(Spring::smooth())
    }

    /// Sets what happens once a self-driven playback reaches its target.
    pub const fn repeat(mut self, repeat: Repeat) -> Self {
        self.repeat = repeat;
        self
    }

    /// Sets the starting value of a self-driven playback.
    pub const fn from(mut self, from: f32) -> Self {
        self.from = Some(from);
        self
    }

    /// Sets the target value of a self-driven playback.
    pub const fn to(mut self, to: f32) -> Self {
        self.to = Some(to);
        self
    }

    /// Parses a transition literal, so motion reads like any other prop:
    /// `Transition::from_str("spring")`, `.x(Transition::from_str("ease-out 300ms").track(target))`.
    ///
    /// Grammar (case-insensitive):
    /// - `"spring"` / `"spring:<preset>"` / `"spring <preset>"` — physics
    ///   (`snappy` default, `bouncy`, `smooth`, or `stiffness damping [mass]`)
    /// - `"<ease> <duration>"` / `"<duration> <ease>"` — timed, e.g.
    ///   `"ease-out 300ms"`, `"0.3s linear"`
    /// - `"<duration>"` alone — timed with the default (`out-cubic`) ease
    ///
    /// Durations: `300ms`, `0.3s`, or a bare number (seconds).
    ///
    /// Named `from_str` (not `from`) because the inherent playback builder
    ///
    /// This is the *secondary*, data-driven form — prefer the typed builders
    /// (`Transition::ease`, `Transition::spring`, `Transition::snappy()` /
    /// `::bouncy()` / `::smooth()`), which fail at compile time on typos.
    /// An unparseable string **panics in debug builds** (naming the offending
    /// string) and degrades to a snappy spring in release (same no-crash
    /// contract as foundation literals) while logging loudly.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match Self::parse(s) {
            Some(t) => t,
            None => {
                let msg = format!("riode: invalid transition `{s}`; expected `spring[:preset]`, `<ease> <duration>`, or `<duration>`; using snappy spring");
                #[cfg(debug_assertions)]
                panic!("{msg}");
                #[cfg(not(debug_assertions))]
                {
                    tracing::error!("{msg}");
                    Self::spring(Spring::snappy())
                }
            }
        }
    }

    /// The parsed form, or `None` when the string is not this grammar — the one
    /// place the run-time answer is chosen, so [`Self::from_str`] and the
    /// `FromStr` impl below cannot disagree.
    pub fn parse(s: &str) -> Option<Self> {
        riode_grammar::transition::parse(s)
            .ok()
            .map(Self::from_spec)
    }

    /// Renders a parsed transition.
    ///
    /// This is the run-time half of the two-consumer rule: the grammar crate
    /// produces one `Spec` (see `roadmap/grammars.md`), the proc macro renders it
    /// as tokens and this function renders it as a value. A preset deliberately
    /// stays a preset — collapsing `spring:snappy` to numbers here would freeze
    /// today's spring constants into every caller while the typed `snappy()` kept
    /// moving.
    ///
    /// Named rather than reached through `From` alone because the inherent
    /// [`Transition::from`] playback builder takes that name: `Transition::from`
    /// at a call site means the builder, always.
    pub fn from_spec(spec: riode_grammar::transition::Spec) -> Self {
        use riode_grammar::transition::{Mode as Parsed, Preset, Spring as ParsedSpring};
        match spec.mode {
            Parsed::Spring(ParsedSpring::Preset(preset)) => match preset {
                Preset::Snappy => Self::snappy(),
                Preset::Bouncy => Self::bouncy(),
                Preset::Smooth => Self::smooth(),
            },
            Parsed::Spring(ParsedSpring::Physics(physics)) => Self::spring(Spring::new(
                physics.stiffness.get(),
                physics.damping.get(),
                physics.mass.get(),
            )),
            Parsed::Timed { duration, ease } => Self::ease_with(duration.get(), Ease::from(ease)),
        }
    }

    /// Duration a playback run takes, or `None` when this transition is a spring.
    fn playback_duration(&self) -> Option<f32> {
        match self.mode {
            Mode::Timed(tween) => Some(tween.duration.max(f32::EPSILON)),
            Mode::Spring(_) => None,
        }
    }

    /// Returns a signal that **tracks** `target` — the curve follows the source, never the
    /// other way round.
    ///
    /// The output starts at the target, so only later changes animate. A spring keeps its
    /// live velocity across target changes, which is what makes interruption seamless.
    ///
    /// The verb is chosen so the sentence agrees with the data: `Transition::ease(0.2)
    /// .track(pointer_x)` is a curve tracking `pointer_x`, and what the argument receives is
    /// nothing at all. The value-side mirror takes the past participle,
    /// [`x.tracked(t)`](crate::reactive::AnimatedExt::tracked), for the same reason.
    ///
    /// `track` claims **no hook slot**: nothing is recalled, so a rebuilt row gets a fresh
    /// follower sitting on its new target. That is the right shape for a one-shot binding and
    /// the wrong one for a row in a reactive list — use [`bind`](Self::bind), which is the
    /// same operation plus the slot, and the difference is the whole reason the two verbs
    /// exist. `on` is reserved for callbacks that fire.
    pub fn track(self, target: impl Readable<f32> + 'static) -> Signal<f32> {
        self.track_with_cell(target).0
    }

    /// [`track`](Self::track), and the cell driving it.
    ///
    /// The cell is what a caller holding the animated value needs in order to *land* it: the
    /// position and velocity live there, so a write to the output signal alone would be overwritten
    /// by the next pump that glided from wherever the track still was.
    pub(crate) fn track_with_cell(
        self,
        target: impl Readable<f32> + 'static,
    ) -> (Signal<f32>, Rc<TransitionCell>) {
        let reader: Rc<dyn Readable<f32>> = Rc::from(Box::new(target) as Box<dyn Readable<f32>>);
        let cell = Rc::new(TransitionCell::new(self.mode, Rc::clone(&reader)));
        reader.attach(Box::new(TargetTicker(Rc::clone(&cell))));
        (cell.out(), cell)
    }

    /// The transition hook: tracks `target`, and **recalls its cell across rebuilds**.
    ///
    /// A rebuilt row keeps its position *and* its velocity and simply retargets, and the
    /// frame ticker is registered once per hook slot rather than once per rebuild — a
    /// per-rebuild registration is never retired, because a target may move again at any
    /// time. Outside a component body there is no slot to claim, so this panics the way
    /// every other hook does.
    ///
    /// The verb is `bind`, not `use`: `use` is a Rust keyword, and `bind` already means
    /// "tie a value to a live thing" in `bind-ref=`, in the keymap and in the drag region.
    pub fn bind(self, target: impl Readable<f32> + 'static) -> Signal<f32> {
        crate::reactive::hooks::bind_transition(self, target)
    }

    /// The writable half: a value you write, whose writes this transition glides.
    ///
    /// `Spring::snappy().animate(0.0)` is the short spelling the old `use_spring` existed
    /// for; `Transition::ease(0.3).out_cubic().animate(0.0)` is the same shape with a curve.
    /// Recall semantics are `bind`'s — this claims a hook slot too.
    pub fn animate(self, initial: f32) -> crate::reactive::Animated {
        crate::reactive::animated::animate_value(initial, self)
    }

    /// Builds the state a recalled transition would keep across a rebuild.
    ///
    /// Pair with [`TransitionCell::retarget_source`]. Used by
    /// [`Transition::bind`]; exposed because a cell cannot be
    /// assembled outside this module and the hook needs to make one.
    pub fn cell(self, target: impl Readable<f32> + 'static) -> Rc<TransitionCell> {
        let reader: Rc<dyn Readable<f32>> = Rc::from(Box::new(target) as Box<dyn Readable<f32>>);
        Rc::new(TransitionCell::new(self.mode, reader))
    }

    /// Animates a self-driving playback between two values, with a control handle.
    ///
    /// This is the one shape [`track`](Self::track) cannot express: there is no target
    /// signal to watch, because the animation is its own source of truth. The run starts in
    /// the ambient component context, so a playback claims a hook slot like every other
    /// per-node value.
    pub fn playback(self, from: f32, to: f32) -> (Signal<f32>, ControllerHandle) {
        crate::reactive::hooks::Cx::expect_current().playback(self, from, to)
    }

    /// The runtime-taking half of [`playback`](Self::playback), for a caller that already
    /// holds one — a test, or a driver outside any component.
    ///
    /// An app author never needs this: `playback` reads the ambient runtime. It is public
    /// because it is the body the ambient form delegates to, and a delegating body may not
    /// carry the public name.
    pub fn playback_on(
        self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        from: f32,
        to: f32,
    ) -> (Signal<f32>, ControllerHandle) {
        let (from, to) = (self.from.unwrap_or(from), self.to.unwrap_or(to));
        let skip = crate::anim::config::skip_animations();
        let control = Rc::new(RefCell::new(Control {
            state: if skip {
                PlayState::Finished
            } else {
                PlayState::Playing
            },
            restart: false,
            seek: None,
            ticker_active: !skip,
        }));
        let out = Signal::new(Rc::clone(runtime), if skip { to } else { from });
        let duration = self.playback_duration().unwrap_or(1.0);
        let ease = match self.mode {
            Mode::Timed(tween) => tween.ease,
            Mode::Spring(_) => Ease::Linear,
        };
        let handle = ControllerHandle {
            control: Rc::clone(&control),
            out,
            runtime: Rc::clone(runtime),
            duration,
            from,
            to,
            ease,
            repeat: self.repeat,
        };
        if !skip {
            runtime
                .borrow_mut()
                .register_ticker(Box::new(PlaybackTicker {
                    out,
                    control,
                    duration,
                    from,
                    to,
                    ease,
                    repeat: self.repeat,
                    reverse: false,
                    elapsed: 0.0,
                }));
        }
        (handle.output(), handle)
    }
}

impl From<riode_grammar::transition::Spec> for Transition {
    fn from(spec: riode_grammar::transition::Spec) -> Self {
        Self::from_spec(spec)
    }
}

impl std::str::FromStr for Transition {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Self::parse(s).ok_or_else(|| {
            format!("invalid transition `{s}`; expected `spring[:preset]`, `<ease> <duration>`, or `<duration>` (e.g. `spring`, `spring:bouncy`, `ease-out 300ms`)")
        })
    }
}

impl From<&str> for Transition {
    fn from(s: &str) -> Self {
        // NOTE: call as `Transition::from_str(s)`; the inherent playback
        Self::from_str(s)
    }
}

/// Mutable playback state shared between a handle and its ticker.
#[derive(Debug)]
struct Control {
    state: PlayState,
    restart: bool,
    seek: Option<f32>,
    ticker_active: bool,
}

/// Handle controlling a self-driven playback from outside the reactive graph.
#[derive(Clone)]
pub struct ControllerHandle {
    control: Rc<RefCell<Control>>,
    out: Signal<f32>,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    duration: f32,
    from: f32,
    to: f32,
    ease: Ease,
    repeat: Repeat,
}

impl ControllerHandle {
    /// Signal carrying the playback's current value.
    pub fn output(&self) -> Signal<f32> {
        self.out
    }

    /// Current lifecycle state.
    pub fn state(&self) -> PlayState {
        self.control.borrow().state
    }

    /// Suspends playback, retaining progress.
    pub fn pause(&self) {
        self.control.borrow_mut().state = PlayState::Paused;
        self.wake();
    }

    /// Resumes playback from a pause.
    pub fn resume(&self) {
        let mut control = self.control.borrow_mut();
        if matches!(control.state, PlayState::Paused | PlayState::Finished) {
            if control.state == PlayState::Finished {
                control.restart = true;
            }
            control.state = PlayState::Playing;
        }
        drop(control);
        self.ensure_ticker();
        self.wake();
    }

    /// Jumps back to the start and plays again.
    pub fn restart(&self) {
        {
            let mut control = self.control.borrow_mut();
            control.restart = true;
            control.state = PlayState::Playing;
        }
        self.ensure_ticker();
        self.wake();
    }

    /// Scrubs to a normalized progress in `0.0..=1.0`.
    pub fn seek(&self, fraction: f32) {
        if fraction.is_finite() {
            self.control.borrow_mut().seek = Some(fraction.clamp(0.0, 1.0));
        }
        self.ensure_ticker();
        self.wake();
    }

    fn ensure_ticker(&self) {
        let mut control = self.control.borrow_mut();
        if control.ticker_active {
            return;
        }
        control.ticker_active = true;
        drop(control);
        self.runtime
            .borrow_mut()
            .register_ticker(Box::new(PlaybackTicker {
                out: self.out,
                control: Rc::clone(&self.control),
                duration: self.duration,
                from: self.from,
                to: self.to,
                ease: self.ease,
                repeat: self.repeat,
                reverse: false,
                elapsed: 0.0,
            }));
    }

    /// Requests a frame so a state change made while idle is observed.
    fn wake(&self) {
        self.runtime.borrow_mut().wake();
    }
}

/// Advances an animated signal toward whatever its target signal currently says.
struct TargetTicker(Rc<TransitionCell>);

impl Ticker for TargetTicker {
    fn advance(&mut self, dt: f32) -> bool {
        self.0.advance(dt);
        // Always keep the ticker: the target may move again, and this is what would notice.
        true
    }

    fn is_active(&self) -> bool {
        !self.0.settled()
    }
}

/// The state of one transition, shared between its ticker and whatever owns it.
///
/// The reason this is a reference-counted cell rather than fields inside the ticker: two owners
/// need it. The ticker advances it once a frame, and a component's hook state holds it across
/// rebuilds. While the ticker owned this state outright, a rebuilt component could only ever
/// receive a *new* transition sitting exactly on its target — which is how a FLIP silently
/// degrades into a teleport, because `animated - current` is zero on the frame the move lands.
///
/// Splitting the cell out is also what stops the ticker list growing without bound. A cell is
/// created once per hook slot and re-registered at most once, rather than one ticker being
/// appended on every rebuild.
pub struct TransitionCell {
    /// What this transition watches. Swappable, because a component's derived target is a fresh
    /// object on every rebuild while the cell that watches it is not.
    target: RefCell<Rc<dyn Readable<f32>>>,
    out: Signal<f32>,
    mode: Mode,
    track: RefCell<ScalarTrack>,
    last_goal: Cell<f32>,
    segment_from: Cell<f32>,
    elapsed: Cell<f32>,
    /// Whether the last frame still had somewhere to go.
    ///
    /// A transition outlives its own motion: the target can change again at any time, so the
    /// cell is never retired. What it can do is *report* honestly when it has arrived, so the
    /// engine stops asking for frames while everything sits at rest.
    settled: Cell<bool>,
}

impl TransitionCell {
    /// Creates a cell already sitting on its target's current value.
    pub fn new(mode: Mode, target: Rc<dyn Readable<f32>>) -> Self {
        let initial = target.read();
        Self {
            out: Signal::new(target.owner(), initial),
            target: RefCell::new(target),
            track: RefCell::new(ScalarTrack::new(mode.spring(), initial, initial)),
            mode,
            last_goal: Cell::new(initial),
            segment_from: Cell::new(initial),
            elapsed: Cell::new(0.0),
            settled: Cell::new(true),
        }
    }

    /// The animated value.
    pub fn out(&self) -> Signal<f32> {
        self.out
    }

    /// Points this transition at a new source.
    pub fn retarget_source(&self, target: Rc<dyn Readable<f32>>) {
        *self.target.borrow_mut() = target;
    }

    /// Whether the last advance arrived.
    pub fn settled(&self) -> bool {
        self.settled.get()
    }

    /// Lands the present on `value` now, with no velocity, without re-aiming the transition.
    ///
    /// The spelling for "this write must be on screen before the next frame" — a drag start, a
    /// resize, a test. A track is rebuilt rather than nudged: advancing it by hand and hoping the
    /// integration lands exactly on `value` is the arithmetic this exists to remove from call sites.
    /// Every integration mode is reset, so a timed transition does not replay from where it was
    /// either.
    pub fn snap_to(&self, value: f32) {
        let spring = self.mode.spring();
        *self.track.borrow_mut() = ScalarTrack::new(spring, value, value);
        self.track.borrow_mut().velocity = 0.0;
        self.last_goal.set(value);
        self.segment_from.set(value);
        self.elapsed.set(0.0);
        self.settled.set(true);
        self.out.set_if_changed(value);
    }

    /// Integrates one frame toward the target's current value.
    pub fn advance(&self, dt: f32) {
        let target = self.target.borrow();
        let goal = target.read();
        if !goal.is_finite() {
            self.settled.set(true);
            return;
        }
        if crate::anim::config::skip_animations() {
            self.last_goal.set(goal);
            self.settled.set(true);
            drop(target);
            self.out.set_if_changed(goal);
            return;
        }
        let value = match self.mode {
            Mode::Spring(_) => {
                let mut track = self.track.borrow_mut();
                // A gesture hand-off is single-shot: the write that carried it is the one
                // gesture ending, so it is consumed here and not re-applied next frame.
                //
                // Read from the output as well as the target, because a component driving a
                // transition from a *derived* target cannot write a velocity onto that
                // derivation -- only a signal carries one -- so the animated value itself has
                // to be able to accept the launch. The output wins when both are present.
                if let Some(velocity) = target.take_motion_handoff() {
                    track.adopt_velocity(velocity);
                }
                if let Some(velocity) = self.out.take_motion_handoff() {
                    track.adopt_velocity(velocity);
                }
                // Retargeting every frame is idempotent and keeps interruption free.
                track.retarget(goal);
                track.advance(dt);
                self.settled.set(track.is_settled());
                if track.is_settled() {
                    goal
                } else {
                    track.position
                }
            }
            Mode::Timed(tween) => {
                if goal != self.last_goal.get() {
                    // Restart the segment from wherever the value currently is.
                    self.last_goal.set(goal);
                    self.segment_from.set(self.out.get());
                    self.elapsed.set(0.0);
                }
                self.elapsed.set(self.elapsed.get() + dt);
                self.settled.set(tween.is_complete(self.elapsed.get()));
                tween.lerp(self.elapsed.get(), self.segment_from.get(), goal)
            }
        };
        drop(target);
        self.out.set_if_changed(value);
    }
}

/// Advances a self-driven playback, honouring the control handle each frame.
struct PlaybackTicker {
    out: Signal<f32>,
    control: Rc<RefCell<Control>>,
    duration: f32,
    from: f32,
    to: f32,
    ease: Ease,
    repeat: Repeat,
    reverse: bool,
    elapsed: f32,
}

impl PlaybackTicker {
    /// Eased progress in `0.0..=1.0` along the current direction.
    fn progress(&self) -> f32 {
        let raw = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let eased = self.ease.sample(raw);
        if self.reverse {
            1.0 - eased
        } else {
            eased
        }
    }

    /// Advances the clock, returning whether the run is still alive.
    fn step(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        if self.elapsed < self.duration {
            return true;
        }
        match self.repeat {
            Repeat::Once => false,
            Repeat::Loop => {
                self.elapsed %= self.duration;
                self.reverse = false;
                true
            }
            Repeat::PingPong => {
                self.elapsed %= self.duration;
                self.reverse = !self.reverse;
                true
            }
        }
    }
}

impl Ticker for PlaybackTicker {
    fn advance(&mut self, dt: f32) -> bool {
        let (state, restart, seek) = {
            let mut control = self.control.borrow_mut();
            let taken = (
                control.state,
                std::mem::take(&mut control.restart),
                control.seek.take(),
            );
            control.state = taken.0;
            taken
        };

        if restart {
            self.elapsed = 0.0;
            self.reverse = false;
        }
        if let Some(fraction) = seek {
            self.elapsed = fraction * self.duration;
            if state != PlayState::Paused {
                self.control.borrow_mut().state = PlayState::Playing;
            }
            let value = self.from + (self.to - self.from) * self.progress();
            self.out.set_if_changed(value);
            return true;
        }
        if state == PlayState::Paused {
            return true;
        }

        let alive = self.step(dt);
        if !alive {
            let mut control = self.control.borrow_mut();
            control.state = PlayState::Finished;
            control.ticker_active = false;
        }
        let value = self.from + (self.to - self.from) * self.progress();
        self.out.set_if_changed(value);
        alive
    }

    fn is_active(&self) -> bool {
        self.control.borrow().state == PlayState::Playing
    }
}
