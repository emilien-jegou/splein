// Single responsibility: Text as a retained layout leaf — the `Primitive` implementation for text.
//
// The engine treats a text node as opaque sizing and painting behavior behind the `Primitive`
// contract: it never shapes, wraps, or inspects glyphs itself. Wrapping width derivation,
// shaping calls, min-content floors, and display-list emission all live here, next to the
// shaping cache they rely on.
//
// Per-node text state (cached layout, selection span, settle placement) lives in the leaf's
// interior state, stashed in the node's opaque [`NodeState::leaf_state`] slot: it must survive
// same-type re-reconciles (leaf *instances* are replaced whenever their declaration changes).

use crate::text::caret_edges::{caret_edges, cluster_step, snap_to_edge};
use crate::text::config::TextConfig;
use crate::text::layout::TextLayout;
use crate::text::paint::{emit, ContentPaint};
use crate::text::selection::{
    caret_at_point, expand_selection, line_byte_ranges, move_grapheme, snap_to_boundary,
    word_bounds, word_edge,
};
use riode_core::foundation::{
    Baseline, Constraints, Direction, IntrinsicSize, Point, ResolvedRect, Size,
};
use riode_core::input::keyboard::{KeyCode, KeyEvent};
use riode_core::input::selection::{ContentSpan, SelectionGranularity};
use riode_core::input::{CaretAffinity, Composition};
use riode_core::scene::context::PaintContext;
use riode_core::scene::SceneCommand;
use riode_core::tree::binding::NodeBindings;
use riode_core::tree::flags::DirtyFlags;
use riode_core::tree::kind::{EditOutcome, LeafChange, MeasureCtx, Primitive, PrimitiveDirt};
use riode_core::tree::state::NodeState;
use riode_core::tree::style::NodeStyle;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Shaping-adjacent helpers on the declarative config: pure functions of the
/// config plus a shaping context, shared by the leaf's measure/refit paths.
/// Paint-time shaping intent.
#[derive(Clone, Copy)]
pub struct PaintShape {
    pub fit_width: bool,
    pub resolved_width: f32,
    pub resize_window: bool,
}

/// Measure-time width flags.
#[derive(Clone, Copy)]
pub struct WrapFlags {
    pub for_height: bool,
    pub resize_window: bool,
}

impl TextConfig {
    /// Shapes this run under constraints, returning its intrinsic size and layout.
    pub fn measure(
        &self,
        rt: &crate::text::TextContext,
        constraints: Constraints,
        resize_window: bool,
    ) -> (IntrinsicSize, Arc<TextLayout>) {
        let layout = rt.shape_config(self, constraints, resize_window);
        (layout.total_size, layout)
    }

    /// Whether a cached layout outgrows the inline size the node finally received.
    pub fn needs_refit(cached: Option<&TextLayout>, width: f32) -> bool {
        match cached {
            Some(layout) => layout.total_size.width.get() > width + 0.01,
            None => true,
        }
    }

    /// Re-shapes this run at an exact inline width.
    pub fn refit(
        &self,
        rt: &crate::text::TextContext,
        width: f32,
        resize_window: bool,
    ) -> Arc<TextLayout> {
        rt.shape_config(self, Constraints::tight_width(width), resize_window)
    }

    /// Layout to paint with: the cached run, or a fallback shaped at the used width.
    pub fn resolve_paint_layout(
        &self,
        rt: &crate::text::TextContext,
        cached: Option<Arc<TextLayout>>,
        shape: PaintShape,
    ) -> Arc<TextLayout> {
        cached.unwrap_or_else(|| {
            let max_w = if shape.fit_width {
                f32::INFINITY
            } else {
                shape.resolved_width.max(1.0)
            };
            rt.shape_config(
                self,
                Constraints::loose(max_w, f32::INFINITY),
                shape.resize_window,
            )
        })
    }
}

/// Interior per-node state of the text leaf. Persisted through re-reconciles
/// via [`NodeState::leaf_state`], so a selection survives an unchanged parent
/// re-render exactly as it did when this state sat in `NodeState` directly.
#[derive(Default, Clone)]
struct TextLeafState {
    /// Pre-shaped layout retained from the measure/refit passes (zero mutex
    /// locks during paint).
    cached_layout: Option<Arc<TextLayout>>,
    /// Ephemeral pointer selection for selectable content (readonly MVP).
    ///
    /// Written by the engine's selection orchestration through the leaf
    /// protocol; only dirties paint, never layout.
    selection: Option<ContentSpan>,
    /// Whether this run owns the content selection right now. Also written
    /// through the protocol, and the only reason the caret can be painted:
    /// paint runs from the retained chunk and never sees the router.
    focused: bool,
    /// Which side of a wrap boundary the caret is on.
    ///
    /// Set by the router from the key that moved it and read back by vertical movement and by the
    /// caret's own geometry, so the line the user *means* is the line they see.
    affinity: CaretAffinity,
    /// Past states, newest last, and the states undo has walked away from.
    ///
    /// Whole-content snapshots rather than deltas. A run's content is small and a delta model would
    /// have to stay correct through compositions, pastes and selection replaces — exactly where an
    /// undo stack rots. `HISTORY_LIMIT` bounds it so a long-lived field cannot grow without end.
    history: Vec<Snapshot>,
    future: Vec<Snapshot>,
    /// Whether the newest history entry is a run of typed characters that further typing extends.
    ///
    /// Browsers undo a word, not a keystroke. Without a clock the rule has to be structural: a run
    /// of printable inserts coalesces until something else edits the text.
    coalescing: bool,
    /// Byte range of a live input-method composition, in *content* offsets.
    ///
    /// The composing text is already part of `content` (see `input::Composition`), so this records
    /// what the next composition step replaces rather than holding a second copy of the text. `None`
    /// means nothing is composing.
    composition: Option<(usize, usize)>,
    /// Desired/displayed Y record driving the subpixel-while-moving /
    /// integer-when-resting decision. See `text::settle::TextPlacement`.
    placement: crate::text::settle::TextPlacement,
    /// Desired/displayed ink record driving the run's own ink transition
    /// (A3 text-side). See `text::props_settle::PropSettle`.
    props: crate::text::props_settle::PropSettle,
    /// The caret's blink phase. Owned here rather than in the config so it survives a re-render, and
    /// so two fields on screen blink on their own schedules.
    blink: crate::text::caret::CaretBlink,
}

type SharedLeafState = Rc<RefCell<TextLeafState>>;

/// One undo step: the text and the span that were there before an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    content: String,
    anchor: usize,
    focus: usize,
}

/// What a publication should do to the undo history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HistoryStep {
    /// Record the state being replaced as a new step.
    Push,
    /// Extend the current run of typed characters instead of opening a new step.
    Coalesce,
    /// Extend nothing and invalidate nothing: a composition's later updates replace their own range,
    /// which is still an edit as far as redo is concerned.
    Skip,
    /// Restore from the history itself: no step recorded, and the future kept — otherwise walking
    /// back one step would throw away the step it just came from.
    Restore,
}

impl Snapshot {
    /// The span this snapshot carries.
    fn contents(&self) -> ContentSpan {
        ContentSpan::new(self.anchor, self.focus)
    }
}

/// One publication: the text to install, and the bookkeeping that has to move with it.
struct Publication {
    next: String,
    span: ContentSpan,
    composition: Option<(usize, usize)>,
    step: HistoryStep,
}

/// How many undo steps a run keeps. Bounded because each step is a whole-content clone.
const HISTORY_LIMIT: usize = 100;

/// The retained text leaf: a declarative [`TextConfig`] plus interior mutability
/// for the reactive content the scheduler pushes in between frames.
pub struct TextLeaf {
    /// The retained config. `pub(crate)` so the span-click dispatch
    /// (`span_click`) can read it from its protocol impls.
    pub(crate) config: RefCell<TextConfig>,
}

impl TextLeaf {
    pub fn new(config: TextConfig) -> Self {
        Self {
            config: RefCell::new(config),
        }
    }

    /// Takes the leaf's state slot, creating it on first touch. The slot is
    /// typed by this implementation; a stale slot from a different leaf type
    /// is replaced (the reconciler normally drops those on type change).
    fn state_slot(state: &mut NodeState) -> SharedLeafState {
        if let Some(any) = &state.leaf_state {
            if let Ok(rc) = any.clone().downcast::<RefCell<TextLeafState>>() {
                return rc;
            }
        }
        let rc: SharedLeafState = Rc::default();
        state.leaf_state = Some(rc.clone());
        rc
    }

    /// Borrows the leaf's state slot for read-only capability calls.
    /// The retained shaped layout, if measure/refit has produced one. Read-only
    /// capability access (span click dispatch reads it to hit-test).
    pub(crate) fn cached_layout(state: &NodeState) -> Option<Arc<TextLayout>> {
        let slot = Self::state_view(state)?;
        let layout = slot.borrow().cached_layout.clone();
        layout
    }

    /// The byte offsets this leaf's caret may occupy, as the shaper divided them.
    ///
    /// `None` before the first shape, where only the string knows its own granularity.
    fn caret_sites(&self, state: &NodeState) -> Option<Vec<usize>> {
        let layout = Self::cached_layout(state)?;
        let content = self.config.borrow().content.clone();
        Some(caret_edges(&layout, &content))
    }

    fn state_view(state: &NodeState) -> Option<SharedLeafState> {
        state
            .leaf_state
            .as_ref()?
            .clone()
            .downcast::<RefCell<TextLeafState>>()
            .ok()
    }

    /// Applies the single-line rule to text about to be inserted.
    ///
    /// A newline becomes a space rather than disappearing — that is what a browser does with a
    /// multi-line paste into a single-line input, and it keeps the words apart.
    fn sanitize(text: &str, single_line: bool) -> String {
        if single_line {
            text.replace('\n', " ").replace('\r', "")
        } else {
            text.to_string()
        }
    }

    /// Trims an insert so the run stays within `max_chars`.
    ///
    /// The budget is the limit minus what survives the edit, i.e. everything except the span being
    /// replaced — which is why a paste over a selection may be longer than the limit on its own.
    fn truncate(
        content: &str,
        start: usize,
        end: usize,
        text: &str,
        max_chars: Option<usize>,
    ) -> String {
        let Some(max) = max_chars else {
            return text.to_string();
        };
        let kept =
            content.chars().count() - content.get(start..end).map_or(0, |s| s.chars().count());
        let room = max.saturating_sub(kept);
        text.chars().take(room).collect()
    }

    /// The state an edit is about to overwrite.
    fn snapshot(&self, slot: &SharedLeafState) -> Snapshot {
        let span = slot.borrow().selection.unwrap_or(ContentSpan::new(0, 0));
        Snapshot {
            content: self.config.borrow().content.clone(),
            anchor: span.anchor,
            focus: span.focus,
        }
    }

    /// Publishes new text: writes it, drops the stale layout, snaps the span and records the step.
    ///
    /// Returns the outcome plus the write-back handler the caller must invoke once every borrow is
    /// gone — an `on_input` that re-renders synchronously would otherwise hit a live `RefCell`. A
    /// publication that changed nothing still normalises the span: an inert key must not leave it
    /// half-way through a cluster.
    fn publish(
        &self,
        slot: &SharedLeafState,
        edit: Publication,
    ) -> (EditOutcome, Option<crate::text::TextInput>) {
        let Publication {
            next,
            span,
            composition,
            step,
        } = edit;
        let before = self.snapshot(slot);
        let changed = {
            let mut config = self.config.borrow_mut();
            if config.content == next {
                false
            } else {
                config.content = next.clone();
                // The cached layout measured the old text; dropping it makes the next measure re-shape.
                slot.borrow_mut().cached_layout = None;
                true
            }
        };
        if changed {
            let mut leaf_state = slot.borrow_mut();
            match step {
                HistoryStep::Restore | HistoryStep::Skip => {}
                HistoryStep::Push => {
                    leaf_state.coalescing = false;
                    leaf_state.history.push(before);
                }
                // The first insert of a run opens the step; the rest extend it, so a typed word
                // undoes as one edit instead of one character at a time.
                HistoryStep::Coalesce => {
                    if !leaf_state.coalescing {
                        leaf_state.coalescing = true;
                        leaf_state.history.push(before);
                    }
                }
            }
            if leaf_state.history.len() > HISTORY_LIMIT {
                leaf_state.history.remove(0);
            }
            if step != HistoryStep::Restore {
                // Any new edit invalidates what undo walked away from.
                leaf_state.future.clear();
            }
        }
        let handler = self.config.borrow().on_input.clone().filter(|_| changed);
        let span = ContentSpan::new(
            snap_to_boundary(&next, span.anchor.min(next.len())),
            snap_to_boundary(&next, span.focus.min(next.len())),
        );
        let mut leaf_state = slot.borrow_mut();
        leaf_state.selection = Some(span);
        leaf_state.composition = composition;
        // An edit always leaves a caret that thinks of itself as the start of what follows.
        leaf_state.affinity = CaretAffinity::Downstream;
        drop(leaf_state);
        (EditOutcome { changed, span }, handler)
    }

    /// Walks one step back (`forward == false`) or forward through the history.
    ///
    /// A run with nothing to undo still *consumes* the key: `Ctrl+Z` in a field is never the app's
    /// shortcut, even when the field has no history.
    fn step_history(&self, state: &mut NodeState, forward: bool) -> Option<EditOutcome> {
        if !self.config.borrow().editable {
            return None;
        }
        let slot = Self::state_slot(state);
        let current = self.snapshot(&slot);
        let step = {
            let mut leaf_state = slot.borrow_mut();
            if forward {
                leaf_state.future.pop()
            } else {
                leaf_state.history.pop()
            }
        };
        let Some(step) = step else {
            return Some(EditOutcome {
                changed: false,
                span: current.contents(),
            });
        };
        {
            let mut leaf_state = slot.borrow_mut();
            leaf_state.coalescing = false;
            if forward {
                leaf_state.history.push(current);
            } else {
                leaf_state.future.push(current);
            }
        }
        let span = ContentSpan::new(step.anchor, step.focus);
        let (outcome, handler) = self.publish(
            &slot,
            Publication {
                next: step.content,
                span,
                composition: None,
                step: HistoryStep::Restore,
            },
        );
        self.notify(handler);
        Some(outcome)
    }

    /// Runs the write-back handler, if any, with the text now on screen.
    /// Tells the run's own `on:input` handler what the content is now.
    ///
    /// After the edit, not before it: the callback is a notification (see [`InputInfo`]), so the key
    /// has already been consumed and the write already landed by the time it runs. The payload is the
    /// whole content rather than a delta, because that is the question every caller asks — the widget
    /// layer relays it straight into a `Signal<String>`, and a delta would need an offset model the
    /// run would then have to keep true.
    ///
    /// [`InputInfo`]: riode_core::input::InputInfo
    fn notify(&self, handler: Option<crate::text::TextInput>) {
        let Some(handler) = handler else {
            return;
        };
        let info = riode_core::input::InputInfo {
            text: self.config.borrow().content.clone(),
        };
        (handler.0)(&info);
    }

    /// Inline width text wraps against, from the node's width intent and offered space.
    ///
    /// `Fit` means CSS `fit-content` on both probes:
    /// `max(min-content, min(max-content, available))`. A bounded offer folds
    /// the text instead of reporting max-content, so a fit container is capped
    /// by its parent rather than stretched by its longest line; an unbounded
    /// offer still shapes max-content.
    fn wrap_width(
        config: &TextConfig,
        style_width: Size,
        rt: &crate::text::TextContext,
        constraints: Constraints,
        flags: WrapFlags,
    ) -> f32 {
        let WrapFlags {
            for_height,
            resize_window,
        } = flags;
        // When the width is already resolved (tight), reuse it directly instead of
        // re-applying the sizing intent, which would double-count Fill/Percent and
        // ignore a wrapped cross size.
        if constraints.is_tight_width() {
            return constraints.max_width.max(0.0);
        }
        // Refusing to wrap means unbounded by definition; the parent caps the
        // box and paint clips. Balance searches its own width inside shaping:
        // item sizing takes the full offer, height sizing takes the offer
        // directly so the search runs inside the final box.
        let available = constraints.max_width;
        if config.effective_wrap().is_nowrap() {
            return f32::INFINITY;
        }
        if config.effective_wrap().is_balance() {
            if for_height && available.is_finite() {
                return available.max(0.0);
            }
            return f32::INFINITY;
        }
        match style_width {
            // The two ends of the same measurement, named: `fit(min)` asks for the longest
            // unbreakable stretch and `fit(max)` for the whole run, so a wrap width is not the
            // question either of them is asking.
            Size::FitMin => rt.min_inline_width(config, resize_window).max(0.0),
            Size::FitMax => rt.max_inline_width(config, resize_window).max(0.0),
            Size::Fold => {
                // Fold never stretches a parent: intrinsic is min-content on
                // both probes, and the fold itself happens at the assigned
                // box (forced refit). Unbounded offers degrade to Fit only
                // downstream, where min(max-content, infinity) is max-content.
                rt.min_inline_width(config, resize_window).max(0.0)
            }
            // An unstated width measures like `fit`: text has no size of its own beyond what it needs.
            Size::Auto | Size::Fit => {
                if !available.is_finite() {
                    return f32::INFINITY;
                }
                let min = rt.min_inline_width(config, resize_window);
                let max = rt.max_inline_width(config, resize_window);
                min.max(0.0).max(max.min(available.max(0.0)))
            }
            Size::Fill { .. } => {
                if available.is_finite() {
                    available.max(0.0)
                } else {
                    f32::INFINITY
                }
            }
            Size::Fixed(value) => {
                if available.is_finite() {
                    value.min(available).max(0.0)
                } else {
                    value.max(0.0)
                }
            }
            Size::Percent(ratio) => {
                if available.is_finite() {
                    (available * ratio).max(0.0)
                } else {
                    f32::INFINITY
                }
            }
            // Viewport units fold to fixed px in `resolve_node_bounds` before
            // this probe; a straggler here measures as fit-content.
            Size::Vw(_) | Size::Vh(_) | Size::Vmin(_) | Size::Vmax(_) => {
                let min = rt.min_inline_width(config, resize_window);
                let max = rt.max_inline_width(config, resize_window);
                min.max(0.0).max(max.min(available.max(0.0)))
            }
        }
    }
}

#[cfg(test)]
mod named_prop_tests {
    use super::TextLeaf;
    use crate::text::{
        props::{text_color, text_fs},
        text,
    };
    use riode_core::foundation::Color;
    use riode_core::tree::binding::NodeBindings;
    use riode_core::tree::kind::PrimitiveDirt;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A run size is a shaping input, a colour is not: the first has to re-measure and re-lay-out
    /// (or the new glyphs draw into the old box), the second re-paints the same glyphs in place.
    ///
    /// Asked of the leaf rather than declared per attribute, because only the leaf knows which of
    /// its values it reads at shaping time — see `TextConfig::dirt_since`.
    #[test]
    fn a_size_binding_reshapes_where_a_colour_binding_only_repaints() {
        let size = text("sized")
            .prop::<text_fs>(|| riode_core::foundation::Length::from(30.0))
            .into_leaf();
        let bindings = NodeBindings::from_store(size.bindings.clone());
        assert_eq!(
            size.primitive.update_paint_bindings(&bindings),
            PrimitiveDirt::Shape,
            "a new size re-shapes the run"
        );
        assert_eq!(
            size.primitive.update_paint_bindings(&bindings),
            PrimitiveDirt::None,
            "an unchanged size settles"
        );

        let ink = text("inked")
            .prop::<text_color>(|| Color::BLACK)
            .into_leaf();
        let bindings = NodeBindings::from_store(ink.bindings.clone());
        assert_eq!(
            ink.primitive.update_paint_bindings(&bindings),
            PrimitiveDirt::Paint,
            "a new colour keeps the glyphs where they are"
        );
    }

    /// An arm that goes on and off restates the value it guards, and both directions re-shape.
    #[test]
    fn a_size_arm_goes_on_and_off_without_a_rebuild() {
        let active = Rc::new(Cell::new(false));
        let gate = Rc::clone(&active);
        let leaf = text("conditional size")
            .prop_when::<text_fs>(move || gate.get(), 30.0f32)
            .into_leaf();
        let bindings = NodeBindings::from_store(leaf.bindings.clone());
        let text_leaf = leaf
            .primitive
            .as_any()
            .downcast_ref::<TextLeaf>()
            .expect("text builder creates a TextLeaf");

        assert_eq!(
            leaf.primitive.update_paint_bindings(&bindings),
            PrimitiveDirt::None,
            "an arm that is off states the base size back"
        );
        active.set(true);
        assert_eq!(
            leaf.primitive.update_paint_bindings(&bindings),
            PrimitiveDirt::Shape,
            "an arm that goes on re-shapes"
        );
        assert_eq!(text_leaf.config.borrow().size, 30.0);
        active.set(false);
        assert_eq!(
            leaf.primitive.update_paint_bindings(&bindings),
            PrimitiveDirt::Shape,
            "and withdraws to the base size, again re-shaping"
        );
        assert_eq!(text_leaf.config.borrow().size, 14.0);
    }

    #[test]
    fn reactive_text_color_updates_text_owned_config() {
        let leaf = text("named text color")
            .prop::<text_color>(|| Color::BLACK)
            .into_leaf();
        assert!(!leaf.dynamic);
        assert!(leaf.paint_dynamic);
        let bindings = NodeBindings::from_store(leaf.bindings.clone());

        assert!(leaf.primitive.update_paint_bindings(&bindings).changed());
        let text_leaf = leaf
            .primitive
            .as_any()
            .downcast_ref::<TextLeaf>()
            .expect("text builder creates a TextLeaf");
        assert_eq!(text_leaf.config.borrow().color, Color::BLACK);
    }

    /// The plain setter and the `text:` property are one lane: `color=` writes the same deferred entry
    /// `text:color=` writes, so a binding is live through either spelling — the trap this closed was a
    /// plain `color={sig}` that read as live and was a still frame.
    #[test]
    fn the_plain_colour_setter_is_the_deferred_entry() {
        use riode_core::reactive::{ambient_guard, ReactiveRuntime, Signal};
        let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::default()));
        let _ambient = ambient_guard(&runtime);
        let tint = Signal::new(Rc::clone(&runtime), Color::BLACK);
        let read = tint;
        let leaf = text("live ink").color(move || read.get()).into_leaf();
        assert!(leaf.paint_dynamic, "a producer opens the paint binding");

        let bindings = NodeBindings::from_store(leaf.bindings.clone());
        let text_leaf = leaf
            .primitive
            .as_any()
            .downcast_ref::<TextLeaf>()
            .expect("text builder creates a TextLeaf");
        leaf.primitive.update_paint_bindings(&bindings);
        assert_eq!(text_leaf.config.borrow().color, Color::BLACK);

        tint.set(Color::rgba().r(1.0).g(0.0).b(0.0).a(1.0).call());
        leaf.primitive.update_paint_bindings(&bindings);
        assert_eq!(
            text_leaf.config.borrow().color,
            Color::rgba().r(1.0).g(0.0).b(0.0).a(1.0).call(),
            "`color={{…}}` re-reads"
        );
    }

    #[test]
    fn inactive_text_color_condition_restores_the_base_prop() {
        let active = Rc::new(Cell::new(false));
        let condition = Rc::clone(&active);
        let leaf = text("conditional text color")
            .prop::<text_color>(Color::WHITE)
            .prop_when::<text_color>(move || condition.get(), Color::BLACK)
            .into_leaf();
        let bindings = NodeBindings::from_store(leaf.bindings.clone());
        let text_leaf = leaf
            .primitive
            .as_any()
            .downcast_ref::<TextLeaf>()
            .expect("text builder creates a TextLeaf");

        leaf.primitive.update_paint_bindings(&bindings);
        assert_eq!(text_leaf.config.borrow().color, Color::WHITE);
        active.set(true);
        leaf.primitive.update_paint_bindings(&bindings);
        assert_eq!(text_leaf.config.borrow().color, Color::BLACK);
        active.set(false);
        leaf.primitive.update_paint_bindings(&bindings);
        assert_eq!(text_leaf.config.borrow().color, Color::WHITE);
    }
}

fn select_all_on_command(event: &KeyEvent, len: usize) -> Option<ContentSpan> {
    if !event.command_modifier() {
        return None;
    }
    let c = event.command_char()?;
    c.eq_ignore_ascii_case(&'a').then_some(ContentSpan {
        anchor: 0,
        focus: len,
    })
}

struct NavInput<'a> {
    layout: &'a TextLayout,
    /// The offsets the caret may occupy: the shaper's clusters, not the string's graphemes.
    edges: &'a [usize],
    affinity: CaretAffinity,
    content: &'a str,
    caret: usize,
    anchor: usize,
    event: &'a KeyEvent,
    collapsed: bool,
    goal_x: Option<f32>,
}

fn next_span(input: NavInput<'_>) -> Option<(Option<(usize, usize)>, bool)> {
    let NavInput {
        layout,
        edges,
        affinity,
        content,
        caret,
        anchor,
        event,
        collapsed,
        goal_x,
    } = input;
    let len = content.len();
    let shift = event.shift;
    let extend = |a: usize, f: usize| if shift { (a, f) } else { (f, f) };
    let mut keep_goal = false;
    let next: Option<(usize, usize)> = match &event.code {
        KeyCode::Escape => Some((caret, caret)),
        KeyCode::Left => {
            if event.command_modifier() {
                let f = word_edge(content, caret, -1);
                Some(extend(anchor, f))
            } else if !shift && !collapsed {
                let c = anchor.min(caret);
                Some((c, c))
            } else {
                let f = cluster_step(edges, caret, -1);
                Some(extend(anchor, f))
            }
        }
        KeyCode::Right => {
            if event.command_modifier() {
                let f = word_edge(content, caret, 1);
                Some(extend(anchor, f))
            } else if !shift && !collapsed {
                let c = anchor.max(caret);
                Some((c, c))
            } else {
                let f = cluster_step(edges, caret, 1);
                Some(extend(anchor, f))
            }
        }
        KeyCode::Up | KeyCode::Down => {
            let dir = if matches!(&event.code, KeyCode::Up) {
                -1
            } else {
                1
            };
            let (line, x) = layout.caret_line_col_at(content, caret, affinity)?;
            let gx = goal_x.unwrap_or(x);
            // A caret step is signed and the line list is not: the step saturates at both
            // ends instead of wrapping into the other end of the document.
            let last = layout.lines.len().saturating_sub(1);
            let step = isize::try_from(dir).unwrap_or(0);
            let target = line.saturating_add_signed(step).min(last);
            let f = layout.offset_at_visual_line(content, target, gx)?;
            keep_goal = true;
            Some(extend(anchor, f))
        }
        KeyCode::Home | KeyCode::End => {
            let f = if event.command_modifier() {
                if matches!(&event.code, KeyCode::Home) {
                    0
                } else {
                    len
                }
            } else {
                let (line, _) = layout.caret_line_col_at(content, caret, affinity)?;
                let ranges = line_byte_ranges(layout, content);
                let (ls, le) = ranges[line];
                if matches!(&event.code, KeyCode::Home) {
                    ls
                } else {
                    le
                }
            };
            Some(extend(anchor, f))
        }
        KeyCode::PageUp | KeyCode::PageDown => return Some((None, false)),
        KeyCode::Char(_)
        | KeyCode::Text(_)
        | KeyCode::Enter
        | KeyCode::Backspace
        | KeyCode::Delete
        | KeyCode::Insert
        | KeyCode::Tab
        | KeyCode::Function(_) => return Some((None, false)),
    };
    if !keep_goal {
        return Some((next, false));
    }
    Some((next, keep_goal))
}

impl Primitive for TextLeaf {
    /// The run's shadow, which is the one thing a text box paints outside itself: offset plus
    /// `3σ` plus spread past every edge. Without this the node's bounds are its box, so a shadow
    /// reaches past a chunk's cull rect and past the damage a change to the run repaints.
    fn ink_reach(&self, _style: &NodeStyle, _state: &NodeState) -> f32 {
        self.config
            .borrow()
            .text_shadow
            .as_ref()
            .map_or(0.0, riode_core::scene::glyph_shadow::GlyphShadow::outset)
    }

    fn has_clickable_content(&self) -> bool {
        crate::text::span_click::clickable(&self.config.borrow())
    }

    fn click_content_at(
        &self,
        state: &NodeState,
        local: Point,
        click: &riode_core::input::ClickInfo,
    ) -> bool {
        let config = self.config.borrow();
        crate::text::span_click::click_at()
            .config(&config)
            .state(state)
            .local(local)
            .click(click)
            .call()
    }

    fn measure(&self, style: &NodeStyle, state: &mut NodeState, ctx: &MeasureCtx) -> IntrinsicSize {
        let text = crate::text::shared_text();
        let slot = Self::state_slot(state);
        let config = self.config.borrow();
        let wrap_w = Self::wrap_width(
            &config,
            style.width,
            text.as_ref(),
            ctx.constraints,
            WrapFlags {
                for_height: ctx.for_height,
                resize_window: ctx.resize_window,
            },
        );
        let effective = Constraints {
            min_width: 0.0,
            max_width: wrap_w,
            min_height: 0.0,
            max_height: f32::INFINITY,
        };
        let layout = text.shape_config(&config, effective, ctx.resize_window);
        let size = layout.total_size;
        slot.borrow_mut().cached_layout = Some(layout);
        size
    }

    /// The two ends of this run's type: the first baseline and the last one.
    ///
    /// Both are already in the shaped layout — a paragraph has one baseline per line, and the two a
    /// row can align against are its ends. A one-line run answers the same number twice, which is why
    /// `items="baseline"` and `items="baseline(last)"` agree there and only part ways on a paragraph
    /// that wrapped.
    fn baseline(&self, _style: &NodeStyle, state: &NodeState) -> Option<Baseline> {
        let layout = Self::cached_layout(state)?;
        let first = layout.lines.first()?.baseline;
        let last = layout.lines.last()?.baseline;
        Some(Baseline { first, last })
    }

    fn min_content(&self, _style: &NodeStyle, axis: Direction) -> f32 {
        let text = crate::text::shared_text();
        let config = self.config.borrow();
        match axis {
            Direction::Horizontal => text.min_inline_width(&config, false),
            // A run always needs one line box, never zero, so it cannot be crushed
            // out of existence.
            Direction::Vertical => config.line_height.resolve(config.size),
        }
    }

    fn refit_to_width(
        &self,
        style: &NodeStyle,
        state: &mut NodeState,
        width: f32,
        resize_window: bool,
    ) {
        let text = crate::text::shared_text();
        let slot = Self::state_slot(state);
        let config = self.config.borrow();
        let force = style.width.is_fold();
        let cached = slot.borrow().cached_layout.clone();
        if !force && !TextConfig::needs_refit(cached.as_deref(), width) {
            return;
        }
        let layout = config.refit(text.as_ref(), width, resize_window);
        slot.borrow_mut().cached_layout = Some(layout);
    }

    fn paint(
        &self,
        style: &NodeStyle,
        state: &mut NodeState,
        ctx: &mut PaintContext,
        bounds: ResolvedRect,
    ) {
        let config = self.config.borrow();
        let slot = Self::state_slot(state);
        // Layout to paint with: the cached run, or a fallback shaped at the used width.
        // The padding layout actually used: a share in it was resolved against the containing block,
        // which paint has no way to name.
        let pad = state.used_padding();
        let layout = config.resolve_paint_layout(
            crate::text::shared_text().as_ref(),
            slot.borrow().cached_layout.clone(),
            PaintShape {
                fit_width: style.width.measures_content(),
                resolved_width: (bounds.width - pad.horizontal(None)).max(0.0),
                resize_window: ctx.resize_window(),
            },
        );
        let run_y = ctx.abs_origin_y() + pad.top.points().get();
        let adj = slot
            .borrow_mut()
            .placement
            .observe(run_y, crate::text::baseline_snap_y());
        // Ink transition (A3 text-side): observe the desired ink, paint the
        // displayed one. Only a mid-fade frame pays for a config clone.
        let displayed_ink = slot
            .borrow_mut()
            .props
            .observe(config.color, crate::text::baseline_snap_y());
        ctx.mark_has_glyph_runs();
        ctx.and_settled(slot.borrow().placement.is_settled());
        ctx.and_settled(slot.borrow().props.is_settled(config.color));
        if !pad.is_zero() {
            ctx.command(SceneCommand::PushOffset(Point::new(
                pad.left.points().get(),
                pad.top.points().get(),
            )));
        }
        if adj != 0.0 {
            ctx.command(SceneCommand::PushOffset(Point::new(0.0, adj)));
        }
        let content = {
            let slot = slot.borrow();
            let focused = slot.focused && slot.selection.is_some_and(|s| s.anchor == s.focus);
            let caret = config.caret_theme.unwrap_or_default();
            slot.blink.set_theme(caret);
            // A caret that must blink has to keep the pacer awake: a settled scene is not repainted,
            // so the off half would never arrive.
            if focused && config.caret_fill.is_some() {
                ctx.and_settled(false);
            }
            ContentPaint {
                selection: slot.selection,
                focused: slot.focused,
                caret_visible: focused && slot.blink.visible_at(riode_core::runtime::now_secs()),
                caret_width: caret.width,
                caret_affinity: slot.affinity,
            }
        };
        let ink_ref: Option<TextConfig> = (displayed_ink != config.color).then(|| TextConfig {
            color: displayed_ink,
            ..config.clone()
        });
        let emit_config = ink_ref.as_ref().unwrap_or(&config);
        emit(emit_config, &layout, ctx, content);
        if adj != 0.0 {
            ctx.command(SceneCommand::PopOffset);
        }
        if !pad.is_zero() {
            ctx.command(SceneCommand::PopOffset);
        }
    }

    fn update_bindings(&self, bindings: &NodeBindings) -> bool {
        let mut config = self.config.borrow_mut();
        bindings.update_content(&mut config.content)
    }

    fn update_paint_bindings(&self, bindings: &NodeBindings) -> PrimitiveDirt {
        let mut config = self.config.borrow_mut();
        bindings.update_primitive_paint(&mut *config)
    }

    fn selectable(&self) -> bool {
        let config = self.config.borrow();
        // An editable run is selectable whether or not the caller said so: a caret needs a span.
        config.selectable || config.editable
    }

    fn content(&self) -> Option<String> {
        Some(self.config.borrow().content.clone())
    }

    fn flows_inline(&self) -> bool {
        self.config.borrow().inline
    }

    fn caret_at(&self, state: &NodeState, local: Point) -> Option<usize> {
        let slot = Self::state_view(state)?;
        let layout = slot.borrow().cached_layout.clone()?;
        let content = self.config.borrow().content.clone();
        Some(caret_at_point(&layout, &content, local))
    }

    fn expand_selection(
        &self,
        state: &NodeState,
        anchor: usize,
        focus: usize,
        granularity: SelectionGranularity,
    ) -> Option<(usize, usize)> {
        let content = self.config.borrow().content.clone();
        if granularity == SelectionGranularity::Line {
            // The one granularity defined on the layout rather than on the content: a display line is
            // what a wrap produced, and no content offset can say where it ended.
            let slot = Self::state_view(state)?;
            let layout = slot.borrow().cached_layout.clone()?;
            return Some(layout.line_span(&content, anchor, focus));
        }
        let expanded = expand_selection(
            &content,
            super::selection::TextSelection { anchor, focus },
            granularity,
        );
        let (s, e) = expanded.normalized();
        Some((s, e))
    }

    fn snap_offset(&self, state: &NodeState, offset: usize) -> Option<usize> {
        // A stored offset can land inside a ligature, where there is no position to draw; the
        // shaper's own edges are the answer, and graphemes are the fallback before a layout exists.
        Some(match self.caret_sites(state) {
            Some(edges) => snap_to_edge(&edges, offset),
            None => snap_to_boundary(&self.config.borrow().content, offset),
        })
    }

    fn word_span(&self, state: &NodeState, offset: usize) -> Option<(usize, usize)> {
        let _ = state;
        let content = self.config.borrow().content.clone();
        Some(word_bounds(&content, offset))
    }

    /// Editing is the one leaf capability that mutates, so it reports the re-measure itself.
    ///
    /// The caret is taken from the leaf's own stored span: the engine has already synced it, and
    /// reading it here keeps "where am I editing" a leaf fact rather than a second source of truth.
    fn edit_content(&self, state: &mut NodeState, event: &KeyEvent) -> Option<EditOutcome> {
        if !self.config.borrow().editable {
            return None;
        }
        let slot = Self::state_slot(state);
        // A keystroke restarts the blink at *visible*: a caret caught in its off half while the user
        // types reads as a dropped keystroke (§13.5).
        slot.borrow().blink.reset();
        let span = slot.borrow().selection.unwrap_or(ContentSpan::new(0, 0));
        let (start, end) = span.normalized();
        let content = self.config.borrow().content.clone();
        let (start, end) = (start.min(content.len()), end.min(content.len()));
        let caret = span.focus.min(content.len());
        let sites = self.caret_sites(state);
        let step = |offset: usize, dir: i8| match &sites {
            Some(edges) => cluster_step(edges, offset, dir),
            None => move_grapheme(&content, offset, dir),
        };
        let (policy, max_chars) = {
            let config = self.config.borrow();
            (config.single_line, config.max_chars)
        };
        let insert = |text: &str| {
            // Policy first, then the budget: a newline dropped by the single-line rule must not eat
            // a character's worth of the limit.
            let text = Self::sanitize(text, policy);
            let text = Self::truncate(&content, start, end, &text, max_chars);
            let mut next = content.clone();
            next.replace_range(start..end, &text);
            let caret = start + text.len();
            (next, caret)
        };
        let (next, caret) = match &event.code {
            KeyCode::Char(c) if !event.command_modifier() => {
                let mut buf = [0u8; 4];
                insert(c.encode_utf8(&mut buf))
            }
            KeyCode::Text(text) if !event.command_modifier() => insert(text),
            // A single-line run consumes `Enter` and does nothing: submitting is the app's call, and
            // a field that quietly grew a second line would not be a field.
            KeyCode::Enter if policy => {
                return Some(EditOutcome {
                    changed: false,
                    span,
                })
            }
            KeyCode::Enter => insert("\n"),
            KeyCode::Backspace => {
                // A non-collapsed span deletes the selection; a collapsed one deletes the cluster
                // before the caret, so a combining sequence never comes apart.
                let from = if start < end { start } else { step(caret, -1) };
                let to = if start < end { end } else { caret };
                let mut next = content.clone();
                next.replace_range(from..to, "");
                (next, from)
            }
            KeyCode::Delete => {
                let to = if start < end { end } else { step(caret, 1) };
                let mut next = content.clone();
                next.replace_range(start..to, "");
                (next, start)
            }
            _ => return None,
        };
        // A printable insert into a collapsed caret is one step per *run*. Every other edit is a
        // step of its own: merging a delete, an Enter or a selection replace into the typing run
        // would make undo skip the thing the user just did.
        let step = match &event.code {
            KeyCode::Char(_) | KeyCode::Text(_) if start == end => HistoryStep::Coalesce,
            _ => HistoryStep::Push,
        };
        let (outcome, handler) = self.publish(
            &slot,
            Publication {
                next,
                span: ContentSpan::new(caret, caret),
                composition: None,
                step,
            },
        );
        self.notify(handler);
        Some(outcome)
    }

    /// Applies an input-method step the way [`Primitive::edit_content`] applies a keystroke.
    ///
    /// Inline composition: the preedit text is written into `content` now and its range is kept in
    /// the leaf's state, so the next step knows what to replace. That is why no display offset ever
    /// has to be mapped back — the reason an IME normally breaks selection, hit testing and copy.
    fn compose(&self, state: &mut NodeState, event: &Composition) -> Option<EditOutcome> {
        if !self.config.borrow().editable {
            return None;
        }
        let slot = Self::state_slot(state);
        let content = self.config.borrow().content.clone();
        let stored = slot.borrow().composition;
        let span = slot.borrow().selection.unwrap_or(ContentSpan::new(0, 0));
        // A composition replaces what it covers: its own previous range, or the selection when it is
        // starting, which is what typing over a selection does too. Clamped, because the app may
        // have rewritten the content underneath it.
        let (sel_start, sel_end) = span.normalized();
        let (start, end) = stored.unwrap_or((sel_start, sel_end));
        let (start, end) = (start.min(content.len()), end.min(content.len()));
        if matches!(event, Composition::Cancel) && stored.is_none() {
            // Nothing was composing, so there is nothing to discard — and the selection must survive.
            return Some(EditOutcome {
                changed: false,
                span,
            });
        }
        if start > end {
            return Some(EditOutcome {
                changed: false,
                span,
            });
        }
        let (policy, max_chars) = {
            let config = self.config.borrow();
            (config.single_line, config.max_chars)
        };
        let fit = |text: &str| {
            let text = Self::sanitize(text, policy);
            Self::truncate(&content, start, end, &text, max_chars)
        };
        let (next, caret, composition) = match event {
            Composition::Update(text) => {
                let text = fit(text);
                let mut next = content.clone();
                next.replace_range(start..end, &text);
                let caret = start + text.len();
                (next, caret, Some((start, caret)))
            }
            Composition::Commit(text) => {
                let text = fit(text);
                let mut next = content.clone();
                next.replace_range(start..end, &text);
                (next, start + text.len(), None)
            }
            Composition::Cancel => {
                let mut next = content.clone();
                next.replace_range(start..end, "");
                (next, start, None)
            }
        };
        // The composition opens one step when it starts and extends nothing after that: each update
        // replaces the range it already wrote, so a step per update would leave undo walking back
        // through half-composed kana.
        let step = if stored.is_none() && composition.is_some() {
            HistoryStep::Push
        } else {
            HistoryStep::Skip
        };
        let (outcome, handler) = self.publish(
            &slot,
            Publication {
                next,
                span: ContentSpan::new(caret, caret),
                composition,
                step,
            },
        );
        if matches!(event, Composition::Cancel) {
            // The step the composition opened now names exactly the state we just went back to, so
            // keeping it would make the next undo do nothing visible.
            let mut leaf_state = slot.borrow_mut();
            if leaf_state.coalescing || leaf_state.history.last().is_some() {
                leaf_state.history.pop();
                leaf_state.coalescing = false;
            }
        }
        self.notify(handler);
        Some(outcome)
    }

    /// Steps the run's history one edit backwards.
    fn undo(&self, state: &mut NodeState) -> Option<EditOutcome> {
        self.step_history(state, false)
    }

    /// Steps the run's history one edit forwards again.
    fn redo(&self, state: &mut NodeState) -> Option<EditOutcome> {
        self.step_history(state, true)
    }

    fn end_composition(&self, state: &mut NodeState) {
        if let Some(slot) = Self::state_view(state) {
            slot.borrow_mut().composition = None;
        }
    }

    fn editable(&self) -> bool {
        self.config.borrow().editable
    }

    fn caret_geometry(&self, state: &NodeState, offset: usize) -> Option<ResolvedRect> {
        let slot = Self::state_view(state)?;
        let affinity = slot.borrow().affinity;
        let layout = slot.borrow().cached_layout.clone()?;
        let content = self.config.borrow().content.clone();
        // The painted caret uses the same affinity the movement used, or a caret that "went down"
        // would be drawn back on the line above.
        layout.caret_rect_at(&content, offset, affinity)
    }

    fn selected_span(&self, state: &NodeState) -> Option<ContentSpan> {
        let slot = Self::state_view(state)?;
        let selection = slot.borrow().selection;
        selection
    }

    fn set_selected_span(&self, state: &mut NodeState, span: Option<ContentSpan>) {
        // Only touch the slot when it is ours: a stale slot from a different
        // leaf type belongs to that leaf and the reconciler drops it.
        if let Some(slot) = Self::state_view(state) {
            // Clamped, not trusted. The engine now hands spans back to nodes that were destroyed
            // and rebuilt under the same key, and such a node may be showing shorter or different
            // text than the one the span was taken from: an offset past the end would paint a band
            // over nothing and read past it on copy.
            let edges = self.caret_sites(state);
            let span = span.map(|span| {
                let content = &self.config.borrow().content;
                let clamp = |offset: usize| {
                    let offset = offset.min(content.len());
                    match &edges {
                        Some(edges) => snap_to_edge(edges, offset),
                        None => snap_to_boundary(content, offset),
                    }
                };
                ContentSpan::new(clamp(span.anchor), clamp(span.focus))
            });
            let mut slot = slot.borrow_mut();
            slot.selection = span;
            // Every caret move and every pointer press restarts the blink at *visible*, so the frame a
            // keystroke lands on is never one of the blank ones (§13.5).
            slot.blink.reset();
        }
    }

    fn set_caret_affinity(&self, state: &mut NodeState, affinity: CaretAffinity) {
        if let Some(slot) = Self::state_view(state) {
            let mut slot = slot.borrow_mut();
            slot.affinity = affinity;
            slot.blink.reset();
        }
    }

    fn set_content_focused(&self, state: &mut NodeState, focused: bool) {
        if let Some(slot) = Self::state_view(state) {
            let mut slot = slot.borrow_mut();
            slot.focused = focused;
            // Focusing a field shows a caret at once; blurring it stops the blink where it is, so
            // refocusing does not resume a phase from minutes ago.
            slot.blink.reset();
        }
    }

    fn content_settled(&self, state: &NodeState) -> bool {
        match Self::state_view(state) {
            Some(slot) => {
                let slot = slot.borrow();
                !slot.placement.needs_settle()
                    && !slot.props.needs_settle(self.config.borrow().color)
            }
            None => true,
        }
    }

    fn content_in_range(&self, state: &NodeState, start: usize, end: usize) -> Option<String> {
        let _ = state;
        self.config
            .borrow()
            .content
            .get(start..end)
            .map(str::to_string)
    }

    /// Key interpretation against this run's content — ported verbatim from
    /// the engine's key router. Returns `None` when the key is not content
    /// navigation or the run has no laid-out lines yet; the trailing
    /// `Option<f32>` carries the vertical goal-x memory (`Some` = keep).
    fn key_on_content(
        &self,
        state: &NodeState,
        event: &KeyEvent,
        goal_x: Option<f32>,
    ) -> Option<(ContentSpan, Option<f32>)> {
        let content = self.config.borrow().content.clone();
        if content.is_empty() {
            return None;
        }
        let layout = Self::state_view(state)?.borrow().cached_layout.clone()?;
        if layout.lines.is_empty() {
            return None;
        }
        let len = content.len();
        let edges = caret_edges(&layout, &content);
        let clamp = |o: usize| snap_to_edge(&edges, o.min(len));
        let current = Self::state_view(state)?.borrow().selection;
        let caret = current.map(|s| s.focus).unwrap_or(0).min(len);
        let anchor = current.map(|s| s.anchor).unwrap_or(caret).min(len);
        let collapsed = current.is_none_or(|s| s.is_collapsed());

        if let Some(span) = select_all_on_command(event, len) {
            return Some((span, None));
        }

        let affinity = Self::state_view(state)?.borrow().affinity;
        let (next, keep_goal) = next_span(NavInput {
            layout: &layout,
            edges: &edges,
            affinity,
            content: &content,
            caret,
            anchor,
            event,
            collapsed,
            goal_x,
        })?;
        if !keep_goal {
            return next.map(|(a, f)| {
                (
                    ContentSpan {
                        anchor: clamp(a),
                        focus: clamp(f),
                    },
                    None,
                )
            });
        }
        let (a, f) = next?;
        Some((
            ContentSpan {
                anchor: clamp(a),
                focus: clamp(f),
            },
            goal_x,
        ))
    }

    fn reconcile(&self, next: &dyn Primitive) -> Option<LeafChange> {
        let next = next.as_any().downcast_ref::<TextLeaf>()?;
        let old = self.config.borrow();
        let fresh = next.config.borrow();
        let changed = *old != *fresh;
        // An append is the one content change where every existing offset still means what it
        // meant, so the span keeps pointing at the same characters — which is what a browser
        // does when a text node grows under a live selection. Any other rewrite is a different
        // text at the same offsets: keeping the span there would highlight arbitrary characters,
        // so it is dropped, exactly as replacing a leaf's text used to drop it.
        let rewritten = !fresh.content.starts_with(old.content.as_str());
        let clear_selection = rewritten || !fresh.selectable;
        let dirty = if changed {
            DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT
        } else {
            DirtyFlags::NONE
        };
        Some(LeafChange {
            dirty,
            clear_selection,
        })
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(test)]
mod edit_tests {
    use super::{Primitive, TextLeaf};
    use crate::text::text;
    use riode_core::input::keyboard::{KeyCode, KeyEvent};
    use riode_core::input::selection::ContentSpan;
    use riode_core::input::Composition;
    use riode_core::tree::state::NodeState;
    use std::cell::Cell;
    use std::rc::Rc;

    fn leaf(content: &'static str) -> Rc<dyn Primitive> {
        let leaf = text(content).editable(true).into_leaf();
        leaf.primitive
    }

    /// A node state with the leaf's slot already created and the caret placed.
    ///
    /// The slot only exists after the first measure in a real tree; a test that wants a caret has
    /// to create it the same way, because `set_selected_span` refuses to author a slot that is not
    /// the leaf's own.
    fn state_with_span(leaf: &dyn Primitive, span: ContentSpan) -> NodeState {
        let mut state = NodeState::default();
        TextLeaf::state_slot(&mut state);
        leaf.set_selected_span(&mut state, Some(span));
        state
    }

    /// A selectable run, the shape every selection test needs: the editable helper above is the
    /// other one, and the two differ only in what the leaf may do with a key.
    fn run(content: &'static str) -> Rc<dyn Primitive> {
        text(content).selectable(true).into_leaf().primitive
    }

    /// Whether a live selection survives replacing `previous` with `next`.
    ///
    /// `clear_selection` is the whole contract: false means the caller keeps the span in the node
    /// state untouched, true means it is retired.
    fn survives(previous: &dyn Primitive, next: &dyn Primitive) -> bool {
        !previous
            .reconcile(next)
            .expect("same leaf type reconciles")
            .clear_selection
    }

    fn content_of(leaf: &dyn Primitive) -> String {
        leaf.content().unwrap_or_default()
    }

    fn press(leaf: &dyn Primitive, state: &mut NodeState, code: KeyCode) -> Option<(bool, usize)> {
        let outcome = leaf.edit_content(state, &KeyEvent::new(code))?;
        Some((outcome.changed, outcome.span.focus))
    }

    #[test]
    fn typing_inserts_at_the_caret_and_consumes_the_key() {
        let leaf = leaf("hello");
        let mut state = state_with_span(&*leaf, ContentSpan::new(5, 5));
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Char('!')),
            Some((true, 6))
        );
        assert_eq!(content_of(&*leaf), "hello!");
        // The caret stays owned by the leaf: it moved past what was typed.
        assert_eq!(leaf.selected_span(&state), Some(ContentSpan::new(6, 6)));
    }

    #[test]
    fn deleting_selection_then_typing_replaces_the_span() {
        let leaf = leaf("hello world");
        let mut state = state_with_span(&*leaf, ContentSpan::new(6, 11));
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Char('X')),
            Some((true, 7))
        );
        assert_eq!(content_of(&*leaf), "hello X");
    }

    #[test]
    fn backspace_at_offset_zero_is_consumed_but_inert() {
        let leaf = leaf("abc");
        let mut state = state_with_span(&*leaf, ContentSpan::new(0, 0));
        // `changed: false` is what keeps the router from re-measuring for a no-op.
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Backspace),
            Some((false, 0))
        );
        assert_eq!(content_of(&*leaf), "abc");
    }

    #[test]
    fn backspace_deletes_a_whole_grapheme_cluster() {
        let leaf = leaf("a🇫🇷");
        let mut state = state_with_span(&*leaf, ContentSpan::new("a🇫🇷".len(), "a🇫🇷".len()));
        // The flag emoji is one cluster: one Backspace must not leave half of it behind.
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Backspace),
            Some((true, 1))
        );
        assert_eq!(content_of(&*leaf), "a");
    }

    #[test]
    fn backspace_on_a_selection_deletes_the_selection_not_a_cluster() {
        let leaf = leaf("abcdef");
        let mut state = state_with_span(&*leaf, ContentSpan::new(4, 1));
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Backspace),
            Some((true, 1))
        );
        assert_eq!(content_of(&*leaf), "aef");
    }

    #[test]
    fn enter_breaks_the_line_and_delete_joins_it_back() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        assert_eq!(press(&*leaf, &mut state, KeyCode::Enter), Some((true, 2)));
        assert_eq!(content_of(&*leaf), "a\nb");
        // Delete joins the lines only when the caret sits at the break; a caret after it deletes
        // the following cluster instead, exactly like a browser.
        leaf.set_selected_span(&mut state, Some(ContentSpan::new(1, 1)));
        assert_eq!(press(&*leaf, &mut state, KeyCode::Delete), Some((true, 1)));
        assert_eq!(content_of(&*leaf), "ab");
    }

    #[test]
    fn readonly_runs_do_not_edit() {
        let leaf = text("readonly").into_leaf().primitive;
        let mut state = NodeState::default();
        assert!(leaf
            .edit_content(&mut state, &KeyEvent::new(KeyCode::Char('x')))
            .is_none());
        assert_eq!(content_of(&*leaf), "readonly");
    }

    #[test]
    fn navigation_keys_are_left_to_the_navigation_path() {
        let leaf = leaf("abc");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        assert!(leaf
            .edit_content(&mut state, &KeyEvent::new(KeyCode::Left))
            .is_none());
        assert_eq!(content_of(&*leaf), "abc");
    }

    fn compose(leaf: &dyn Primitive, state: &mut NodeState, event: Composition) -> (bool, usize) {
        let outcome = leaf
            .compose(state, &event)
            .expect("an editable run takes compositions");
        (outcome.changed, outcome.span.focus)
    }

    fn composition_of(state: &NodeState) -> Option<(usize, usize)> {
        TextLeaf::state_view(state).and_then(|slot| slot.borrow().composition)
    }

    #[test]
    fn a_composition_replaces_its_own_range_instead_of_appending() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        assert_eq!(
            compose(&*leaf, &mut state, Composition::Update("k".into())),
            (true, 2)
        );
        assert_eq!(content_of(&*leaf), "akb");
        assert_eq!(composition_of(&state), Some((1, 2)));
        // The next step replaces what the last one wrote, which is the whole point of the range.
        assert_eq!(
            compose(&*leaf, &mut state, Composition::Update("kyo".into())),
            (true, 4)
        );
        assert_eq!(content_of(&*leaf), "akyob");
    }

    #[test]
    fn a_commit_writes_the_text_and_ends_the_composition() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        compose(&*leaf, &mut state, Composition::Update("kyo".into()));
        assert_eq!(
            compose(&*leaf, &mut state, Composition::Commit("今日".into())),
            (true, 7)
        );
        assert_eq!(content_of(&*leaf), "a今日b");
        assert_eq!(composition_of(&state), None, "a commit retires the range");
    }

    #[test]
    fn a_cancelled_composition_discards_only_its_own_text() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        compose(&*leaf, &mut state, Composition::Update("k".into()));
        assert_eq!(compose(&*leaf, &mut state, Composition::Cancel), (true, 1));
        assert_eq!(content_of(&*leaf), "ab");
        assert_eq!(composition_of(&state), None);
    }

    #[test]
    fn cancelling_without_a_composition_keeps_the_selection() {
        let leaf = leaf("abcdef");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 4));
        // Nothing was composing, so there is nothing to discard and the selected text must survive.
        assert_eq!(compose(&*leaf, &mut state, Composition::Cancel), (false, 4));
        assert_eq!(content_of(&*leaf), "abcdef");
    }

    #[test]
    fn a_composition_starting_on_a_selection_replaces_it() {
        let leaf = leaf("hello world");
        let mut state = state_with_span(&*leaf, ContentSpan::new(6, 11));
        assert_eq!(
            compose(&*leaf, &mut state, Composition::Update("地".into())),
            (true, 9)
        );
        assert_eq!(content_of(&*leaf), "hello 地");
    }

    #[test]
    fn a_keystroke_ends_a_live_composition_so_the_next_step_cannot_replace_typed_text() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        compose(&*leaf, &mut state, Composition::Update("k".into()));
        press(&*leaf, &mut state, KeyCode::Char('x'));
        assert_eq!(composition_of(&state), None);
        compose(&*leaf, &mut state, Composition::Update("z".into()));
        assert_eq!(content_of(&*leaf), "akxzb");
    }

    #[test]
    fn leaving_the_caret_ends_the_range_but_keeps_the_text() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        compose(&*leaf, &mut state, Composition::Update("k".into()));
        leaf.end_composition(&mut state);
        assert_eq!(composition_of(&state), None);
        assert_eq!(content_of(&*leaf), "akb");
        // A composition after the blur starts at the caret instead of replacing committed text.
        compose(&*leaf, &mut state, Composition::Update("z".into()));
        assert_eq!(content_of(&*leaf), "akzb");
    }

    fn undo(leaf: &dyn Primitive, state: &mut NodeState) -> (bool, String) {
        let outcome = leaf.undo(state).expect("an editable run keeps a history");
        (outcome.changed, content_of(leaf))
    }

    #[test]
    fn a_run_of_typed_characters_undoes_as_one_edit() {
        let leaf = leaf("");
        let mut state = state_with_span(&*leaf, ContentSpan::new(0, 0));
        for c in ['a', 'b', 'c'] {
            press(&*leaf, &mut state, KeyCode::Char(c));
        }
        assert_eq!(content_of(&*leaf), "abc");
        // A word, not a keystroke: one undo takes all three back.
        assert_eq!(undo(&*leaf, &mut state), (true, String::new()));
        assert_eq!(undo(&*leaf, &mut state), (false, String::new()));
    }

    #[test]
    fn a_delete_is_its_own_step_and_redo_puts_it_back() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(2, 2));
        press(&*leaf, &mut state, KeyCode::Char('c'));
        press(&*leaf, &mut state, KeyCode::Backspace);
        assert_eq!(content_of(&*leaf), "ab");
        assert_eq!(undo(&*leaf, &mut state), (true, "abc".to_string()));
        let outcome = leaf.redo(&mut state).expect("a redoable step");
        assert!(outcome.changed);
        assert_eq!(content_of(&*leaf), "ab");
    }

    #[test]
    fn a_new_edit_drops_what_redo_walked_away_from() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(2, 2));
        press(&*leaf, &mut state, KeyCode::Char('c'));
        undo(&*leaf, &mut state);
        assert_eq!(content_of(&*leaf), "ab");
        press(&*leaf, &mut state, KeyCode::Char('z'));
        // The future is gone: redo has nothing to put back.
        let outcome = leaf.redo(&mut state).expect("a run that keeps a history");
        assert!(!outcome.changed);
        assert_eq!(content_of(&*leaf), "abz");
    }

    #[test]
    fn replacing_a_selection_is_its_own_step_even_though_it_types_a_character() {
        let leaf = leaf("");
        let mut state = state_with_span(&*leaf, ContentSpan::new(0, 0));
        for c in ['a', 'b'] {
            press(&*leaf, &mut state, KeyCode::Char(c));
        }
        leaf.set_selected_span(&mut state, Some(ContentSpan::new(0, 2)));
        press(&*leaf, &mut state, KeyCode::Char('x'));
        assert_eq!(content_of(&*leaf), "x");
        // One undo restores what the replace consumed, not the whole typing run behind it.
        assert_eq!(undo(&*leaf, &mut state), (true, "ab".to_string()));
    }

    #[test]
    fn undoing_a_paste_removes_its_whole_text_at_once() {
        let leaf = leaf("[]");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        press(&*leaf, &mut state, KeyCode::Text("pasted".into()));
        assert_eq!(content_of(&*leaf), "[pasted]");
        assert_eq!(undo(&*leaf, &mut state), (true, "[]".to_string()));
    }

    #[test]
    fn a_composition_is_one_step_and_cancelling_leaves_no_step_behind() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        compose(&*leaf, &mut state, Composition::Update("k".into()));
        compose(&*leaf, &mut state, Composition::Update("ky".into()));
        compose(&*leaf, &mut state, Composition::Commit("今日".into()));
        assert_eq!(content_of(&*leaf), "a今日b");
        assert_eq!(undo(&*leaf, &mut state), (true, "ab".to_string()));
        // Cancelling returns to the state the composition opened from, so it must not leave a step
        // that would undo to the very same text.
        compose(&*leaf, &mut state, Composition::Update("x".into()));
        compose(&*leaf, &mut state, Composition::Cancel);
        assert_eq!(undo(&*leaf, &mut state), (false, "ab".to_string()));
    }

    #[test]
    fn readonly_runs_do_not_keep_a_history() {
        let leaf = text("readonly").into_leaf().primitive;
        let mut state = NodeState::default();
        assert!(leaf.undo(&mut state).is_none());
        assert!(leaf.redo(&mut state).is_none());
    }

    fn single_line_leaf(content: &'static str) -> Rc<dyn Primitive> {
        text(content)
            .editable(true)
            .single_line(true)
            .into_leaf()
            .primitive
    }

    #[test]
    fn a_single_line_run_consumes_enter_and_stays_one_line() {
        let leaf = single_line_leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(2, 2));
        // Consumed — a field that let Enter through would turn into the page's problem — but inert.
        assert_eq!(press(&*leaf, &mut state, KeyCode::Enter), Some((false, 2)));
        assert_eq!(content_of(&*leaf), "ab");
    }

    #[test]
    fn a_single_line_run_turns_a_pasted_newline_into_a_space() {
        let leaf = single_line_leaf("");
        let mut state = state_with_span(&*leaf, ContentSpan::new(0, 0));
        press(&*leaf, &mut state, KeyCode::Text("two\nlines".into()));
        // A browser keeps the words apart rather than gluing them together.
        assert_eq!(content_of(&*leaf), "two lines");
    }

    #[test]
    fn a_multi_line_run_still_accepts_enter_and_newlines() {
        let leaf = leaf("ab");
        let mut state = state_with_span(&*leaf, ContentSpan::new(1, 1));
        press(&*leaf, &mut state, KeyCode::Enter);
        assert_eq!(content_of(&*leaf), "a\nb");
    }

    fn capped_leaf(content: &'static str, max: u32) -> Rc<dyn Primitive> {
        text(content)
            .editable(true)
            .max_chars(max)
            .into_leaf()
            .primitive
    }

    #[test]
    fn typing_stops_at_the_character_limit() {
        let leaf = capped_leaf("abc", 4);
        let mut state = state_with_span(&*leaf, ContentSpan::new(3, 3));
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Char('d')),
            Some((true, 4))
        );
        // Full: the key is consumed but changes nothing, so neither layout nor history moves.
        assert_eq!(
            press(&*leaf, &mut state, KeyCode::Char('e')),
            Some((false, 4))
        );
        assert_eq!(content_of(&*leaf), "abcd");
    }

    #[test]
    fn the_limit_counts_characters_not_bytes() {
        let leaf = capped_leaf("", 2);
        let mut state = state_with_span(&*leaf, ContentSpan::new(0, 0));
        // Three-byte characters: a byte budget would refuse the second one.
        press(&*leaf, &mut state, KeyCode::Text("今日は".into()));
        assert_eq!(content_of(&*leaf), "今日");
    }

    #[test]
    fn a_paste_is_trimmed_to_the_room_left_and_a_selection_frees_it_again() {
        let leaf = capped_leaf("abc", 5);
        let mut state = state_with_span(&*leaf, ContentSpan::new(3, 3));
        press(&*leaf, &mut state, KeyCode::Text("defgh".into()));
        assert_eq!(content_of(&*leaf), "abcde");
        // Replacing a three-character selection frees three slots, so three more characters fit.
        leaf.set_selected_span(&mut state, Some(ContentSpan::new(0, 3)));
        press(&*leaf, &mut state, KeyCode::Text("xyz12".into()));
        assert_eq!(content_of(&*leaf), "xyzde");
    }

    #[test]
    fn a_composition_obeys_the_limit_as_well() {
        let leaf = capped_leaf("ab", 4);
        let mut state = state_with_span(&*leaf, ContentSpan::new(2, 2));
        assert_eq!(
            compose(&*leaf, &mut state, Composition::Update("今日".into())),
            (true, 8)
        );
        assert_eq!(content_of(&*leaf), "ab今日");
        // Out of room: the update truncates to nothing and the run keeps what it had.
        assert_eq!(
            compose(&*leaf, &mut state, Composition::Commit("今日は".into())),
            (false, 8)
        );
        assert_eq!(content_of(&*leaf), "ab今日");
    }

    #[test]
    fn a_single_line_run_never_soft_wraps() {
        let config = crate::text::TextConfig {
            single_line: true,
            ..crate::text::TextConfig::default()
        };
        assert_eq!(
            config.effective_wrap(),
            crate::text::TextWrap::NoWrap,
            "a single-line run that reflows is not single-line"
        );
    }

    #[test]
    fn readonly_runs_do_not_compose() {
        let leaf = text("readonly").into_leaf().primitive;
        let mut state = NodeState::default();
        assert!(leaf
            .compose(&mut state, &Composition::Update("x".into()))
            .is_none());
        assert!(!leaf.editable());
        assert_eq!(content_of(&*leaf), "readonly");
    }
    #[test]
    fn a_span_past_the_end_is_clamped_on_the_way_in() {
        // Restored spans come from nodes that may have been showing different text, so the leaf
        // clamps instead of trust: a band must never reach past the content it covers.
        let leaf = run("short");
        let mut state = NodeState::default();
        TextLeaf::state_slot(&mut state);
        leaf.set_selected_span(&mut state, Some(ContentSpan::new(2, 9999)));
        let span = leaf.selected_span(&state).expect("the span was stored");
        assert_eq!(span.focus, "short".len());
        assert_eq!(span.anchor, 2);
    }

    #[test]
    fn an_append_keeps_the_selection_and_a_rewrite_drops_it() {
        let before = run("row 01 — selected");
        // Appending keeps every offset pointing at the same character: a streaming line, a log
        // tail, a counter that only grows its suffix.
        assert!(survives(&*before, &*run("row 01 — selected and growing")));
        // A rewrite is different text under the same offsets.
        assert!(!survives(&*before, &*run("row 02 — selected")));
        // Truncation is a rewrite in the direction that invalidates offsets outright.
        assert!(!survives(&*before, &*run("row 01 — sel")));
        // An unchanged run has nothing to retire.
        assert!(survives(&*before, &*run("row 01 — selected")));
    }

    #[test]
    fn a_run_that_stops_being_selectable_drops_the_selection() {
        let before = run("still selectable");
        let after = text("still selectable")
            .selectable(false)
            .into_leaf()
            .primitive;
        assert!(!survives(&*before, &*after));
    }

    #[test]
    fn edits_report_the_new_content_to_the_input_handler() {
        let seen = Rc::new(Cell::new(String::new()));
        let sink = Rc::clone(&seen);
        let leaf = text("a")
            .editable(true)
            .on_input(move |next| sink.set(next.text.clone()));
        let primitive = leaf.into_leaf().primitive;
        let mut state = state_with_span(&*primitive, ContentSpan::new(1, 1));
        press(&*primitive, &mut state, KeyCode::Char('b'));
        assert_eq!(seen.take(), "ab");
    }
}

#[cfg(test)]
#[path = "ink_tests.rs"]
mod ink_tests;
