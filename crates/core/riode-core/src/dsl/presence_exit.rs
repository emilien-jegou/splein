// Responsibility: The exit run — the per-axis trajectory the engine advances
// each frame while a leaving node finishes its exit.

use super::imports::{Chain, Ease, Mode, Transition};
use super::presence::ExitTargets;
use super::presence::{faded_composite, scaled_about_centre, ExitAxisKind};

/// at to its exit target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExitAxis {
    pub kind: ExitAxisKind,
    pub from: f32,
    pub to: f32,
    pub duration: f32,
    pub ease: Ease,
}

impl ExitAxis {
    pub(super) fn value_at(&self, elapsed: f32) -> f32 {
        let t = self.ease.sample((elapsed / self.duration).clamp(0.0, 1.0));
        self.from + (self.to - self.from) * t
    }
}

/// One end of a phase's trajectory: where every axis stands.
///
/// A struct rather than four parallel `f32` parameters because the two ends
/// differ only in which side of the glide they are — `start` puts the sit here
/// and the targets there, `start_entered` swaps them — and a swapped axis is
/// the kind of bug the type can refuse. `sit` is also what an axis with no
/// declared target holds: alpha `1.0`, offsets `0.0`, scale `1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    alpha: f32,
    x: f32,
    y: f32,
    scale: f32,
}

impl Pose {
    /// The pose a node sits at when it is just drawn: opaque, unmoved, full size.
    const SIT: Self = Self {
        alpha: 1.0,
        x: 0.0,
        y: 0.0,
        scale: 1.0,
    };

    /// The declared targets as a pose — an axis the declaration omits keeps its
    /// sit value, so it does not animate at all.
    fn declared(targets: ExitTargets) -> Self {
        Self {
            alpha: targets.opacity.unwrap_or(Self::SIT.alpha),
            x: targets.x.unwrap_or(Self::SIT.x),
            y: targets.y.unwrap_or(Self::SIT.y),
            scale: targets.scale.unwrap_or(Self::SIT.scale),
        }
    }
}

/// The paint a presence run re-applies its axes *over*: the composite the element
/// declared and the transform it already carried.
///
/// One value rather than two adjacent parameters, because they are always captured
/// together (`node.style.paint.composite` and `node.state.core.declared_transform`)
/// and a run that took one without the other would stack the fade twice — the
/// failure mode the doc on [`ExitRun`] warns about.
#[derive(Clone, Debug, PartialEq)]
pub struct Base {
    /// The composite the element's own paint resolved to, if it had one.
    pub composite: Option<Chain>,
    /// The transform the element declared, before any presence pose.
    pub transform: crate::foundation::Transform,
}

impl Default for Base {
    fn default() -> Self {
        Self {
            composite: None,
            transform: crate::foundation::Transform::IDENTITY,
        }
    }
}

/// A node's exit in flight. Created at removal, advanced by the engine's
/// presence step each frame, and the node purged when every segment lands.
///
/// The run captures the base paint composite and transform at exit start: the
/// fade and the offsets are re-applied over those bases every frame, never
/// stacked on last frame's override.
#[derive(Clone)]
pub struct ExitRun {
    pub elapsed: f32,
    pub axes: Vec<ExitAxis>,
    pub base: Base,
    /// How long the departure lasts when it is timed by a *hook* rather than by axes.
    ///
    /// `advance` lands on "every axis arrived", which an empty axis list satisfies at once — right
    /// for an element that declares no trajectory and wrong for `use_exit(Transition::ease(0.24))`,
    /// which declares a lifetime and paints itself. `Some` makes the clock part of the answer.
    pub settle: Option<f32>,
    /// The handle a `use_exit` call filed, when this run is that component's departure: the step
    /// writes its progress and its `done` as the clock advances.
    pub departure: Option<crate::dsl::presence::Departure>,
    /// The handle a `use_enter` call filed, when this run is that component's arrival. Never set on a
    /// leaving run: an arrival is a clock and nothing else, and the two are one field apart because
    /// the alternative — a second run type — would duplicate `advance`, `progress` and the axes.
    pub arrival: Option<crate::dsl::presence::Arrival>,
}

#[bon::bon]
impl ExitRun {
    /// Starts the exit: alpha glides from `1.0` (a node that was on screen was
    /// painted at alpha 1 — an element's own `opacity=` is a chain value the
    /// leaver cannot read back today, so that case fades from 1; documented),
    /// x and y from `0.0`, scale from `1.0`.
    ///
    /// The transition's mode decides the shape: a timed mode gives each axis
    /// its duration and curve. A spring has no duration of its own, so it
    /// runs as the default timed exit — a spring *retarget* is the gate's
    /// job (retarget-never-restart), not an exit's: an exit has one
    /// trajectory and one end.
    pub fn start(transition: Transition, targets: ExitTargets, base: Base) -> Self {
        Self::between(transition, base, Pose::SIT, Pose::declared(targets))
    }

    /// Starts the enter: the inverse of [`ExitRun::start`] — the axes glide
    /// FROM the declared targets TO the bases the node sits at, with
    /// `stagger_secs` delaying the start (the engine passes the child index
    /// times the declaration's stagger).
    #[builder]
    pub fn start_entered(
        transition: Transition,
        targets: ExitTargets,
        base: Base,
        stagger_secs: f32,
    ) -> Self {
        Self::between(transition, base, Pose::declared(targets), Pose::SIT).with_delay(stagger_secs)
    }

    /// Shared trajectory builder: one axis per value that actually changes, so
    /// a declaration that names one axis costs one segment, not four.
    fn between(transition: Transition, base: Base, from: Pose, to: Pose) -> Self {
        let (duration, ease) = match transition.mode() {
            Mode::Timed(tween) => (tween.duration.max(f32::EPSILON), tween.ease),
            Mode::Spring(_) => (0.2, Ease::OutCubic),
        };
        let mut axes = Vec::new();
        let mut add = |kind, from, to| {
            if from != to {
                axes.push(ExitAxis {
                    kind,
                    from,
                    to,
                    duration,
                    ease,
                });
            }
        };
        add(ExitAxisKind::Alpha, from.alpha, to.alpha);
        add(ExitAxisKind::OffsetX, from.x, to.x);
        add(ExitAxisKind::OffsetY, from.y, to.y);
        add(ExitAxisKind::Scale, from.scale, to.scale);
        Self {
            elapsed: 0.0,
            axes,
            base,
            settle: None,
            departure: None,
            arrival: None,
        }
    }

    /// A run that carries no trajectory: the clock a `use_exit` component asked for.
    ///
    /// The node still needs one, because the purge waits on a run — this is the empty run that
    /// means "kept mounted until the clock passes", with the handle written as it goes.
    pub fn clock(secs: f32, base: Base, departure: crate::dsl::presence::Departure) -> Self {
        Self {
            elapsed: 0.0,
            axes: Vec::new(),
            base,
            settle: Some(secs.max(0.0)),
            departure: Some(departure),
            arrival: None,
        }
    }

    /// The clock a `use_enter` component asked for: no trajectory, the component paints itself.
    ///
    /// The mirror of [`ExitRun::clock`], and one field apart on purpose — an arrival is a lifetime
    /// with a signal, and the entering phase already carries the run for us. A zero-length arrival
    /// still takes one frame, so the component sees `progress` 0 before it sees 1 rather than being
    /// born settled.
    pub fn clock_entered(secs: f32, base: Base, arrival: crate::dsl::presence::Arrival) -> Self {
        Self {
            elapsed: 0.0,
            axes: Vec::new(),
            base,
            settle: Some(secs.max(f32::EPSILON)),
            departure: None,
            arrival: Some(arrival),
        }
    }

    /// Where the clock is, `0.0` at the start and `1.0` when the run lands.
    ///
    /// A run with no settle has no progress of its own: the axes are its shape, so a reader is
    /// answered from the slowest one, which is what "how far through this exit am I" means.
    pub fn progress(&self) -> f32 {
        let over = match self.settle {
            Some(settle) if settle > 0.0 => settle,
            Some(_) => return 1.0,
            None => self
                .axes
                .iter()
                .map(|axis| axis.duration)
                .fold(0.0_f32, f32::max),
        };
        if over <= 0.0 {
            return 1.0;
        }
        (self.elapsed / over).clamp(0.0, 1.0)
    }

    /// How long the run has left, in seconds: `0.0` once it has landed.
    ///
    /// The length it is measured against is the one [`advance`](Self::advance) lands on — the clock a
    /// hook stated, or else the slowest axis — so a report cannot claim time an axes run does not owe.
    pub fn remaining(&self) -> f32 {
        let over = match self.settle {
            Some(settle) => settle,
            None => self
                .axes
                .iter()
                .map(|axis| axis.duration)
                .fold(0.0_f32, f32::max),
        };
        (over - self.elapsed).max(0.0)
    }

    /// Delays the run: `elapsed` starts negative, so every axis holds its
    /// `from` value until the delay elapses.
    fn with_delay(mut self, secs: f32) -> Self {
        self.elapsed = -secs;
        self
    }

    /// Advances the run and reports whether every segment has landed.
    pub fn advance(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        let landed = self.axes.iter().all(|a| self.elapsed >= a.duration);
        match self.settle {
            Some(settle) => landed && self.elapsed >= settle,
            None => landed,
        }
    }

    /// The paint state the run prescribes right now: the faded composite to
    /// install (if alpha animates) and the transform to multiply the declared
    /// one by (if offsets or scale animate). Shared by the engine's presence
    /// step and the mount-time start — both write the same state.
    ///
    /// `rect` is the node's own box, needed to place the scale about its
    /// centre; the offsets are translations and do not read it.
    pub fn paint(
        &self,
        rect: crate::foundation::ResolvedRect,
    ) -> (Option<Chain>, Option<crate::foundation::Transform>) {
        let composite = self
            .alpha()
            .map(|a| faded_composite(&self.base.composite, a));
        let (dx, dy) = self.offset();
        let scale = self.scale();
        let transform = if dx.is_some() || dy.is_some() || scale.is_some() {
            let mut transform = crate::foundation::Transform::from_translation(
                dx.unwrap_or(0.0),
                dy.unwrap_or(0.0),
            );
            if let Some(scale) = scale {
                transform = transform.multiply(&scaled_about_centre(scale, rect));
            }
            Some(transform)
        } else {
            None
        };
        (composite, transform)
    }

    /// The alpha to paint the leaver at, if the exit animates alpha.
    pub fn alpha(&self) -> Option<f32> {
        self.value(ExitAxisKind::Alpha)
    }

    /// The scale to draw the node at, if the phase animates size.
    pub fn scale(&self) -> Option<f32> {
        self.value(ExitAxisKind::Scale)
    }

    /// The x/y offsets to translate the leaver by, if the exit animates them.
    pub fn offset(&self) -> (Option<f32>, Option<f32>) {
        let x = self.value(ExitAxisKind::OffsetX);
        let y = self.value(ExitAxisKind::OffsetY);
        (x, y)
    }

    /// One axis' value right now, or `None` when the phase does not drive it.
    fn value(&self, kind: ExitAxisKind) -> Option<f32> {
        self.axes
            .iter()
            .find(|axis| axis.kind == kind)
            .map(|axis| axis.value_at(self.elapsed))
    }
}
