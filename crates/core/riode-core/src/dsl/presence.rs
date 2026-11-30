// Single responsibility: The exit declaration grammar and the leaving-node run presence drives.
//
// Presence keeps a removed node mounted until its exit animation reports done.
// The declaration (`exit="opacity 0 y -20"`) is the grammar a leaver parses;
// the run is the per-axis trajectory the engine advances each frame; the fade
// is the engine-native alpha pass the run drives. The removal decision stays
// where it always was (`reconcile_children`'s Remove arm) — presence only
// defers the purge.

use crate::anim::ease::Ease;
use crate::anim::transition::{Mode, Transition};
use crate::dsl::core_props::{CoreProps, HasCoreProps};
use crate::dsl::element::{Element, ElementNode};
use crate::foundation::{Chain, Geo, Key, Pass};
use crate::reactive::ReactiveRuntime;
use crate::reactive::context::{Ctx, Context};
use crate::reactive::Signal;
use crate::tree::{SubscriberRouter, TreeArena};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// How a removal composes with the leaver's exit.
///
/// `Wait` (the default) keeps the leaver in the parent's child order — in
/// layout — until the exit lands: siblings reflow only after it is gone.
/// `Pop` takes the leaver out of flow the moment removal is decided: siblings
/// reflow immediately while the leaver keeps animating as an engine-managed
/// ghost until the run settles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresenceMode {
    /// Exit fully, then reflow: the leaver stays in flow until it lands.
    #[default]
    Wait,
    /// Reflow immediately: the leaver leaves the child order at once and
    /// animates out of flow.
    Pop,
}

/// An element that carries a [`PresenceMode`] from a `<if presence=…>` control
/// tag to the node the engine mounts, so the removal decision (in
/// `reconcile_children`'s Remove arm) can pick the mode. Pure transport: every
/// call delegates to the inner element.
pub struct PresenceWrapped {
    inner: Element,
    mode: PresenceMode,
    /// The remover-supplied data [`use_presence_data`] reads.
    data: Option<PresenceData>,
}

impl ElementNode for PresenceWrapped {
    fn key(&self) -> Option<Key> {
        self.inner.key()
    }

    fn core_props(&self) -> &CoreProps {
        self.inner.core_props()
    }

    fn presence_mode(&self) -> Option<PresenceMode> {
        Some(self.mode)
    }

    fn reconcile(
        &self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<crate::tree::NodeId>,
    ) -> crate::tree::NodeId {
        // The leaving signal and the data slot are per-mount: a fresh signal
        // per reconcile is consistent because every context read below this
        // node re-resolves during the same rebuild; on exit nothing rebuilds,
        // so the last ones stay exactly what the leaver's bindings captured.
        let leaving = Signal::new(runtime.clone(), false);
        let leave_grant = LEAVING.provide(leaving.clone());
        let data_grant = self.data.as_ref().map(|data| {
            PRESENCE_DATA.provide(Signal::new(runtime.clone(), data.clone()))
        });
        let mut entries = vec![(leave_grant.id(), leave_grant.reader())];
        if let Some(grant) = &data_grant {
            entries.push((grant.id(), grant.reader()));
        }
        // The descent covers the inner reconcile: the subtree's context
        // resolution walks the ambient chain while it builds.
        let _descent = crate::reactive::context::enter_descent(&entries);
        let id = self.inner.reconcile(runtime, arena, router, existing);
        let node = arena.get_mut(id);
        node.state.core.leave_signal = Some(leaving);
        node.state.core.provided = Some(entries);
        id
    }
}

/// Wraps an element so the engine mounts it under `mode`'s removal contract.
pub fn presence_wrap(inner: Element, mode: PresenceMode) -> Element {
    Element::new(PresenceWrapped { inner, mode, data: None })
}

/// Wraps an element with remover-supplied data — the full form [`use_presence_data`]
/// reads inside the leaver. The reorder flow (parked, §3.7) attaches origin data
/// through this; the `<if>` control tag uses [`presence_wrap`] (no data).
pub fn with_presence_data(inner: Element, mode: PresenceMode, data: PresenceData) -> Element {
    Element::new(PresenceWrapped { inner, mode, data: Some(data) })
}

/// The context a presence container provides to its leavers: `true` from the
/// frame the engine starts the exit run.
pub static LEAVING: Context<bool> = Context::with_id("riode:presence:leaving");

/// The remover-supplied data a presence container carries, downcast by the
/// consumer's type parameter.
///
/// The `Rc` inside is not `Sync`, but the engine is single-threaded by
/// construction (the whole reactive graph is `Rc`/`RefCell` and never crosses
/// a thread boundary), so the marker-only context type is sound to share.
#[derive(Clone)]
pub struct PresenceData(pub Rc<dyn Any>);
unsafe impl Sync for PresenceData {}
pub static PRESENCE_DATA: Context<PresenceData> = Context::with_id("riode:presence:data");

/// Whether this subtree is leaving: `true` from the frame the exit run
/// starts, until the node is purged.
///
/// A context marker, not an eagerly readable signal — component bodies have
/// no node, so node-bound state cannot be read there (the engine's one
/// context rule). The riode idiom is transform-and-bind:
///
/// ```ignore
/// let leaving = use_leaving();
/// <g opacity={leaving.map(|l| if l { 0.0 } else { 1.0 })} />
/// ```
pub fn use_leaving() -> Ctx<bool> {
    LEAVING.get()
}

/// The data the remover attached with [`with_presence_data`], downcast to
/// `T`. `None` when the remover supplied none (or a different type).
pub fn use_presence_data<T: 'static>() -> Ctx<Option<Rc<T>>> {
    PRESENCE_DATA
        .get_or(PresenceData(Rc::new(())))
        .map(|data| data.0.downcast::<T>().ok())
}

/// The remover-side pair of [`use_presence_data`]: what
/// [`with_presence_data`] stores and the container provides.
pub fn provide_presence_data<T: 'static>(data: Rc<T>) -> PresenceData {
    PresenceData(data as Rc<dyn Any>)
}

/// Which axis an exit segment drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExitAxisKind {
    Alpha,
    OffsetX,
    OffsetY,
}

/// Where each exitable axis lands when the node leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExitTargets {
    /// Final alpha. `None` — the default — leaves alpha alone.
    pub opacity: Option<f32>,
    /// Final x offset, in logical px, relative to where the node sat.
    pub x: Option<f32>,
    /// Final y offset, in logical px, relative to where the node sat.
    pub y: Option<f32>,
}

/// The parsed `exit=` / `enter=` declaration: where to go and how.
///
/// Both phase grammars share one word language — `prop value` pairs, plus the
/// timing words `ease <secs> <name?>` (overriding the element's `transition=`
/// for this phase) and `stagger <secs>` (a per-child delay the engine applies
/// by child index at mount; meaningful on `enter=`). Unknown words and
/// unparseable values invalidate the whole declaration — the node does
/// nothing rather than guessing.
#[derive(Clone, Debug, PartialEq)]
pub struct ExitDeclaration {
    /// How the axes glide — the element's `transition=`, or ease-out 200 ms.
    pub transition: Transition,
    pub targets: ExitTargets,
    /// Per-child delay in seconds, from the `stagger` word.
    pub stagger: Option<f32>,
}

impl ExitDeclaration {
    /// Parses the phase grammar: whitespace-separated `name value` pairs —
    /// `opacity 0`, `y -20` — plus the timing words `ease <secs> <name?>`
    /// and `stagger <secs>`.
    pub fn parse(s: &str, transition: Transition) -> Option<Self> {
        let mut targets = ExitTargets::default();
        let mut stagger = None;
        let mut phase_transition = transition;
        let mut words = s.split_whitespace();
        loop {
            let Some(name) = words.next() else { break };
            match name {
                "ease" => {
                    let secs: f32 = words.next()?.parse().ok()?;
                    let curve = match words.next() {
                        None => Ease::Linear,
                        Some("out") => Ease::OutCubic,
                        Some("in") => Ease::InCubic,
                        Some("inout") => Ease::InOutCubic,
                        Some("linear") => Ease::Linear,
                        Some(_) => return None,
                    };
                    phase_transition = Transition::ease(secs.max(f32::EPSILON), curve);
                }
                "stagger" => {
                    let secs: f32 = words.next()?.parse().ok()?;
                    if secs < 0.0 {
                        return None;
                    }
                    stagger = Some(secs);
                }
                _ => {
                    let value: f32 = words.next()?.parse().ok()?;
                    match name {
                        "opacity" => targets.opacity = Some(value.clamp(0.0, 1.0)),
                        "x" => targets.x = Some(value),
                        "y" => targets.y = Some(value),
                        _ => return None,
                    }
                }
            }
        }
        if targets == ExitTargets::default() {
            return None;
        }
        Some(Self {
            transition: phase_transition,
            targets,
            stagger,
        })
    }
}

/// One segment of a running exit: a timed glide from the value the node sat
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
    fn value_at(&self, elapsed: f32) -> f32 {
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

/// The engine-native alpha multiply a leaver paints through.
///
/// Core cannot reference `riode-primitives`' user-facing `Opacity` (the
/// dependency points the other way), and presence is engine machinery, so the
/// engine ships its own — identical body, one lane of uniforms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExitFade(pub f32);

impl Pass for ExitFade {
    fn wgsl(&self) -> &'static str {
        r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    (*payload).color = (*payload).color * uniforms.x;
}
"#
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        buffer[0..4].copy_from_slice(&self.0.to_le_bytes());
    }
}

/// Appends the exit fade to a paint bundle's composite chain, preserving every
/// pass already there.
pub fn faded_composite(base: &Option<Chain>, alpha: f32) -> Chain {
    let mut passes: Vec<std::sync::Arc<dyn Pass>> = base
        .as_ref()
        .map(|c| c.passes.as_ref().clone())
        .unwrap_or_default();
    passes.push(std::sync::Arc::new(ExitFade(alpha)));
    Chain {
        passes: std::sync::Arc::new(passes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::ChildSegment;
    use crate::foundation::{Key, Transform};
    use crate::runtime::{Engine, FrameReport};
    use std::rc::Rc;

    #[test]
    fn the_exit_grammar_parses_pairs_and_refuses_garbage() {
        let decl = ExitDeclaration::parse(
            "opacity 0 y -20",
            Transition::ease(0.2, Ease::OutCubic),
        )
        .expect("valid pairs parse");
        assert_eq!(decl.targets.opacity, Some(0.0));
        assert_eq!(decl.targets.y, Some(-20.0));
        assert_eq!(decl.targets.x, None);
        assert!(ExitDeclaration::parse("opacity", Transition::ease(0.2, Ease::OutCubic)).is_none());
        assert!(ExitDeclaration::parse("opacity gone", Transition::ease(0.2, Ease::OutCubic)).is_none());
        assert!(ExitDeclaration::parse("spin 5", Transition::ease(0.2, Ease::OutCubic)).is_none());
        assert!(ExitDeclaration::parse("", Transition::ease(0.2, Ease::OutCubic)).is_none());
    }

    #[test]
    fn the_grammar_takes_timing_words() {
        let decl = ExitDeclaration::parse(
            "opacity 0 y 20 ease 0.4 out stagger 0.05",
            Transition::ease(0.2, Ease::Linear),
        )
        .expect("timing words parse");
        assert_eq!(decl.targets.y, Some(20.0));
        match decl.transition.mode() {
            Mode::Timed(tween) => {
                assert_eq!(tween.duration, 0.4);
                assert_eq!(tween.ease, Ease::OutCubic);
            }
            Mode::Spring(_) => panic!("ease word overrides the transition"),
        }
        assert_eq!(decl.stagger, Some(0.05));
        // The bare ease word keeps the linear curve.
        let bare = ExitDeclaration::parse("opacity 1 ease 0.5", Transition::ease(0.2, Ease::Linear))
            .expect("bare ease parses");
        match bare.transition.mode() {
            Mode::Timed(tween) => assert_eq!(tween.ease, Ease::Linear),
            Mode::Spring(_) => panic!(),
        }
        // Unknown timing words invalidate the whole declaration.
        assert!(ExitDeclaration::parse("ease 0.3 sideways", Transition::ease(0.2, Ease::Linear)).is_none());
        assert!(ExitDeclaration::parse("stagger", Transition::ease(0.2, Ease::Linear)).is_none());
    }

    #[test]
    fn the_enter_run_glide_starts_at_the_target_and_lands_at_the_base() {
        let decl = ExitDeclaration::parse(
            "opacity 0 y 20",
            Transition::ease(0.2, Ease::Linear),
        )
        .unwrap();
        let mut run = ExitRun::start_entered(
            decl.transition,
            decl.targets,
            None,
            Transform::IDENTITY,
            0.0,
        );
        assert_eq!(run.alpha(), Some(0.0), "frame 0 is the declared from-state");
        assert_eq!(run.offset().1, Some(20.0));
        run.advance(0.1);
        assert!((run.alpha().unwrap() - 0.5).abs() < 1e-4);
        assert!((run.offset().1.unwrap() - 10.0).abs() < 1e-2);
        assert!(run.advance(0.1), "done at 0.2s");
        assert_eq!(run.alpha(), Some(1.0), "lands at the base");
        assert_eq!(run.offset().1, Some(0.0));
    }

    #[test]
    fn stagger_delays_the_run() {
        let decl = ExitDeclaration::parse("opacity 0", Transition::ease(0.2, Ease::Linear)).unwrap();
        let mut run = ExitRun::start_entered(
            decl.transition,
            decl.targets,
            None,
            Transform::IDENTITY,
            0.1,
        );
        run.advance(0.05);
        assert_eq!(run.alpha(), Some(0.0), "still held at the from-value");
        run.advance(0.05);
        assert!((run.alpha().unwrap() - 0.0).abs() < 1e-4, "just starting");
        run.advance(0.1);
        assert!(run.advance(0.1), "lands after delay + duration");
        assert_eq!(run.alpha(), Some(1.0));
    }

    #[test]
    fn the_run_glides_from_the_sit_value_and_lands_on_the_target() {
        let mut run = ExitRun::start(
            Transition::ease(0.2, Ease::Linear),
            ExitTargets {
                opacity: Some(0.0),
                x: None,
                y: Some(-40.0),
            },
            None,
            Transform::IDENTITY,
        );
        assert_eq!(run.alpha(), Some(1.0));
        run.advance(0.1);
        assert!((run.alpha().unwrap() - 0.5).abs() < 1e-4, "halfway at half time");
        assert!((run.offset().1.unwrap() + 20.0).abs() < 1e-2);
        assert!(!run.advance(0.05), "not done at 0.15s of 0.2s");
        assert!(run.advance(0.1), "done at 0.25s");
        assert_eq!(run.alpha(), Some(0.0));
        assert!((run.offset().1.unwrap() + 40.0).abs() < 1e-4);
    }

    thread_local! {
        static EXIT_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    }

    fn leaver_element() -> crate::dsl::Element {
        crate::dsl::Element::new(crate::dsl::GroupDef {
            key: Some(Key::from("leaver")),
            core: Default::default(),
            width: Some(crate::foundation::Sizing::of(crate::foundation::Size::Fixed(100.0))),
            height: Some(crate::foundation::Sizing::of(crate::foundation::Size::Fixed(100.0))),
            transform: Transform::IDENTITY,
            paint: Default::default(),
            layout: Default::default(),
            padding: Default::default(),
            clip: Default::default(),
            is_absolute: false,
            is_overlay: false,
            has_layer: false,
            scrollable: false,
            enter: None,
            layout_id: None,
            exit: EXIT_TEST.with(|e| e.get()).then(|| {
                ExitDeclaration::parse("opacity 0 y -20", Transition::ease(0.2, Ease::OutCubic))
                    .unwrap()
            }),
            isolate_children: false,
            anchor: None,
            aspect_ratio: None,
            presence: Default::default(),
            visible: true,
            hit_test: Default::default(),
            cursor: None,
            handlers: Default::default(),
            element_ref: None,
            bindings: Default::default(),
            child_segments: Vec::new(),
            exposed_attributes: Vec::new(),
        })
    }

    fn leaver_engine() -> (Engine, crate::reactive::Signal<bool>) {
        let mut engine = Engine::headless(400, 300);
        let on = engine.signal(true);
        let watched = on;
        let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
            if watched.get() {
                vec![leaver_element()]
            } else {
                vec![]
            }
        }))];
        let bindings = crate::tree::binding::DynamicBindings {
            children: Some(segments.clone()),
            ..Default::default()
        };
        let root = crate::dsl::Element::new(crate::dsl::GroupDef {
            key: None,
            core: Default::default(),
            width: Some(crate::foundation::Sizing::of(crate::foundation::Size::Fixed(400.0))),
            height: Some(crate::foundation::Sizing::of(crate::foundation::Size::Fixed(300.0))),
            transform: Transform::IDENTITY,
            paint: Default::default(),
            layout: Default::default(),
            padding: Default::default(),
            clip: Default::default(),
            is_absolute: false,
            is_overlay: false,
            has_layer: false,
            scrollable: false,
            enter: None,
            exit: None,
            layout_id: None,
            isolate_children: false,
            anchor: None,
            aspect_ratio: None,
            presence: Default::default(),
            visible: true,
            hit_test: Default::default(),
            cursor: None,
            handlers: Default::default(),
            element_ref: None,
            child_segments: segments,
            bindings,
            exposed_attributes: Vec::new(),
        });
        engine.mount(root);
        engine.frame();
        (engine, on)
    }

    #[test]
    fn a_removed_child_without_exit_purges_immediately() {
        EXIT_TEST.with(|e| e.set(false));
        let (mut engine, on) = leaver_engine();
        on.set(false);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(engine.rect(Key::from("leaver")).is_none(), "gone without exit");
        EXIT_TEST.with(|e| e.set(true));
    }

    #[test]
    fn a_removed_child_with_an_exit_stays_mounted_then_purges() {
        let (mut engine, on) = leaver_engine();
        assert!(engine.rect(Key::from("leaver")).is_some(), "mounted");
        on.set(false);
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();
        assert!(
            engine.rect(Key::from("leaver")).is_some(),
            "kept mounted while the exit runs"
        );
        // Half a second of frames: the 0.2s exit must have landed and purged.
        for _ in 0..30 {
            engine.advance(1.0 / 60.0);
            engine.frame();
        }
        assert!(
            engine.rect(Key::from("leaver")).is_none(),
            "purged once the exit reported done"
        );
    }
}
