// Responsibility: Read-only probes over the tree and the clock — key-resolved geometry, hit
// testing, time control, and the one diagnostics derivation.

use std::cell::RefCell;
use std::rc::Rc;

use super::imports::*;

use super::Engine;

impl Engine {
    /// Key-based reads of node geometry, in explicit coordinate spaces.
    pub fn nodes(&self) -> NodeQuery<'_> {
        NodeQuery::new(&self.scheduler)
    }

    /// Reads the render box of a keyed view: where it is actually drawn right now.
    ///
    /// Differs from [`Self::rect`] while layout motion is animating, which is exactly
    /// when a caller wants to inspect the moving box rather than the settled one.
    pub fn render_rect(&self, key: impl Into<Key>) -> Option<ResolvedRect> {
        self.nodes().render_rect(key)
    }

    /// Reads the laid-out rect of a keyed view in its parent's coordinate space.
    pub fn rect(&self, key: impl Into<Key>) -> Option<ResolvedRect> {
        self.nodes().flow_rect(key)
    }

    /// Reads the transform a keyed view is currently painted with.
    ///
    /// This is the composed result of declared style, the reactive pose components, and any
    /// compositor override, so it is what a caller should compare against when a view is
    /// driven by an animated transform rather than by layout.
    pub fn transform(&self, key: impl Into<Key>) -> Option<Transform> {
        self.nodes().transform(key)
    }

    /// Reads a keyed view's box in absolute window coordinates.
    ///
    /// [`Self::rect`] is parent-local, which is what layout wants but not what a pointer
    /// wants: anything positioning a cursor, a hit test, or an overlay needs the position
    /// the view is actually drawn at.
    pub fn absolute_rect(&self, key: impl Into<Key>) -> Option<ResolvedRect> {
        self.nodes().absolute_rect(key)
    }

    /// Resolves a window point to the topmost keyed view under it.
    ///
    /// Deliberately the same code path the router uses for real pointer events. This used to be a
    /// second implementation that ignored ancestor clips and used document order, so it disagreed
    /// with the router on clipped and `z_index`-stacked views -- and this is the entry point tests
    /// aim with, so the disagreement sent them at the wrong view.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<Key> {
        self.nodes().hit_test(x, y)
    }

    /// Sets the rate time runs at: `0.0` freezes the engine, `0.1` is slow motion.
    ///
    /// Applies to every time-driven system at once — compositor motion, reactive tickers,
    /// render-box springs — which is what makes it usable for inspecting a transition
    /// mid-flight rather than only for slowing the whole app down.
    pub fn set_time_scale(&mut self, scale: f32) {
        self.scheduler.clock.set_time_scale(scale);
    }

    /// Scaled delta the last frame produced, for diagnostics.
    pub fn clock_debug_last_delta(&self) -> f32 {
        self.diagnostics().last_delta
    }

    /// Asks for exactly one animation quantum to run on the next frame, whatever the time scale.
    ///
    /// This is what makes a frozen engine inspectable one frame at a time. Freezing alone shows
    /// one frame forever, and forcing a delta cannot help because a forced delta is scaled like
    /// any other.
    pub fn step_animation(&mut self) {
        self.scheduler.clock.request_step();
    }

    /// Whether a requested step is still waiting to run, for diagnostics.
    pub fn animation_step_pending(&self) -> bool {
        self.diagnostics().animation_step_pending
    }

    /// Total animation time simulated so far, in seconds.
    ///
    /// Frame-rate independent by construction, so it is the only way to compare two runs that
    /// used different frame rates.
    pub fn clock_debug_simulated(&self) -> f32 {
        self.diagnostics().simulated
    }

    /// Time banked toward the next animation quantum, for diagnostics.
    pub fn clock_debug_accumulated(&self) -> f32 {
        self.diagnostics().accumulated
    }

    /// The current time scale.
    pub fn time_scale(&self) -> f32 {
        self.diagnostics().time_scale
    }

    /// Forces the next frame delta so headless tests can step time deterministically.
    pub fn advance(&mut self, dt: f32) {
        self.scheduler.clock.force(dt);
    }

    /// Whether anything still wants frames: animation, a settling presence, moving layout — or a
    /// task whose result has not arrived yet.
    ///
    /// Pending work counts because an idle loop that stopped here would never call `pump_tasks`
    /// again: a submitted task is a receiver somebody is going to write, and nothing in the tree
    /// knows about it. With the wake installed it would also be woken, but an application that has
    /// not installed one must still not sleep through its own work.
    pub fn has_active_motion(&self) -> bool {
        self.scheduler.runtime.borrow().has_active_tickers()
            || self.scheduler.arena.is_settling_presence()
            || self.scheduler.arena.has_layout_motion()
            || self.scheduler.runtime.borrow().has_pending_tasks()
    }

    /// A consistent snapshot of every internal counter, for tests and debug tooling.
    ///
    /// The individual accessors above all read through this, so there is one derivation point
    /// rather than a dozen that can disagree.
    pub fn diagnostics(&self) -> EngineDiagnostics {
        EngineDiagnostics {
            last_delta: self.scheduler.clock.last_delta(),
            simulated: self.scheduler.clock.simulated(),
            accumulated: self.scheduler.clock.accumulated(),
            time_scale: self.scheduler.clock.time_scale(),
            animation_step_pending: self.scheduler.clock.step_pending(),
        }
    }

    /// The reactive runtime this engine drives.
    ///
    /// Typically for a value that has to outlive a driven region: a toolkit head building its
    /// signals in a hook, a probe reading a signal outside a frame. Signals made from it carry an
    /// epoch, so using one under another engine panics by name rather than reading the wrong cell.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.scheduler.runtime)
    }

    /// Builds a component context bound to this engine's runtime.
    pub fn cx(&self) -> Cx {
        Cx::new(self.runtime())
    }

    /// Every failure the engine swallowed this run, oldest first.
    ///
    /// One entry per distinct failure, with the component or boundary that
    /// caught it, the panic's own location, a stack for the first occurrence,
    /// and a repeat count. A dev overlay renders this; nothing else needs to.
    pub fn incidents(&self) -> Vec<crate::runtime::incident::Incident> {
        let run = self.run;
        crate::runtime::incident::incidents()
            .into_iter()
            .filter(|incident| incident.run == run)
            .collect()
    }

    /// This engine's incident run id: what [`Self::incidents`] filters on, and what a
    /// host driving the engine off-thread passes to
    /// [`crate::runtime::incident::with_run`] so its work stays attributed here.
    pub fn run_id(&self) -> u64 {
        self.run
    }

    /// Frame ID that the next call to [`Engine::frame`] will produce.
    #[doc(hidden)]
    pub fn next_frame_index(&self) -> u64 {
        self.frame_counter.wrapping_add(1)
    }
}
