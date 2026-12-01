// Responsibility: The exit run — the per-axis trajectory the engine advances
// each frame while a leaving node finishes its exit.

use super::imports::{Chain, Ease, Mode, Transition};
use super::presence::{ExitAxisKind, faded_composite};
use super::presence::ExitTargets;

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
    pub base_composite: Option<Chain>,
    pub base_transform: crate::foundation::Transform,
}

impl ExitRun {
    /// Starts the exit: alpha glides from `1.0` (a node that was on screen was
    /// painted at alpha 1 — an element's own `opacity=` is a chain value the
    /// leaver cannot read back today, so that case fades from 1; documented),
    /// x and y from `0.0`.
    ///
    /// The transition's mode decides the shape: a timed mode gives each axis
    /// its duration and curve. A spring has no duration of its own, so it
    /// runs as the default timed exit — a spring *retarget* is the gate's
    /// job (retarget-never-restart), not an exit's: an exit has one
    /// trajectory and one end.
    pub fn start(
        transition: Transition,
        targets: ExitTargets,
        base_composite: Option<Chain>,
        base_transform: crate::foundation::Transform,
    ) -> Self {
        Self::from_bases(
            transition,
            base_composite,
            base_transform,
            1.0,
            0.0,
            0.0,
            targets.opacity.unwrap_or(1.0),
            targets.x.unwrap_or(0.0),
            targets.y.unwrap_or(0.0),
        )
    }

    /// Starts the enter: the inverse of [`ExitRun::start`] — the axes glide
    /// FROM the declared targets TO the bases the node sits at (alpha 1,
    /// offsets 0), with `stagger_secs` delaying the start (the engine passes
    /// the child index times the declaration's stagger).
    pub fn start_entered(
        transition: Transition,
        targets: ExitTargets,
        base_composite: Option<Chain>,
        base_transform: crate::foundation::Transform,
        stagger_secs: f32,
    ) -> Self {
        Self::from_bases(
            transition,
            base_composite,
            base_transform,
            targets.opacity.unwrap_or(1.0),
            targets.x.unwrap_or(0.0),
            targets.y.unwrap_or(0.0),
            1.0,
            0.0,
            0.0,
        )
        .with_delay(stagger_secs)
    }

    /// Shared trajectory builder: axes glide `from_* → to_*` for each declared
    /// target (an axis with no target in the declaration does not run).
    #[allow(clippy::too_many_arguments)]
    fn from_bases(
        transition: Transition,
        base_composite: Option<Chain>,
        base_transform: crate::foundation::Transform,
        from_alpha: f32,
        from_x: f32,
        from_y: f32,
        to_alpha: f32,
        to_x: f32,
        to_y: f32,
    ) -> Self {
        let (duration, ease) = match transition.mode() {
            Mode::Timed(tween) => (tween.duration.max(f32::EPSILON), tween.ease),
            Mode::Spring(_) => (0.2, Ease::OutCubic),
        };
        let mut axes = Vec::new();
        if from_alpha != to_alpha {
            axes.push(ExitAxis { kind: ExitAxisKind::Alpha, from: from_alpha, to: to_alpha, duration, ease });
        }
        if from_x != to_x {
            axes.push(ExitAxis { kind: ExitAxisKind::OffsetX, from: from_x, to: to_x, duration, ease });
        }
        if from_y != to_y {
            axes.push(ExitAxis { kind: ExitAxisKind::OffsetY, from: from_y, to: to_y, duration, ease });
        }
        Self {
            elapsed: 0.0,
            axes,
            base_composite,
            base_transform,
        }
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
        self.axes.iter().all(|a| self.elapsed >= a.duration)
    }

    /// The paint state the run prescribes right now: the faded composite to
    /// install (if alpha animates) and the offset transform to multiply the
    /// declared transform by (if offsets animate). Shared by the engine's
    /// presence step and the mount-time start — both write the same state.
    pub fn paint(&self) -> (Option<Chain>, Option<crate::foundation::Transform>) {
        let alpha = self.alpha();
        let composite = alpha.map(|a| faded_composite(&self.base_composite, a));
        let (dx, dy) = self.offset();
        let transform = if dx.is_some() || dy.is_some() {
            Some(crate::foundation::Transform::from_translation(
                dx.unwrap_or(0.0),
                dy.unwrap_or(0.0),
            ))
        } else {
            None
        };
        (composite, transform)
    }

    /// The alpha to paint the leaver at, if the exit animates alpha.
    pub fn alpha(&self) -> Option<f32> {
        self.axes
            .iter()
            .find(|a| a.kind == ExitAxisKind::Alpha)
            .map(|a| a.value_at(self.elapsed))
    }

    /// The x/y offsets to translate the leaver by, if the exit animates them.
    pub fn offset(&self) -> (Option<f32>, Option<f32>) {
        let mut x = None;
        let mut y = None;
        for axis in &self.axes {
            let value = axis.value_at(self.elapsed);
            match axis.kind {
                ExitAxisKind::OffsetX => x = Some(value),
                ExitAxisKind::OffsetY => y = Some(value),
                ExitAxisKind::Alpha => {}
            }
        }
        (x, y)
    }
}
