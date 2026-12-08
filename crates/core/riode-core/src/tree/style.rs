// Single responsibility: Immutable styling intent and layout constraints for retained nodes.

use crate::foundation::{
    Anchor, ClipAxes, Flex, LayerPaint, LayoutConfig, Margin, Padding, Position, Size, ZIndex,
};
use crate::input::{CursorIcon, HitTest};

/// Declared styling specification and layout constraints on a tree node.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeStyle {
    pub width: Size,
    pub height: Size,
    pub layout: LayoutConfig,
    pub margin: Margin,
    pub padding: Padding,
    /// How readily this box gives way when its line overflows (`0.0` holds, `1.0` is the default).
    pub shrink: f32,
    /// Share of the parent's main-axis free space. `Size::Fill` counts as `1.0`.
    pub grow: f32,
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
    pub min_height: Option<f32>,
    pub max_height: Option<f32>,
    pub position: Position,
    /// Which axes this node cuts at its own box. `clip` states both; `clip_x`/`clip_y` state one.
    pub clip: ClipAxes,
    /// Marks a clipped box as a scroll viewport: compile keeps (rather than
    /// culls) the `overscroll` band around it so content scrolled into view
    /// was already encoded, and damage applies the scroll rule. No behavior
    /// change on its own — the offset lives on the content child binding.
    pub scrollable: bool,
    /// Preload band in logical px per edge, encoded (and rasterized) beyond
    /// the viewport so steady scrolling replays retained chunks instead of
    /// re-encoding entering rows. Zero means viewport-only.
    pub overscroll: f32,
    /// Compile each child of this node as its own scene chunk.
    ///
    /// Paint order is unchanged (same z, stable order), but clean children
    /// replay instead of re-encoding when a sibling changes — so a scroll
    /// tick replays every row and re-encodes only what moved. Set by
    /// `ScrollView` on its content wrapper; userland lists can opt in for
    /// the same row-granular replay.
    pub isolate_children: bool,
    pub anchor: Option<Anchor>,
    /// The four paint chains as one value — see [`LayerPaint`].
    pub paint: LayerPaint,
    /// Stacking depth as declared: `ZIndex::AUTO` (zero) paints in document
    /// tree order; a declared level opts out into a stacking context.
    pub z_index: ZIndex,
    pub is_overlay: bool,
    /// Measured with the flow (the parent's content size counts this box)
    /// while still being placed by its anchor — `position="absolute reserve"`.
    pub reserve: bool,
    pub has_layer: bool,
    /// Whether this node and everything drawn in it are drawn at all.
    ///
    /// A *paint* fact, deliberately: the box keeps its slot, its layout and its state, and the
    /// compiler skips its subtree the same way it skips an offscreen one. That is what makes
    /// `visible=false` mean "not drawn" rather than "gone" — the axes are separate props because
    /// they are separate questions (T1.9).
    pub visible: bool,
    /// Width-to-height ratio (`width / height`). When set and exactly one axis
    /// is determined (fixed/fill/tight/percent) while the other is `Fit`, the
    /// `Fit` axis derives from the determined one instead of content.
    pub aspect_ratio: Option<f32>,
    /// Hit-test participation; retained so hit testing mirrors paint order.
    pub hit_test: HitTest,
    /// The cursor this node asks for, or `None` to inherit from its nearest ancestor that declares
    /// one (falling back to the I-beam over selectable content, then the arrow).
    ///
    /// Declared on the node rather than derived by the client: hit testing lives here, and a
    /// client-side re-implementation would drift from clipping, transforms and stacking.
    pub cursor: Option<CursorIcon>,
    /// The enter declaration the engine plays when this node mounts.
    pub enter: Option<crate::dsl::presence::ExitDeclaration>,
    /// The shared-element identity (§5.2): while this node is mounted, its
    /// absolute rect is recorded under this id, so the next holder of the id
    /// can spring from where it sat.
    pub layout_id: Option<String>,
    /// Whether a relayout of this box glides into place (`layout="none"` opts
    /// out, and is the only way to name it: the builtin needs no attribute).
    ///
    /// Read by the layout pass at the moment it overwrites the box, not by a
    /// later pass: the move is only knowable there, and a box that opts out
    /// must be told before the delta is turned into an offset.
    pub layout_motion: bool,
    /// The exit declaration presence honours when this node is removed.
    /// `None` — the default — purges the node immediately.
    pub exit: Option<crate::dsl::presence::ExitDeclaration>,
    /// The scroll-driven timeline this node declares: a motion whose playhead is
    /// the node's own travel through the viewport.
    ///
    /// Paint only — the pose rides the transform and the composite, never the slot —
    /// which is what keeps the progress it is measured by independent of the pose
    /// it draws. Read by the engine's timeline step, after layout and after the
    /// paint drain, so the pose is the last word on this node's composite.
    pub scroll_timeline: Option<crate::dsl::scroll_timeline::ScrollTimeline>,
    /// The accessibility declaration (T4.4): role, label and tab position
    /// a platform bridge reads out of the retained tree.
    pub accessibility: crate::a11y::Accessibility,
    /// The `(ORDER, NAME)` list this box's props were applied in, kept for the inspector.
    ///
    /// Provenance, not paint: nothing in a frame reads it, which is why it is `devtools`-only and
    /// empty in a release build.
    #[cfg(feature = "devtools")]
    pub props: Vec<crate::dsl::AppliedProp>,
}

impl Default for NodeStyle {
    fn default() -> Self {
        Self {
            width: Size::Fit,
            height: Size::Fit,
            layout: LayoutConfig::default(),
            margin: Margin::ZERO,
            padding: Padding::ZERO,
            shrink: 1.0, // W3C Flexbox default
            grow: 0.0,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            position: Position::Flow,
            clip: ClipAxes::NONE,
            scrollable: false,
            overscroll: 0.0,
            isolate_children: false,
            anchor: None,
            paint: LayerPaint::default(),
            z_index: ZIndex::AUTO,
            is_overlay: false,
            reserve: false,
            has_layer: false,
            visible: true,
            aspect_ratio: None,
            hit_test: HitTest::Auto,
            cursor: None,
            layout_id: None,
            layout_motion: true,
            enter: None,
            exit: None,
            scroll_timeline: None,
            accessibility: crate::a11y::Accessibility::default(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
        }
    }
}

impl NodeStyle {
    /// The five flex answers this box gives, as one value — what the allocator, the measure pass and
    /// the rect clamp each need together.
    pub fn flex(&self) -> Flex {
        Flex {
            shrink: self.shrink,
            grow: self.grow,
            min_width: self.min_width,
            max_width: self.max_width,
            min_height: self.min_height,
            max_height: self.max_height,
        }
    }
}

/// Parses the `layout-motion=` vocabulary.
///
/// Two words, and the interesting one is the default: a box glides unless it
/// says otherwise, so `"animate"` exists only to say out loud what an absent
/// attribute already means — worth having on a box inside a subtree that opted
/// out, and worth having for a reader who did not know the builtin was there.
///
/// `"none"` (and its two synonyms a gesture author is likely to reach for)
/// makes the box jump: a resize grip, a scrolled row, a scrubber mid-drag. The
/// engine cannot tell those from a reorder by geometry alone, which is why this
/// is the one thing about layout motion that must be stated.
///
/// An unknown word **panics in debug builds** and falls back to the default in
/// release, the contract every authoring grammar in a prop follows
/// (`Transition::from_str`): a typo should stop the developer, not the app.
pub fn parse_layout_motion(word: &str) -> bool {
    match word.trim().to_lowercase().as_str() {
        "none" | "jump" | "instant" => false,
        "animate" | "glide" | "flip" => true,
        other => {
            let message = format!(
                "riode: invalid layout_motion {other:?}; expected `none` or `animate`; gliding"
            );
            #[cfg(debug_assertions)]
            panic!("{message}");
            #[cfg(not(debug_assertions))]
            {
                tracing::error!("{message}");
                true
            }
        }
    }
}
