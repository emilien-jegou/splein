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

use crate::text::config::TextConfig;
use crate::text::layout::TextLayout;
use crate::text::selection::{
    caret_at_point, caret_line_col, expand_selection, line_byte_ranges, move_grapheme,
    offset_at_visual_line, selection_rects, snap_to_boundary, word_bounds, word_edge,
};
use riode_core::foundation::{
    Constraints, Direction, IntrinsicSize, LayerPaint, Point, ResolvedRect, Size,
};
use riode_core::input::keyboard::{KeyCode, KeyEvent};
use riode_core::input::selection::{ContentSpan, SelectionGranularity};
use riode_core::scene::context::PaintContext;
use riode_core::scene::SceneCommand;
use riode_core::tree::binding::NodeBindings;
use riode_core::tree::flags::DirtyFlags;
use riode_core::tree::kind::{LeafChange, MeasureCtx, Primitive};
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
            Some(layout) => layout.total_size.width > width + 0.01,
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
    /// Desired/displayed Y record driving the subpixel-while-moving /
    /// integer-when-resting decision. See `text::settle::TextPlacement`.
    placement: crate::text::settle::TextPlacement,
}

type SharedLeafState = Rc<RefCell<TextLeafState>>;

/// The retained text leaf: a declarative [`TextConfig`] plus interior mutability
/// for the reactive content the scheduler pushes in between frames.
pub struct TextLeaf {
    config: RefCell<TextConfig>,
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
    fn state_view(state: &NodeState) -> Option<SharedLeafState> {
        state
            .leaf_state
            .as_ref()?
            .clone()
            .downcast::<RefCell<TextLeafState>>()
            .ok()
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
        if config.wrap.is_nowrap() {
            return f32::INFINITY;
        }
        if config.wrap.is_balance() {
            if for_height && available.is_finite() {
                return available.max(0.0);
            }
            return f32::INFINITY;
        }
        match style_width {
            Size::Fold => {
                // Fold never stretches a parent: intrinsic is min-content on
                // both probes, and the fold itself happens at the assigned
                // box (forced refit). Unbounded offers degrade to Fit only
                // downstream, where min(max-content, infinity) is max-content.
                rt.min_inline_width(config, resize_window).max(0.0)
            }
            Size::Fit => {
                if !available.is_finite() {
                    return f32::INFINITY;
                }
                let min = rt.min_inline_width(config, resize_window);
                let max = rt.max_inline_width(config, resize_window);
                min.max(0.0).max(max.min(available.max(0.0)))
            }
            Size::Fill => {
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
        }
    }
}

#[cfg(test)]
mod named_prop_tests {
    use super::TextLeaf;
    use crate::text::{props::text_color, text};
    use riode_core::foundation::Color;
    use riode_core::tree::binding::NodeBindings;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn reactive_text_color_updates_text_owned_config() {
        let leaf = text("named text color")
            .prop::<text_color>(|| Color::BLACK)
            .into_leaf();
        assert!(!leaf.dynamic);
        assert!(leaf.paint_dynamic);
        let bindings = NodeBindings::from_store(leaf.bindings.clone());

        assert!(leaf.primitive.update_paint_bindings(&bindings));
        let text_leaf = leaf
            .primitive
            .as_any()
            .downcast_ref::<TextLeaf>()
            .expect("text builder creates a TextLeaf");
        assert_eq!(text_leaf.config.borrow().color, Color::BLACK);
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
    let command_char = match &event.code {
        KeyCode::Char(c) => Some(*c),
        KeyCode::Text(text) => text.chars().next(),
        _ => None,
    };
    let c = command_char?;
    (c.to_ascii_lowercase() == 'a').then_some(ContentSpan {
        anchor: 0,
        focus: len,
    })
}

struct NavInput<'a> {
    layout: &'a TextLayout,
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
    let mut keep_goal = false;
    let next: Option<(usize, usize)> = match &event.code {
        KeyCode::Escape => Some((caret, caret)),
        KeyCode::Left => {
            if event.word_modifier() {
                let f = word_edge(content, caret, -1);
                Some(extend(anchor, f))
            } else if !shift && !collapsed {
                let c = anchor.min(caret);
                Some((c, c))
            } else {
                let f = move_grapheme(content, caret, -1);
                Some(extend(anchor, f))
            }
        }
        KeyCode::Right => {
            if event.word_modifier() {
                let f = word_edge(content, caret, 1);
                Some(extend(anchor, f))
            } else if !shift && !collapsed {
                let c = anchor.max(caret);
                Some((c, c))
            } else {
                let f = move_grapheme(content, caret, 1);
                Some(extend(anchor, f))
            }
        }
        KeyCode::Up | KeyCode::Down => {
            let dir = if matches!(&event.code, KeyCode::Up) {
                -1
            } else {
                1
            };
            let v = caret_line_col(layout, content, caret)?;
            let (line, x) = v;
            let gx = goal_x.unwrap_or(x);
            let target = (line as i32 + dir).clamp(0, layout.lines.len() as i32 - 1) as usize;
            let f = offset_at_visual_line(layout, content, target, gx)?;
            keep_goal = true;
            Some(extend(anchor, f))
        }
        KeyCode::Home | KeyCode::End => {
            let f = if event.word_modifier() {
                if matches!(&event.code, KeyCode::Home) {
                    0
                } else {
                    len
                }
            } else {
                let (line, _) = caret_line_col(layout, content, caret)?;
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
        | KeyCode::Tab => return Some((None, false)),
    };
    if !keep_goal {
        return Some((next, false));
    }
    Some((next, keep_goal))
}

impl Primitive for TextLeaf {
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
        let layout = config.resolve_paint_layout(
            crate::text::shared_text().as_ref(),
            slot.borrow().cached_layout.clone(),
            PaintShape {
                fit_width: style.width.is_fit(),
                resolved_width: (bounds.width - style.padding.horizontal()).max(0.0),
                resize_window: ctx.resize_window(),
            },
        );

        let pad = style.padding;
        let run_y = ctx.abs_origin_y() + pad.top;
        let adj = slot
            .borrow_mut()
            .placement
            .observe(run_y, crate::text::baseline_snap_y());
        ctx.mark_has_glyph_runs();
        ctx.and_settled(slot.borrow().placement.is_settled());
        if pad.left != 0.0 || pad.top != 0.0 {
            ctx.command(SceneCommand::PushOffset(Point::new(pad.left, pad.top)));
        }
        if adj != 0.0 {
            ctx.command(SceneCommand::PushOffset(Point::new(0.0, adj)));
        }
        Self::emit(&config, &layout, ctx, slot.borrow().selection);
        if adj != 0.0 {
            ctx.command(SceneCommand::PopOffset);
        }
        if pad.left != 0.0 || pad.top != 0.0 {
            ctx.command(SceneCommand::PopOffset);
        }
    }

    fn update_bindings(&self, bindings: &NodeBindings) -> bool {
        let mut config = self.config.borrow_mut();
        bindings.update_content(&mut config.content)
    }

    fn update_paint_bindings(&self, bindings: &NodeBindings) -> bool {
        let mut config = self.config.borrow_mut();
        bindings.update_primitive_paint(&mut *config)
    }

    fn selectable(&self) -> bool {
        self.config.borrow().selectable
    }

    fn content(&self) -> Option<String> {
        Some(self.config.borrow().content.clone())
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
        let _ = state;
        let content = self.config.borrow().content.clone();
        let expanded = expand_selection(&content, anchor, focus, granularity);
        let (s, e) = expanded.normalized();
        Some((s, e))
    }

    fn snap_offset(&self, state: &NodeState, offset: usize) -> Option<usize> {
        let _ = state;
        let content = self.config.borrow().content.clone();
        Some(snap_to_boundary(&content, offset))
    }

    fn word_span(&self, state: &NodeState, offset: usize) -> Option<(usize, usize)> {
        let _ = state;
        let content = self.config.borrow().content.clone();
        Some(word_bounds(&content, offset))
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
            slot.borrow_mut().selection = span;
        }
    }

    fn content_settled(&self, state: &NodeState) -> bool {
        match Self::state_view(state) {
            Some(slot) => !slot.borrow().placement.needs_settle(),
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
        let clamp = |o: usize| snap_to_boundary(&content, o.min(len));
        let current = Self::state_view(state)?.borrow().selection;
        let caret = current.map(|s| s.focus).unwrap_or(0).min(len);
        let anchor = current.map(|s| s.anchor).unwrap_or(caret).min(len);
        let collapsed = current.is_none_or(|s| s.is_collapsed());

        if let Some(span) = select_all_on_command(event, len) {
            return Some((span, None));
        }

        let shift = event.shift;
        let extend = |a: usize, f: usize| if shift { (a, f) } else { (f, f) };
        let (next, keep_goal) = next_span(NavInput {
            layout: &layout,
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
        let clear_selection = old.content != fresh.content || !fresh.selectable;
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

impl TextLeaf {
    /// Emits a shaped run: selection highlight bands, then glyphs.
    ///
    /// Core contributes geometry only — one `DrawSurface` stamp per
    /// overlapped line, carrying whatever material stages the caller authored
    /// on `selection_fill` (concrete fill stages live in `riode-primitives`). The
    /// bands are plain normal-blend chains: no backdrop, no overlay, so they
    /// stamp directly into the current pass behind the glyphs. Decorations
    /// and the caret remain purged.
    fn emit(
        config: &TextConfig,
        layout: &Arc<TextLayout>,
        chunk_ctx: &mut PaintContext,
        selection: Option<ContentSpan>,
    ) {
        if let (Some(sel), Some(fill)) = (selection, config.selection_fill.as_ref()) {
            // One band per line, behind the glyphs: emitted in stream order
            // before `DrawGlyphs`, each stamped directly — the engine's
            // material path composites it in place.
            let text_sel = crate::text::selection::TextSelection {
                anchor: sel.anchor,
                focus: sel.focus,
            };
            for band in selection_rects(layout, &config.content, &text_sel) {
                chunk_ctx.command(SceneCommand::DrawSurface {
                    rect: band,
                    paint: LayerPaint {
                        surface: Some(fill.clone()),
                        ..LayerPaint::default()
                    },
                });
            }
        }
        chunk_ctx.command(SceneCommand::DrawGlyphs {
            origin: Point::ZERO,
            run: Arc::clone(&layout.run),
            color: config.color,
        });
    }
}
