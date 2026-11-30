// Responsibility: MotionConfig — motion defaults and test mode as one Provider grant.
//
// The context an app provides once (`MOTION.provide(MotionConfig::new()…)`);
// components that declare no transition of their own resolve the ambient one.
// Reduced motion composes with the engine's `use_reduced_motion`; test mode
// (`skip_animations`) is engine-global and lives in `anim::config` — a
// context value cannot reach it, because test setup runs before any view.

use crate::anim::Transition;
use crate::reactive::context::{Ctx, Context};

/// The motion defaults a subtree resolves against.
#[derive(Clone)]
pub struct MotionConfig {
    /// The transition components inherit when they declare none.
    pub transition: Option<Transition>,
    /// When the OS reduced-motion setting is on (or the app forces it),
    /// followers run at their target instead of gliding.
    pub reduced_motion: bool,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            transition: Some(Transition::spring(crate::anim::Spring::snappy())),
            reduced_motion: false,
        }
    }
}

impl MotionConfig {
    /// Defaults: snappy springs, motion allowed.
    pub fn new() -> Self {
        Self::default()
    }

    /// The transition components inherit when they declare none.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// Forces reduced motion for the subtree, whatever the OS says.
    pub fn reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = reduced;
        self
    }
}

/// The context a `Provider` grants the config with.
pub static MOTION_CONFIG: Context<MotionConfig> = Context::with_id("riode:motion:config");

/// The ambient motion config, resolved like any other context marker: bind it
/// into props, or read the resolved value where a node is known.
///
/// ```ignore
/// let cfg = use_motion_config();
/// <g transition={cfg.transition.unwrap_or_default()} />
/// ```
pub fn use_motion_config() -> Ctx<MotionConfig> {
    MOTION_CONFIG.get()
}
