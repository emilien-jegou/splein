// Responsibility: Declarative flex container element representation and base properties.

#[cfg(feature = "devtools")]
mod applied_props;
mod clip_parts;
mod flow_overrides;
mod insets;
mod placement_overrides;

use std::cell::Cell;

use clip_parts::{ClipAxis, ClipParts};
use placement_overrides::placement_field;
pub mod handlers;
pub mod shorthands;
pub mod syntax;

pub use handlers::{Behavior, GroupHandlers};
pub use shorthands::GroupShorthands;

pub use riode_core::dsl::{flatten_segments, index_keyed_list, keyed_list, ChildSegment};

use riode_core::dsl::axis::{AxisSpec, HasAxes};
use riode_core::dsl::core_props::CoreProps;
use riode_core::dsl::placement::WorldPlacement;
use riode_core::dsl::element::{Element, IntoElement};
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::container_def::ContainerDef;
use riode_core::dsl::{apply_arms, PaintSlot, PaintArm};
use riode_core::foundation::*;
use riode_core::input::{Activation, HandlerSet, HitTest};
use riode_core::reactive::prop::{IntoLength, IntoProp, Prop};
use riode_core::tree::binding::{DynamicBindings, DynamicGroupLayout};
use riode_core::tree::pose::PoseBindings;
use std::rc::Rc;

/// A condition closure paired with the prop it selects when true.
type Conditional<T> = Vec<(Rc<dyn Fn() -> bool>, Prop<T>)>;

/// One paint entry this box owns: the arm, and whether it must ride the dynamic paint path.
///
/// The arm itself is core's ([`PaintArm`]): the same shape a component tag's call-site arm has, so
/// the precedence rule that decides which arm wins is one implementation
/// ([`apply_arms`]), whether the arm was written on the box or on the tag that wraps it.
#[derive(Clone)]
struct GroupPropEntry {
    arm: PaintArm,
    dynamic: bool,
}

fn apply_prop_entries(entries: &[GroupPropEntry], paint: &mut LayerPaint) {
    let arms = entries.iter().map(|entry| &entry.arm).collect::<Vec<_>>();
    apply_arms(&arms, paint);
}

#[derive(Clone, Default)]
pub struct GroupElement {
    pub key: Option<Key>,
    /// The six placement coordinates this box states, one gated prop each.
    ///
    /// The only item-side placement vocabulary that names *which of the box's own edges* moves, so
    /// there is no `origin` prop to pair with a point: the prop name is the origin.
    pub insets: insets::InsetProps,
    pub width: Option<Prop<Sizing>>,
    pub height: Option<Prop<Sizing>>,
    pub transform: Option<Prop<Transform>>,
    /// The camera this box projects its children with: what makes it a plane.
    ///
    /// A value or a signal — a plane whose camera is a `Signal` re-projects on the paint drain, so a
    /// pan or a zoom never re-solves a layout.
    pub camera: Option<Prop<Camera>>,
    pub shape: Option<Prop<ShapeContainer>>,
    pub underlay: Option<Prop<Chain>>,
    pub surface: Option<Prop<Chain>>,
    pub after_children: Option<Prop<Chain>>,
    pub composite: Option<Prop<Chain>>,
    /// The static flow base: direction, gap, alignment and the rest, as the style holds them.
    ///
    /// A flow field that a caller states *live* lives in [`GroupElement::flow`] instead, as one `Prop`;
    /// the two are folded together wherever the layout is read, so there is one value and not two.
    pub layout: LayoutConfig,
    /// The flow fields a caller can state live — one `Prop` per field, folded over `layout`.
    pub(crate) flow: FlowOverrides,
    /// The placement fields a caller can state live, folded over `position`/`anchor`/`aspect_ratio`.
    pub(crate) placement: placement_overrides::PlacementOverrides,
    /// A `<node>`'s world placement, in `f64` — `x=`/`y=` on that tag and on no other.
    ///
    /// On the element rather than in [`placement_overrides`] because it is not an override of a
    /// field the style already holds: nothing in `Placement` is `f64`, which is the whole reason the
    /// tag exists.
    pub world: Option<WorldPlacement>,
    /// This box's own cross-axis alignment, folded over "the container decides".
    ///
    /// `Prop<Option<Alignment>>` and not `Prop<Alignment>` because the absence *is* the default: an
    /// inert arm has to give back "no opinion", which is a different value from any of the four
    /// alignments. The layout reads `self_align.unwrap_or(container.alignment)` at each item.
    pub self_align: Option<Prop<Option<Alignment>>>,
    /// This box's own main-axis placement, folded over "the allocator decides".
    ///
    /// The twin of [`GroupElement::self_align`] on the other axis, with the same absence-is-default
    /// shape: a box that states nothing keeps the start of the share it was given.
    pub self_justify: Option<Prop<Option<Alignment>>>,
    /// The shorthand that writes *both* per-item axes at once — `self-place="center"`.
    ///
    /// One field rather than an insertion into the other two, because the two axis props must still
    /// win over it whichever order the author wrote them in: the fold below asks the axis prop first
    /// and falls back to this one, so `self-place=center self-align=end` is "end across, center
    /// along" instead of a race between two writes.
    ///
    /// One word, not the container's two: `place="end center"` works because a container distributes
    /// along an axis (`Distribution`), and a single box has nothing to distribute between, so both of
    /// its axes take the four alignments. A corner is the two axis props.
    pub self_place: Option<Prop<Option<Alignment>>>,
    /// The group this box's **rows** are shared with — `share-rows="product"` on a `<col>`.
    ///
    /// A name, not a value that moves: the group is a fact about the *siblings* that answer it, and
    /// the answer arrives from the parent's layout pass, not from an animation.
    pub share_rows: Option<String>,
    /// The group this box's **columns** are shared with — `share-cols="product"` on a `<row>`.
    pub share_cols: Option<String>,
    /// Where this box sits in its parent's tracks — `span=(2, 1)`, `at=(0, _)`.
    ///
    /// One value because the two props are one fact read at one instant: the area the box covers and
    /// the cell that area starts at. Both are *physical* (`(columns, rows)`, `(column, row)`), and
    /// neither takes an arm: a coordinate under a condition would leave the reservation the parent
    /// makes one frame stale, so the table says no `GATED` for either name.
    pub slot: Slot,
    /// The box's margin, as the parts the author wrote, in `Margin`'s own precedence — the twin of
    /// [`GroupElement::padding`], one field the `m`/`mx`/`my`/`mt`/`mb`/`ml`/`mr` parts merge into.
    pub margin: Prop<Margin>,
    /// The box's padding, as the parts the author wrote, in `Padding`'s own precedence.
    ///
    /// One field rather than seven: `p=8 px=4` is one decision (how much air inside the box) with a
    /// rule for who wins, so the parts compose into one rule and either part may be live.
    pub padding: Prop<Padding>,
    /// The arm in force, if any: `if @hovered { p=8 }` runs the ordinary setter with this set, so the
    /// conditional form of a prop is its plain form rather than a second setter that can drift.
    gate: Option<Rc<dyn Fn() -> bool>>,
    /// How many times a setter has asked for [`GroupElement::condition`] on this builder.
    ///
    /// The note that makes the one door *enforced* rather than remembered: a schema row may say a name
    /// is `GATED`, and the setter is the half that has to read the gate. A counter rather than a flag
    /// because a builder is cloned and an arm may read the gate more than once; `gated` compares it
    /// before and after its arm, so a setter that forgot is a failed assertion instead of an arm that
    /// stands while its condition is false.
    gate_reads: Rc<Cell<u32>>,
    /// Shrink and the four bounds — stored here and handed to the node as `CoreProps::flex`. The
    /// share of the free space is not here: it is part of the size (`w="fill(2)"`).
    pub flex: Flex,
    /// The four bounds a caller may state live, folded over [`GroupElement::flex`] when the def is
    /// built — the same base-plus-override shape as the flow fields.
    pub(crate) min_w: Option<Prop<f32>>,
    pub(crate) max_w: Option<Prop<f32>>,
    pub(crate) min_h: Option<Prop<f32>>,
    pub(crate) max_h: Option<Prop<f32>>,
    /// Which axes this box cuts at its own edge, as a value the style can hold.
    ///
    /// The author's statements — `clip` for both axes, `clip_x`/`clip_y` for one — are kept in
    /// [`GroupElement::clip_parts`], in write order, and folded over this base wherever the clip is read.
    pub clip: ClipAxes,
    /// The clip statements as the author wrote them, arms included: an inert arm states nothing about
    /// its axis rather than stating `false`, which is why the precedence is order rather than a rank.
    pub(crate) clip_parts: ClipParts,
    /// The cursor this group asks for, or `None` to inherit from an ancestor.
    ///
    /// A prop rather than a value: a cursor that follows what is under the pointer is the case a
    /// signal is for, and the read site evaluates it once per build.
    pub cursor: Option<Prop<riode_core::input::CursorIcon>>,
    /// The accessibility declaration (T4.4): role, label and tab position,
    /// handed to the def verbatim.
    ///
    /// The static base. The three that a caller may state live are folded over it in
    /// [`GroupElement::settled_accessibility`], the same base-plus-override shape the flow fields use.
    pub accessibility: riode_core::a11y::Accessibility,
    /// The role, live, when the caller stated one that way.
    pub(crate) live_role: Option<Prop<riode_core::a11y::Role>>,
    /// The accessible name, live.
    pub(crate) live_label: Option<Prop<String>>,
    /// The tab position, live.
    pub(crate) live_tab_index: Option<Prop<i32>>,
    pub position: Position,
    pub is_overlay: Prop<bool>,
    pub reserve: bool,
    /// Latched disabled, live: a `Prop` so a box can stop taking hits when its owner says so.
    pub disabled: Prop<bool>,
    /// Latched selection (T5.8): latches the `@selected` axis bit at
    /// reconcile; the owner owns exclusion among siblings. Live, for the same reason as `disabled`.
    pub selected: Prop<bool>,
    pub has_layer: bool,
    pub anchor: Option<Anchor>,
    pub aspect_ratio: Option<f32>,
    pub z_index: Option<Prop<i32>>,
    pub presence: Option<Prop<LayoutPresence>>,
    /// Whether this group is drawn at all, `visible={…}`. Independent of whether it holds a slot.
    pub visible: Option<Prop<bool>>,
    /// The pose offsets, as written: `x="4pt"` is points and `x="1px"` is a device pixel, resolved
    /// where the pose is read.
    pub x: Option<Prop<Length>>,
    pub y: Option<Prop<Length>>,
    conditional_x: Conditional<Length>,
    conditional_y: Conditional<Length>,
    /// The element-level word that animates gated changes: when set, a
    /// gate activating or deactivating follows the transition instead of
    /// snapping (see `crate::anim::gate`).
    transition: Option<riode_core::anim::Transition>,
    /// The exit declaration consumed by presence: how this group animates
    /// out when a presence container keeps it mounted for removal.
    exit: Option<String>,
    /// The enter declaration the engine plays on first mount.
    enter: Option<String>,
    /// The pose a scroll-driven motion starts from — `from=`, the enter's twin.
    from: Option<String>,
    /// The slice of the box's travel through the viewport that drives that motion — `timeline=`.
    timeline: Option<String>,
    /// The shared-element identity (§5.2): the id this holder records its
    /// rect under, so a later holder of the same id springs from here.
    layout_id: Option<String>,
    /// The `layout-motion=` opt-out: `None` keeps the builtin (a box whose slot
    /// moved glides), `Some(false)` makes the box jump.
    layout_motion: Option<bool>,
    pub scroll: Option<crate::scroll::ScrollAxis>,
    /// The words this box stated about the machinery its axis implies — the bar, the snap, the
    /// offsets the app holds, the opt-outs.
    ///
    /// A viewport is one tag and one node: the axis is a fact about the box and lives beside it,
    /// while these are facts about the machine, read once when the viewport assembles
    /// (`crate::scroll::view`). `None` is a box that stated no viewport word at all.
    #[cfg(feature = "scroll")]
    pub viewport: Option<crate::scroll::ViewportOptions>,
    /// The author's statement that this box does (or does not) scroll, when they made one.
    ///
    /// `None` is "nothing stated", which is not the same as `false`: a box with a scroll axis is
    /// scrollable because it *is* a viewport, and an arm that is inert has to let that implication stand
    /// rather than state its opposite. The implication itself lives in `settled_scroll`.
    pub scrollable: Option<Prop<Option<bool>>>,
    pub overscroll: Prop<f32>,
    pub isolate_children: Prop<bool>,
    pub scroll_offset_x: Option<Prop<Length>>,
    pub scroll_offset_y: Option<Prop<Length>>,
    pub element_ref: Option<ElementRef>,
    pub portal_ref: Option<riode_core::dsl::PortalRef>,
    /// The axes handle an axis-conditioned view supplied; `None` lets the
    /// element mint its own at `into_def`.
    axes: Option<riode_core::dsl::axis::Axes>,
    pub handlers: HandlerSet,
    /// The hit-test policy, live: `None` is the default policy the def states when nothing was written.
    pub hit_test: Option<Prop<HitTest>>,
    /// When this box's click fires, live: `None` is the release, which is what every box that says
    /// nothing keeps.
    pub activation: Option<Prop<Activation>>,
    pub child_segments: Vec<ChildSegment>,
    /// The context grant this box publishes to everything inside it, if any.
    provider: Option<riode_core::reactive::context::Data>,
    /// The typography this element's own text runs are built from, or `None` while it has
    /// none. `text:` attributes fill it; a raw text child spends it on one run.
    pub text: Option<crate::text::TextElement>,
    prop_entries: Vec<GroupPropEntry>,
}

pub mod col;
pub mod flow_props;
pub mod row;
pub mod text_props;
#[cfg(feature = "scroll")]
mod viewport;

pub use flow_props::GroupFlowProps;
pub(crate) use flow_overrides::FlowOverrides;

pub mod props;
pub use props::GroupProps;

pub mod a11y;

pub mod position_props;
pub use position_props::GroupPositionProps;
pub mod slot_props;
pub use slot_props::SlotProps;

pub mod marker_props;
pub use marker_props::GroupMarkerProps;

#[cfg(test)]
#[path = "marker_props_tests.rs"]
mod marker_props_tests;

#[cfg(test)]
#[path = "text_props_tests.rs"]
mod text_props_tests;

#[cfg(test)]
#[path = "position_props_tests.rs"]
mod position_props_tests;
// The literal form, spelled `g::props! { x: 100.0 }` — the macro namespace
// alongside the module namespace, both named `props`.
mod imports {
    pub use crate::__riode_flow_props as flow_props;
    pub use crate::__riode_g_props as props;
    #[cfg(feature = "scroll")]
    pub(super) use crate::scroll::{
        OnScroll, ScrollAxes, ScrollAxis, ScrollHandle, ScrollSnap, ScrollerStyle, ViewportOptions,
    };
    #[cfg(not(feature = "scroll"))]
    pub(super) use crate::scroll::ScrollAxis;
    pub(super) use crate::text;
    pub(super) use crate::text::{
        CaretTheme, LetterSpacing, LineHeight, SplitGranularity, TextAlign, TextDecoration,
        TextElement, TextOverflow, TextWrap, Variations,
    };
    pub(super) use riode_core::dsl::IntoSplice;
    #[cfg(test)]
    pub(super) use crate::g;
}
pub use imports::{flow_props, props};

mod timeline;

#[cfg(test)]
#[path = "props_tests.rs"]
mod props_tests;

#[cfg(test)]
#[path = "splice_tests.rs"]
mod splice_tests;

#[cfg(test)]
#[path = "flow_props_tests.rs"]
mod flow_props_tests;

#[cfg(test)]
#[path = "gate_tests.rs"]
mod gate_tests;

#[cfg(test)]
#[path = "a11y_props_tests.rs"]
mod a11y_props_tests;

/// The typed props value for a `<g>`: build a bundle, spread it (`{..p}`).
///
/// This bundle carries everything a content box is: sizing, spacing, placement, paint
/// hooks and interaction. It deliberately carries no child-flow prop — a `<g>` does not
/// arrange its children beyond sitting them side by side, so `gap`/`justify`/`items`/
/// `place`/`cols`/`rows`/`content`/`wrap` live in [`flow_props`] and are spread onto
/// `<col>`/`<row>`, exactly as the attributes are.
pub fn props() -> GroupProps {
    GroupProps::new()
}

/// The typed child-flow value for a `<col>`/`<row>`: build a bundle, spread it (`{..f}`).
pub fn flow_props() -> GroupFlowProps {
    GroupFlowProps::new()
}

/// The literal form of [`props`]: `g::props! { x: 100.0, opacity: 0.5 }` is
/// the builder chain spelled as pairs.
#[macro_export]
macro_rules! __riode_g_props {
    ($($name:ident : $value:expr),* $(,)?) => {
        $crate::g::props() $(.$name($value))*
    };
}

/// The literal form of [`flow_props`]: `g::flow_props! { gap: 12.0 }` is the builder chain
/// spelled as pairs. A name the flow bundle does not carry is a "no method" error here, which
/// is the same refusal the attribute form gives.
#[macro_export]
macro_rules! __riode_flow_props {
    ($($name:ident : $value:expr),* $(,)?) => {
        $crate::g::flow_props() $(.$name($value))*
    };
}

pub fn group() -> GroupElement {
    GroupElement::default()
}

pub fn build() -> GroupElement {
    group()
}

/// The states `<g>` declares, so `if @hovered`, `if @pressed`, `if @focused`
/// and `if @disabled` are valid on any group with no sibling declaration.
impl GroupElement {
    /// Supplies the axes handle this box's `if @axis` conditions read and
    /// the router writes. The element creates one itself when none is
    /// supplied; an explicit handle is what the view macro lowers an axis
    /// condition to, so the closure and the node share one mask.
    pub fn axes(mut self, handle: riode_core::dsl::axis::Axes) -> Self {
        self.axes = Some(handle);
        self
    }

    /// Publishes a context grant to everything inside this box.
    ///
    /// A viewport uses it to hand its subtree the `ScrollArea`, which is why the grant rides the box
    /// instead of a `Provider` wrapper: a wrapper node would re-parent an absolutely positioned child
    /// and a `w={Percent(1.0)}` content group would resolve against nothing.
    pub fn provider(mut self, grant: riode_core::reactive::context::Data) -> Self {
        self.provider = Some(grant);
        self
    }
}

/// The states a group declares, written down as the interface they are.
///
/// One declaration, two projections: [`GroupAxes::AXES`] is what `view!` asserts a name against,
/// and the field accessors are the typed readers (`axes.hovered()` is an `Axis<bool>`). It replaces
/// a hand-written `&[HOVERED, PRESSED, FOCUSED, DISABLED, SELECTED]`, which could — and did — drift
/// from the names the tag answers.
#[riode_core::prelude::axes]
pub struct GroupAxes {
    hovered: bool,
    pressed: bool,
    focused: bool,
    disabled: bool,
    selected: bool,
    /// The room the parent offered this box, before its own layout resolved — the one *layout* fact
    /// an axis carries, and the reason a responsive condition has a source of truth.
    ///
    /// Declared with a default because it is written by the layout pass rather than by a body or the
    /// router: before the first pass the offer is [`Available::NONE`], which is unbounded rather than
    /// zero, so `if @available.w < 640` is false until a real width exists instead of true on the
    /// frame before the first layout.
    #[axe(default = ::riode_core::foundation::Available::NONE)]
    available: ::riode_core::foundation::Available,
}

impl HasAxes for GroupElement {
    const AXES: &'static [AxisSpec] = GroupAxes::AXES;
}

/// The axes `<g>` offers, named so `view!` can assert against them without
/// knowing the element type behind the tag.
pub const AXES: &[AxisSpec] = <GroupElement as HasAxes>::AXES;

/// The type behind [`AXES`], for code that needs more than the names — a typed read of one axis.
pub type AxisGroup = GroupAxes;

impl riode_core::dsl::axis::AxesAccess for GroupElement {
    type Group = GroupAxes;
}

struct VisualProps {
    z: i32,
    dyn_z: Option<Rc<dyn Fn() -> i32>>,
    width: Option<Sizing>,
    dyn_w: Option<Rc<dyn Fn() -> Sizing>>,
    height: Option<Sizing>,
    dyn_h: Option<Rc<dyn Fn() -> Sizing>>,
    transform: Transform,
    dyn_tf: Option<Rc<dyn Fn() -> Transform>>,
    camera: Option<Camera>,
    dyn_camera: Option<Rc<dyn Fn() -> Camera>>,
    presence: LayoutPresence,
    dyn_presence: Option<Rc<dyn Fn() -> LayoutPresence>>,
    visible: bool,
    dyn_visible: Option<Rc<dyn Fn() -> bool>>,
}

struct AuxBindings {
    pose: Option<PoseBindings>,
    scroll_x: Option<Rc<dyn Fn() -> f32>>,
    scroll_y: Option<Rc<dyn Fn() -> f32>>,
    group_layout: Option<Rc<dyn Fn() -> DynamicGroupLayout>>,
}

type DynamicClosure<T> = Option<Rc<dyn Fn() -> T>>;
type ResolvedProp<T> = (Option<T>, DynamicClosure<T>);

/// A scroll offset as the binding the transform composes, from a prop that may be static.
///
/// `resolve_prop` splits a prop into its static half and its dynamic half, and layout reads the
/// static one directly. A scroll offset has no such reader: it only exists as a binding, so dropping
/// the static half because it is not a signal is how `scroll-offset-x={-pad}` used to be stated on a
/// box and move nothing at all. A fixed origin is the same translation every frame, so it becomes a
/// constant binding and the box moves; zero stays unbound, because identity is not worth a
/// subscription.
/// A scroll offset as the scheduler wants it: a binding, and nothing at all when it is zero.
///
/// Zero is "no offset" rather than "an offset of zero", so a static zero is dropped instead of costing
/// a closure per frame.
/// A distance slot as a pose asks for it: a number of points, resolved on every read.
///
/// The resolution is inside the closure rather than at bind time, so a written `px` follows the
/// surface it lands on — the box moves when the window does, without a rebuild.
fn distance_binding(slot: Option<Prop<Length>>) -> Option<Rc<dyn Fn() -> f32>> {
    match resolve_slot(slot) {
        (Some(value), None) => (!value.is_zero())
            .then(|| Rc::new(move || value.signed()) as Rc<dyn Fn() -> f32>),
        (_, dynamic) => dynamic.map(|read| Rc::new(move || read().signed()) as Rc<dyn Fn() -> f32>),
    }
}

/// The scroll offset is a distance like the pose, and asks the same question.
fn scroll_binding(slot: Option<Prop<Length>>) -> Option<Rc<dyn Fn() -> f32>> {
    distance_binding(slot)
}

/// A pose axis: the arm list is inside the slot's resolution, so `if @moved { x=… }` and a bare
/// `x=…` reach the same closure.
fn pose_binding(
    slot: Option<Prop<Length>>,
    assignments: &Conditional<Length>,
) -> Option<Rc<dyn Fn() -> f32>> {
    let (value, dynamic) = resolve_prop(slot, assignments, Length::ZERO);
    let dynamic = dynamic.map(|read| Rc::new(move || read().signed()) as Rc<dyn Fn() -> f32>);
    match (value, dynamic) {
        (Some(stated), None) => distance_binding(Some(Prop::Static(stated))),
        (_, dynamic) => dynamic,
    }
}

/// A length in points, for the one caller whose domain is a number (a transition's).
///
/// `signed`, because a transition follows an *offset*: a spring that clamped its target to zero
/// would animate every box toward the origin rather than toward where it was told to go.
fn in_points(length: Length) -> f32 {
    length.signed()
}

/// A prop slot as the layout wants it: the static value when it has one, the binding otherwise.
///
/// The arm is *inside* the slot (`arm_or` composed it in), so there is no list to walk here and no
/// separate resolution rule — the value a caller stated and the value an arm states are one prop.
fn resolve_slot<T>(slot: Option<Prop<T>>) -> ResolvedProp<T>
where
    T: Clone + 'static,
{
    match slot {
        Some(Prop::Static(value)) => (Some(value), None),
        Some(dynamic) => (None, dynamic.dynamic_closure()),
        None => (None, None),
    }
}

fn resolve_prop<T>(
    base: Option<Prop<T>>,
    assignments: &Conditional<T>,
    default: T,
) -> ResolvedProp<T>
where
    T: Clone + 'static,
{
    if !assignments.is_empty() {
        let assignments = assignments.clone();
        let dynamic: Rc<dyn Fn() -> T> = Rc::new(move || {
            assignments
                .iter()
                .rev()
                .find(|(condition, _)| condition())
                .map(|(_, value)| value.evaluate())
                .unwrap_or_else(|| {
                    base.as_ref()
                        .map(Prop::evaluate)
                        .unwrap_or_else(|| default.clone())
                })
        });
        return (None, Some(dynamic));
    }
    match base {
        Some(Prop::Static(value)) => (Some(value), None),
        Some(dynamic) => (None, dynamic.dynamic_closure()),
        None => (None, None),
    }
}

fn resolve_presence(base: Option<Prop<LayoutPresence>>) -> ResolvedProp<LayoutPresence> {
    match base {
        Some(Prop::Static(value)) => (Some(value), None),
        Some(dynamic) => (None, dynamic.dynamic_closure()),
        None => (None, None),
    }
}

struct PaintProps<'a> {
    underlay: &'a Option<Prop<Chain>>,
    shape: &'a Option<Prop<ShapeContainer>>,
    surface: &'a Option<Prop<Chain>>,
    after_children: &'a Option<Prop<Chain>>,
    composite: &'a Option<Prop<Chain>>,
}

fn static_paint(
    props: PaintProps<'_>,
    prop_entries: &[GroupPropEntry],
    has_dyn_paint: bool,
) -> LayerPaint {
    let PaintProps {
        underlay,
        shape,
        surface,
        after_children,
        composite,
    } = props;
    let mut paint = LayerPaint {
        underlay: underlay.as_ref().and_then(|p| match p {
            Prop::Static(m) => Some(m.clone()),
            _ => None,
        }),
        shape: shape.as_ref().and_then(|p| match p {
            Prop::Static(s) => Some(s.clone()),
            _ => None,
        }),
        surface: surface.as_ref().and_then(|p| match p {
            Prop::Static(m) => Some(m.clone()),
            _ => None,
        }),
        after_children: after_children.as_ref().and_then(|p| match p {
            Prop::Static(o) => Some(o.clone()),
            _ => None,
        }),
        composite: composite.as_ref().and_then(|p| match p {
            Prop::Static(e) => Some(e.clone()),
            _ => None,
        }),
        resolution: 0.0,
        boundary: Default::default(),
        mask: None,
    };
    if !has_dyn_paint {
        apply_prop_entries(prop_entries, &mut paint);
    }
    paint
}

impl GroupElement {
    /// Runs `arm` with `condition` in force: every prop it states holds only while the condition does.
    ///
    /// A conditional attribute is not a different assignment, it is the same assignment taken under a
    /// condition — which is why this takes a closure over the ordinary setters instead of a `_when`
    /// twin per prop. A slot that composes (`padding`) merges the arm as a gated part; a slot that
    /// replaces takes the arm as its base's `when`. Either way the arm's spelling is the one the
    /// attribute already has, so a prop cannot have a conditional form that disagrees with its own.
    pub fn gated(
        mut self,
        condition: impl Fn() -> bool + 'static,
        arm: impl FnOnce(Self) -> Self,
    ) -> Self {
        let previous = self.gate.replace(Rc::new(condition));
        let reads_before = self.gate_reads.get();
        let mut out = arm(self);
        let read = out.gate_reads.get() > reads_before;
        out.gate = previous;
        debug_assert!(
            read,
            "a `GATED` setter applied an arm without consulting the gate: it has to compose through \
             `arm_part`, `arm_or`, `placement_field`, `flow_field` or `ClipParts::push` (or the \
             `x`/`y` lists), otherwise its condition is dropped in silence"
        );
        out
    }

    /// The condition in force, and the note that a setter composed its arm.
    ///
    /// Every arm path asks this rather than the field, so `gated` can tell a setter that honours its
    /// condition from one that wrote its value unconditionally.
    pub(crate) fn condition(&self) -> Option<Rc<dyn Fn() -> bool>> {
        self.gate.as_ref().map(|gate| {
            self.gate_reads.set(self.gate_reads.get() + 1);
            Rc::clone(gate)
        })
    }

    /// One part of a merged slot: the part itself, or the arm's `identity` when its condition is false.
    ///
    /// The identity is what makes an inactive arm silent instead of destructive: merging
    /// `Padding::ZERO` states nothing about any side, so `if @hovered { p=8 }` leaves the padding the
    /// box already had.
    fn arm_part<T: Clone + 'static>(&self, part: Prop<T>, identity: T) -> Prop<T> {
        let Some(condition) = self.condition() else {
            return part;
        };
        Prop::dynamic(move || {
            if condition() {
                part.evaluate()
            } else {
                identity.clone()
            }
        })
    }

    /// A value this slot *takes*, as an arm when one is in force.
    ///
    /// The replacing twin of [`GroupElement::arm_part`]: a slot with one value (`overscroll`,
    /// `is_overlay`) has no merge to fall back on, so an arm is the base's `when` — the base while the
    /// condition is false, and the type's own default when nothing stated a base at all. The two
    /// helpers are the whole of conditional layout writes: parts merge, values compose.
    fn arm_or<T: Clone + 'static>(
        &self,
        base: Option<Prop<T>>,
        fallback: T,
        value: impl IntoProp<T>,
    ) -> Prop<T> {
        let value = value.into_prop();
        let Some(condition) = self.condition() else {
            return value;
        };
        base.unwrap_or(Prop::Static(fallback))
            .when(move || condition(), value)
    }

    /// Merges one part of the box's margin: `m=8 mx=4` is one field written in parts.
    pub(crate) fn merge_margin(mut self, part: Prop<Margin>) -> Self {
        let part = self.arm_part(part, Margin::ZERO);
        self.margin = Prop::combine(self.margin, part, Margin::merged);
        self
    }

    /// Merges one part of the box's padding: `p=8 px=4` is one field written in parts.
    ///
    /// The parts merge by precedence — `Padding`'s own rule, the more specific declaration wins and an
    /// equal one wins by write order — so a live part composes with the parts around it rather than
    /// replacing them, whether it came from `p={space}` or from an arm.
    pub(crate) fn merge_padding(mut self, part: Prop<Padding>) -> Self {
        let part = self.arm_part(part, Padding::ZERO);
        self.padding = Prop::combine(self.padding, part, Padding::merged);
        self
    }


    pub fn key<K: Into<Key>>(mut self, k: K) -> Self {
        self.key = Some(k.into());
        self
    }
    pub fn w<P: IntoProp<Sizing>>(mut self, p: P) -> Self {
        let base = std::mem::take(&mut self.width);
        self.width = Some(self.arm_or(base, Sizing::of(Size::Auto), p));
        self
    }
    pub fn h<P: IntoProp<Sizing>>(mut self, p: P) -> Self {
        let base = std::mem::take(&mut self.height);
        self.height = Some(self.arm_or(base, Sizing::of(Size::Auto), p));
        self
    }
    pub fn transform<P: IntoProp<Transform>>(mut self, t: P) -> Self {
        let base = std::mem::take(&mut self.transform);
        self.transform = Some(self.arm_or(base, Transform::IDENTITY, t));
        self
    }
    /// Projects this box's children through `camera` — the box is a plane.
    ///
    /// The matrix is not stated here: it depends on the box, so the engine resolves it where the box
    /// is known (`LayoutNode::effective_transform`). A plane stated with `Camera::IDENTITY` places its
    /// children exactly where ordinary layout would, which is what makes a static plane readable.
    pub fn camera<P: IntoProp<Camera>>(mut self, camera: P) -> Self {
        self.camera = Some(camera.into_prop());
        self
    }
    pub fn shape<P: IntoProp<ShapeContainer>>(mut self, s: P) -> Self {
        self.shape = Some(s.into_prop());
        self
    }
    /// The paint layer below this box's own surface.
    ///
    /// Builder-only: the DSL door for this layer is `shadow=`, which is a stage in it with a name.
    /// The four layer setters (`underlay`, `surface`, `after_children`, `composite`) exist for code
    /// that builds an element by hand — a framework crate, a `view!` result chained afterwards —
    /// because the reviewer's rule is one door per slot, and a raw chain written as an attribute is
    /// a second door to a slot that already has a name (`clunky.md`, 2026-12-16).
    pub fn underlay<P: IntoProp<Chain>>(mut self, m: P) -> Self {
        self.underlay = Some(m.into_prop());
        self
    }
    pub fn surface<P: IntoProp<Chain>>(mut self, m: P) -> Self {
        self.surface = Some(m.into_prop());
        self
    }
    /// The paint layer above this box's children (`stroke=`, `outline=` land here).
    pub fn after_children<P: IntoProp<Chain>>(mut self, o: P) -> Self {
        self.after_children = Some(o.into_prop());
        self
    }
    /// The layer that composites the finished subtree (`opacity=`, `blend=`, `blur=` land here).
    pub fn composite<P: IntoProp<Chain>>(mut self, e: P) -> Self {
        self.composite = Some(e.into_prop());
        self
    }
    /// Adds a typed named property to this group.
    ///
    /// Properties are applied in `(ORDER, NAME)` order, independently of the
    /// order of calls in the view source. The marker type is resolved by Rust,
    /// so the macro does not need a registry of imported props.
    pub fn prop<P: PaintSlot>(self, args: impl IntoProp<P::Args>) -> Self {
        self.prop_with::<P>(args.into_prop())
    }

    /// Adds a reactive named property. The argument producer is evaluated
    /// under the group's paint subscriber when the runtime refreshes paint.
    pub fn prop_dynamic<P: PaintSlot>(self, args: Prop<P::Args>) -> Self {
        self.prop_with::<P>(args)
    }

    /// Adds a named prop whose assignment is active while `condition` holds.
    /// Later active assignments to the same prop replace earlier ones.
    pub fn prop_when<P: PaintSlot>(
        self,
        condition: impl Fn() -> bool + 'static,
        args: impl IntoProp<P::Args>,
    ) -> Self {
        self.prop_with_condition::<P>(args.into_prop(), Some(Rc::new(condition)))
    }

    fn prop_with<P: PaintSlot>(self, args: Prop<P::Args>) -> Self {
        self.prop_with_condition::<P>(args, None)
    }

    fn prop_with_condition<P: PaintSlot>(
        mut self,
        args: Prop<P::Args>,
        active: Option<Rc<dyn Fn() -> bool>>,
    ) -> Self {
        let value = match args {
            Prop::Static(args) => Prop::Static(P::build(args)),
            Prop::Dynamic(f) => Prop::Dynamic(Rc::new(move || P::build(f()))),
            Prop::Context(context) => Prop::Context(context.map(P::build)),
        };
        // A conditional entry re-evaluates even when its value is static:
        // the CONDITION is the dynamic half (an axis bit flipping, a signal
        // the entry's own closure polls), so the entry must ride the
        // dynamic paint path or its first evaluation freezes forever.
        let dynamic = value.is_dynamic() || active.is_some();
        self.prop_entries.push(GroupPropEntry {
            arm: PaintArm {
                order: P::ORDER,
                name: P::NAME,
                exclusive: P::EXCLUSIVE,
                // An entry with no condition is always in force: the arm's own "on" is the constant.
                active: active.unwrap_or_else(|| Rc::new(|| true)),
                apply: Rc::new(move |paint| P::apply(value.evaluate(), paint)),
            },
            dynamic,
        });
        self
    }
    /// Clips both axes when `on`, and neither when not — one name per flag, the same
    /// `on` its neighbours (`clip_x`, `clip_y`, `disabled`, `selected`) take, and a live one.
    pub fn clip(mut self, on: impl IntoProp<bool>) -> Self {
        self.clip_parts.push(ClipAxis::Both, &self.condition(), on);
        self
    }
    /// Cuts horizontally only: content may still paint above and below the box.
    ///
    /// The pair is separate on purpose — a horizontally scrolling strip that wants its drop shadow
    /// to escape vertically is the case that a single `clip` cannot express.
    pub fn clip_x(mut self, on: impl IntoProp<bool>) -> Self {
        self.clip_parts.push(ClipAxis::X, &self.condition(), on);
        self
    }
    /// Cuts vertically only.
    pub fn clip_y(mut self, on: impl IntoProp<bool>) -> Self {
        self.clip_parts.push(ClipAxis::Y, &self.condition(), on);
        self
    }
    /// Asks for a cursor while the pointer is over this group.
    pub fn cursor(mut self, cursor: impl IntoProp<riode_core::input::CursorIcon>) -> Self {
        self.cursor = Some(cursor.into_prop());
        self
    }
    /// The horizontal tracks: a count (`cols=3`), an explicit list
    /// (`cols="200pt | fill | 120pt"`), or a count derived from the width
    /// (`cols="repeat(auto, clamp(180pt, fill, 320pt))"`).
    ///
    /// The count recomputes from the content box every layout pass — the container sizes itself, so
    /// a `fill` parent of unknown width works and a resize reflows (T4.3). On a `<col>` this is the
    /// cross-axis list, which the band path does not allocate yet.
    ///
    /// The list is a flow field, so `if @wide { cols=2 }` is this setter under a gate: an inert arm
    /// gives the stated list back, and a container that never stated one goes back to having none.
    pub fn cols(mut self, c: impl IntoProp<TrackList>) -> Self {
        let base = self.layout.cols.clone();
        let current = self.flow.cols.take();
        self.flow.cols = flow_overrides::flow_field(&self.condition(), current, base, c.into_prop().map(Some));
        self
    }

    /// The vertical tracks, on the same vocabulary as [`cols`](Self::cols) — `rows=3` partitions a
    /// `<col>` into bands of three, and on a `<row>` it states the cross-axis tracks.
    pub fn rows(mut self, r: impl IntoProp<TrackList>) -> Self {
        let base = self.layout.rows.clone();
        let current = self.flow.rows.take();
        self.flow.rows = flow_overrides::flow_field(&self.condition(), current, base, r.into_prop().map(Some));
        self
    }

    /// The size of every horizontal track past the stated list — `auto-cols=`.
    ///
    /// One track value, not a list: the tracks it sizes are the ones nobody listed, which are
    /// however many the children make. `fit` (the default when nothing is written) is content-sized,
    /// a length is that length, and a weighted value divides what the stated tracks left over.
    pub fn auto_cols(mut self, t: impl IntoProp<Track>) -> Self {
        let base = self.layout.auto_cols.clone();
        let current = self.flow.auto_cols.take();
        self.flow.auto_cols = flow_overrides::flow_field(&self.condition(), current, base, t.into_prop().map(Some));
        self
    }

    /// The size of every vertical track past the stated list — `auto-rows=`, on
    /// [`auto_cols`](Self::auto_cols)'s vocabulary.
    pub fn auto_rows(mut self, t: impl IntoProp<Track>) -> Self {
        let base = self.layout.auto_rows.clone();
        let current = self.flow.auto_rows.take();
        self.flow.auto_rows = flow_overrides::flow_field(&self.condition(), current, base, t.into_prop().map(Some));
        self
    }

    /// How the wrapped line bands distribute along the cross axis when the
    /// container is taller than their stack — CSS `align-content` (T3.6).
    ///
    /// Written over `justify`'s value, never merged with it: one distributes the tracks along the
    /// cross axis, the other the items along the main axis.
    pub fn content(mut self, d: impl IntoProp<Distribution>) -> Self {
        let base = self.layout.content;
        let current = self.flow.content.take();
        self.flow.content = flow_overrides::flow_field(&self.condition(), current, base, d.into_prop().map(Some));
        self
    }

    /// Latched disabled (T3.4): the engine blocks hits at this box and
    /// refuses it focus; `@disabled` styles the dim.
    pub fn disabled(mut self, on: impl IntoProp<bool>) -> Self {
        let base = std::mem::take(&mut self.disabled);
        self.disabled = self.arm_or(Some(base), false, on);
        self
    }

    /// Latched selection (T5.8): latches the `@selected` axis bit so
    /// `if @selected` arms resolve. Exclusion among siblings is the
    /// owner's job — set `selected=false` on the previous choice.
    pub fn selected(mut self, on: impl IntoProp<bool>) -> Self {
        let base = std::mem::take(&mut self.selected);
        self.selected = self.arm_or(Some(base), false, on);
        self
    }

    /// The declaration the def carries: what the author declared, plus the interaction state this box
    /// already holds.
    ///
    /// `disabled` and `selected` are latched on the element itself — they block hits, refuse focus and
    /// latch the axis bits — so the record is folded from them here rather than trusted to a second
    /// declaration. A control announced as available while refusing clicks is the failure this
    /// prevents, and it is unconditional: the box cannot be one thing to the pointer and another to a
    /// screen reader.
    ///
    /// Selection is one-way on purpose. A selected box says `selected`; an unselected one says nothing
    /// unless it declared its own state, because `selected: Some(false)` on every box would announce
    /// "not selected" for buttons, images and containers that have no such state at all. Whether a
    /// group is one-of-many is the owner's knowledge, not the box's.
    /// The bounds as a `Flex`, with the live ones evaluated over the static base.
    ///
    /// `w="clamp(280, fill, 600)"` and `w="fill" min-w={floor}` reach the same two fields; this is the
    /// one place the live half is read, so a bound cannot be live in one path and frozen in another.
    fn settled_flex(&self) -> Flex {
        let mut flex = self.flex;
        if let Some(min) = &self.min_w {
            flex.min_width = Some(min.evaluate());
        }
        if let Some(max) = &self.max_w {
            flex.max_width = Some(max.evaluate());
        }
        if let Some(min) = &self.min_h {
            flex.min_height = Some(min.evaluate());
        }
        if let Some(max) = &self.max_h {
            flex.max_height = Some(max.evaluate());
        }
        flex
    }

    fn settled_accessibility(&self) -> riode_core::a11y::Accessibility {
        let mut a11y = self.accessibility.clone();
        if let Some(role) = &self.live_role {
            a11y.role = Some(role.evaluate());
        }
        if let Some(label) = &self.live_label {
            a11y.label = Some(label.evaluate());
        }
        if let Some(index) = &self.live_tab_index {
            a11y.tab_index = Some(index.evaluate());
        }
        a11y.state.disabled |= self.disabled.evaluate();
        if self.selected.evaluate() {
            a11y.state.selected = Some(true);
        }
        a11y
    }

    pub fn is_overlay(mut self, on: impl IntoProp<bool>) -> Self {
        let base = std::mem::take(&mut self.is_overlay);
        self.is_overlay = self.arm_or(Some(base), false, on);
        self
    }
    /// Measured with the flow while placed by its anchor: the parent's content
    /// size counts this box, but no sibling flows around it.
    pub fn reserve(mut self, on: bool) -> Self {
        self.reserve = on;
        self
    }
    /// The paint layer, by name: `layer="overlay"` raises this box above its
    /// siblings — the same fact `is_overlay` states, under a name that says
    /// what it does (T2.3). Anything but `overlay` is the base layer.
    pub fn layer(self, l: impl Into<String>) -> Self {
        self.is_overlay(l.into().trim() == "overlay")
    }
    /// What this box is measured against: `flow` (the default) is laid out by
    /// its parent; `absolute` is placed by its `anchor` and excluded from the
    /// flow (T5.4). The prop-boundary word — `absolute` stays as its alias.
    pub fn position(mut self, p: impl IntoProp<Position>) -> Self {
        let base = self.position;
        let current = self.placement.position.take();
        self.placement.position = placement_field(&self.condition(), current, base, p);
        self
    }
    /// Whether this box takes part in the flow — `display="none"` contributes
    /// no footprint. The prop-boundary word for the flow question;
    /// `layout_presence` stays as its alias (T5.4).
    pub fn display<P: IntoProp<Display>>(mut self, d: P) -> Self {
        self.presence = Some(d.into_prop().map(LayoutPresence::from));
        self
    }
    /// The `absolute` word as a value: it *is* the position, so an arm over it is an arm over
    /// [`position`](Self::position) and the two cannot drift.
    ///
    /// A binding, not a flag: `absolute={sig}` and `if @open { absolute }` are one write, exactly as
    /// they are on a component tag where the mode composes an arm.
    /// `x=` on a `<node>`: the box's left edge in **world** units, `f64`.
    ///
    /// Not [`GroupElement::x`], which is pose — a translation inside the box's own layout slot. The
    /// two answer different questions, and the units are what keep them apart: a world coordinate
    /// does not fit the `f32` a pose is measured in, and a pose is not an answer to "where in the
    /// document". A plain `f64` rather than an `IntoProp<f64>`, deliberately: a live world placement
    /// needs the drain to re-place the box, which is not built, and a signature that said `IntoProp`
    /// would accept a signal and drop it.
    ///
    /// The pair exists because `<node>` is a `<g>` in every other respect: the tag rewrites its `x`
    /// and `y` to these two setters, so everything else it accepts, it accepts from the container.
    pub fn world_x(mut self, x: f64) -> Self {
        let at = self.world.unwrap_or_default().at;
        self.world = Some(WorldPlacement {
            at: WorldPoint::new(x, at.y),
        });
        self
    }

    /// The `y` twin of [`GroupElement::world_x`].
    pub fn world_y(mut self, y: f64) -> Self {
        let at = self.world.unwrap_or_default().at;
        self.world = Some(WorldPlacement {
            at: WorldPoint::new(at.x, y),
        });
        self
    }

    pub fn absolute(self, on: impl IntoProp<bool>) -> Self {
        self.position(
            on.into_prop()
                .map(|on| if on { Position::Absolute } else { Position::Flow }),
        )
    }
    pub fn anchor(mut self, a: impl IntoProp<Anchor>) -> Self {
        let base = self.anchor;
        let current = self.placement.anchor.take();
        let stated = a.into_prop().map(Some);
        // The anchor rides the prop, not the static field: `PlacementOverrides::resolve` is what turns
        // an anchor into `absolute`, so an arm and a plain write agree about it.
        self.placement.anchor = placement_field(&self.condition(), current, base, stated);
        self
    }
    pub fn aspect_ratio(mut self, ratio: impl IntoProp<Option<f32>>) -> Self {
        let base = self.aspect_ratio;
        let current = self.placement.aspect_ratio.take();
        self.placement.aspect_ratio = placement_field(&self.condition(), current, base, ratio);
        self
    }
    pub fn z<P: IntoProp<i32>>(mut self, z: P) -> Self {
        let base = std::mem::take(&mut self.z_index);
        self.z_index = Some(self.arm_or(base, 0, z));
        self
    }
    pub fn scroll_offset_x<P: IntoLength>(mut self, p: P) -> Self {
        let base = std::mem::take(&mut self.scroll_offset_x);
        self.scroll_offset_x = Some(self.arm_or(base, Length::ZERO, p.into_length()));
        self
    }
    pub fn scroll_offset_y<P: IntoLength>(mut self, p: P) -> Self {
        let base = std::mem::take(&mut self.scroll_offset_y);
        self.scroll_offset_y = Some(self.arm_or(base, Length::ZERO, p.into_length()));
        self
    }
    pub fn scroll(mut self, axis: crate::scroll::ScrollAxis) -> Self {
        self.scroll = Some(axis);
        self
    }
    /// The `<scroll>` tag's one required word: which way this viewport scrolls.
    ///
    /// The same field `scroll` writes — `finalize_scroll` turns it into `clip`, the scrollable
    /// flag, the rubber band and the content's main axis — under the name the tag states.
    pub fn axis(mut self, axis: crate::scroll::ScrollAxis) -> Self {
        self.scroll = Some(axis);
        self
    }
    /// Marks this box as a scroll viewport, or an arm that does.
    ///
    /// The box *implies* two things when it is one — it clips, and it gets a rubber band to spend — and
    /// both are folded where the layout is read rather than written here, so a plain `scrollable` and an
    /// arm cannot disagree about what being one means.
    pub fn scrollable(mut self, on: impl IntoProp<bool>) -> Self {
        let on = on.into_prop();
        let stated = match self.condition() {
            // No arm: being a viewport is the value the caller stated, live or not.
            None => on.map(Some),
            Some(condition) => {
                Prop::dynamic(move || condition().then(|| on.evaluate()))
            }
        };
        self.scrollable = Some(stated);
        self
    }
    pub fn overscroll(mut self, px: impl IntoProp<f32>) -> Self {
        let px = px.into_prop().map(|px| px.max(0.0));
        let base = std::mem::take(&mut self.overscroll);
        self.overscroll = self.arm_or(Some(base), 0.0, px);
        self
    }
    pub fn isolate_children(mut self, on: impl IntoProp<bool>) -> Self {
        let base = std::mem::take(&mut self.isolate_children);
        self.isolate_children = self.arm_or(Some(base), false, on);
        self
    }
    /// The horizontal pose, or an arm that states it while a condition holds.
    ///
    /// An arm lands in the *gate list* rather than replacing the pose, and that is the one place in the
    /// tree where the list is the storage: a `transition=` animates each gate separately on its way in
    /// and out, so the arms have to stay distinguishable. Later active assignments win; when none are
    /// active, the ordinary pose (or zero) is retained.
    pub fn x<P: IntoLength>(mut self, v: P) -> Self {
        match self.condition() {
            None => self.x = Some(v.into_length()),
            Some(condition) => self.conditional_x.push((condition, v.into_length())),
        }
        self
    }
    /// The `y` twin of [`GroupElement::x`].
    pub fn y<P: IntoLength>(mut self, v: P) -> Self {
        match self.condition() {
            None => self.y = Some(v.into_length()),
            Some(condition) => self.conditional_y.push((condition, v.into_length())),
        }
        self
    }
    /// Sets how gated changes animate.
    ///
    /// As an attribute the value is the transition grammar, parsed while
    /// compiling: `transition="spring:snappy"`, `"ease-out 300ms"`. A
    /// misspelling never reaches this setter. As a call it takes the value
    /// itself — `b.transition(Transition::snappy())` — and a `&str` still
    /// works for a spelling that only exists at run time, through
    /// `Transition::from_str`, which is the degrading path.
    pub fn transition(mut self, t: impl Into<riode_core::anim::Transition>) -> Self {
        self.transition = Some(t.into());
        self
    }
    /// Declares how this group animates out when removed under a presence
    /// container — the exit grammar (`exit="opacity 0 y -20"`). The
    /// transition is the element's `transition=` (or ease-out 200 ms). A
    /// group with no `exit` leaves immediately.
    pub fn exit(mut self, s: impl Into<String>) -> Self {
        self.exit = Some(s.into());
        self
    }
    /// Names this holder a shared element (§5.2): its rect is recorded under
    /// `id` while mounted, and the next holder of the same id springs from
    /// where it sat. Combine with
    /// [`FlipHandle::shared_from`](riode_core::dsl::FlipHandle::shared_from) on the mounting
    /// side.
    pub fn layout_id(mut self, id: impl Into<String>) -> Self {
        self.layout_id = Some(id.into());
        self
    }
    /// Whether a relayout of this box glides into place — declared here, inherited below.
    ///
    /// `layout-motion="animate"` on a container says *this arrangement animates*: a box in it whose
    /// slot moved is drawn where it was and springs home, and every descendant inherits the answer,
    /// so a card does not have to know whether its list wanted motion. `"none"` breaks one box out
    /// of such a subtree — a resize grip, a scrolled row, a scrubber mid-drag — and is stated
    /// because geometry cannot tell those from a reorder.
    ///
    /// Nothing is declared and nothing is inherited, nothing glides: a layout pass measuring a box
    /// is a measurement before it is a motion.
    ///
    /// Debug builds panic on an unknown word; release falls back to the inherited answer, the same
    /// contract every other grammar in a prop follows.
    pub fn layout_motion(mut self, mode: impl Into<String>) -> Self {
        self.layout_motion = Some(riode_core::tree::style::parse_layout_motion(&mode.into()));
        self
    }
    /// How this group animates IN on first mount — the enter grammar
    /// (`enter="opacity 0 scale 0.9"`), the inverse of the exit: the axes glide
    /// from the declared values to where the element sits. Timing words:
    /// `ease <secs> <in|out|inout|linear?>` overrides this phase's
    /// transition; `stagger <secs>` delays each child by index × secs.
    pub fn enter(mut self, s: impl Into<String>) -> Self {
        self.enter = Some(s.into());
        self
    }
    /// The pose a scroll-driven motion starts from — the phase grammar, read the other way
    /// round: `enter="opacity 0"` glides *from* that pose over a clock, and
    /// `from="opacity 0" timeline="view entry"` glides from it over the reader's scroll. Takes the
    /// same four axes (`opacity`, `x`, `y`, `scale`); its timing words are refused, because a
    /// scrub has no clock to time.
    ///
    /// Only meaningful with [`Group::timeline`], which says which slice of the crossing drives it.
    pub fn from(mut self, s: impl Into<String>) -> Self {
        self.from = Some(s.into());
        self
    }
    /// Which slice of the box's travel through the viewport drives the motion `from=` starts —
    /// `timeline="view entry 0% cover 40%"`.
    ///
    /// The words are the CSS view-timeline phases: `cover` (the whole crossing), `entry` (until
    /// fully inside), `contain` (while fully inside) and `exit` (on the way out), each optionally
    /// followed by the percentage into it. The band is clamped at both ends, so the pose before it
    /// is the declared one and the pose after it is the box's own.
    pub fn timeline(mut self, s: impl Into<String>) -> Self {
        self.timeline = Some(s.into());
        self
    }
    /// How the children partition when the main axis runs out: `auto` starts a new line, `none`
    /// (the default) keeps one line and lets it overflow.
    ///
    /// This is the *alternative* to a main-axis track list, not a companion: `wrap` cuts a line by
    /// measured size, `cols`/`rows` cut it by stated count, so the `view!` macro refuses a tag that
    /// states both. A track list needs no `wrap` — a full track line already continues onto the next
    /// line. The cross axis is untouched, so `wrap="auto"` sits beside cross-axis tracks.
    /// Where the next item goes once the tracks are known — `pack="masonry"`.
    ///
    /// Placement, not sizing: the lanes are the resolved main-axis tracks either way. `masonry` drops
    /// each item into the lane that is currently shortest, which is what makes a gallery of
    /// unequal-height cards interlock instead of leaving holes; `sequential` — the default — fills the
    /// cells in order.
    /// An arrangement this box's **children** follow, instead of the flow: a rule the app supplies.
    ///
    /// ```ignore
    /// <g w=320 h=320 arrange={Circle { radius: 120.0 }}>{{items}}</g>
    /// ```
    ///
    /// The rule is called with its children's measured sizes and answers one rect each
    /// ([`Arranger`]), so a radial menu, a tree or a canvas is a
    /// layout rather than one leaf drawing everything itself. Stating it **replaces** the flow
    /// vocabulary on this box — `gap`, `justify`, `items`, `cols`, `rows`, `auto-*` and `pack` have no
    /// rule to state — while sizing, padding, `clip`, scrolling and every paint prop still apply.
    ///
    /// Compared by identity: a different rule is a different arrangement, so a box whose rule changed
    /// re-lays-out. That is also why this is a plain value and not a `Prop` — there is nothing for a
    /// frame to re-read.
    pub fn arrange(mut self, rule: impl Into<ArrangerRef>) -> Self {
        self.layout.arranger = Some(rule.into());
        self
    }

    pub fn pack(mut self, p: impl IntoProp<Pack>) -> Self {
        let base = self.layout.pack;
        let current = self.flow.pack.take();
        self.flow.pack = flow_overrides::flow_field(&self.condition(), current, base, p);
        self
    }

    pub fn wrap(mut self, w: impl IntoProp<Wrap>) -> Self {
        let base = self.layout.wrap;
        let current = self.flow.wrap.take();
        self.flow.wrap = flow_overrides::flow_field(&self.condition(), current, base, w);
        self
    }
    /// This box's own cross-axis alignment: `self-align="end"` overrides the container's `items=`
    /// for this item, and an inert arm gives the container its say back.
    ///
    /// Sizing still wins. A box that already fills the band has nothing left to align against, so
    /// `self-align` moves a box that is *smaller* than the space it was given — which is the rule
    /// CSS's `align-self` follows and the reason a `h="fill"` item looks like it ignores its own
    /// `self-align`.
    pub fn self_align(mut self, a: impl IntoProp<Alignment>) -> Self {
        self.self_align = per_item_axis(self.self_align.take(), &self.condition(), a);
        self
    }

    /// This box's own main-axis placement: `self-justify="end"` sends one box to the end of the
    /// share the allocator gave it, and its siblings do not move.
    ///
    /// What that share is, the container decides — the whole line in a plain flow, one cell in a
    /// grid, one lane in masonry. Sizing still wins: a `fill` box already owns every pixel it was
    /// offered, so it has nothing left to move through.
    pub fn self_justify(mut self, a: impl IntoProp<Alignment>) -> Self {
        self.self_justify = per_item_axis(self.self_justify.take(), &self.condition(), a);
        self
    }

    /// Shares this box's rows with every sibling naming the same group — the equal-buttons case.
    ///
    /// Each row of the box becomes as tall as the tallest row of the group, so a card whose title
    /// wraps to three lines still puts its button where its neighbours' buttons are. The extents are
    /// resolved by the *parent*, because the group is a fact no member can see, and handed back as
    /// if this box had written `rows="40pt | 60pt | 24pt"` — so `items` still aligns inside a row and
    /// `content` still distributes the stack.
    ///
    /// Physical, like everything else here: a `<col>` stacks rows and states `share-rows`, a `<row>`
    /// stacks columns and states `share-cols`. Stating the axis the box does not stack on is reported
    /// and ignored, and so is naming a group beside a stated `rows=` — an author who wrote the
    /// extents has already answered the question for that box.
    pub fn share_rows(mut self, group: impl Into<String>) -> Self {
        self.share_rows = Some(group.into());
        self
    }

    /// The transposed spelling of [`GroupElement::share_rows`], for a `<row>`.
    pub fn share_cols(mut self, group: impl Into<String>) -> Self {
        self.share_cols = Some(group.into());
        self
    }

    /// Both per-item axes in one word — `self-place="center"`.
    ///
    /// One word rather than the container's two: a box distributes nothing between, so its main axis
    /// takes the four alignments too. For a corner, write `self-align` and `self-justify`.
    ///
    /// The shorthand writes two *defaults*, not two values: an axis prop written alongside it still
    /// wins on its own axis, so `self-place=center self-align=end` is "center along, end across"
    /// whatever order the two appear in. A corner is the two axis props, because the main axis here
    /// is an alignment and not a distribution.
    pub fn self_place(mut self, a: impl IntoProp<Alignment>) -> Self {
        self.self_place = per_item_axis(self.self_place.take(), &self.condition(), a);
        self
    }
    /// How many of its parent's tracks this box covers, physically — `span=(2, 1)` is two columns
    /// and one row, whichever way the parent flows.
    ///
    /// A span belongs to a *tracked* parent. On a container that states no tracks the box keeps its
    /// single cell and its size, because a span over tracks that do not exist has nothing to cover.
    pub fn span(mut self, span: impl IntoProp<Span>) -> Self {
        // A span is a coordinate, not a value that moves: the gathered record stores a `Prop`, and
        // the slot keeps the value the prop answers at build time.
        self.slot.span = span.into_prop().evaluate();
        self
    }

    /// Where this box starts in its parent's tracks — `at=(0, 1)`, or `at=(0, _)` to pin the column
    /// and let placement choose the row.
    ///
    /// Explicit coordinates are reserved before any automatic placement, so a pinned cell is never
    /// taken by a box that came earlier in the traversal.
    pub fn at(mut self, at: impl IntoProp<At>) -> Self {
        self.slot.at = at.into_prop().evaluate();
        self
    }

    pub fn layout_presence<P: IntoProp<LayoutPresence>>(mut self, p: P) -> Self {
        self.presence = Some(p.into_prop());
        self
    }
    /// Whether this group is drawn at all.
    ///
    /// A paint fact, not a layout one: the box keeps its slot, its children keep their geometry and
    /// the subtree keeps its state, and nothing of it reaches the frame. That is what the word
    /// means, and what a step that is "done" needs — the tick has to leave the space it reserved.
    /// A box that should not take space is `layout-presence="absent"`.
    pub fn visible<P: IntoProp<bool>>(mut self, v: P) -> Self {
        let base = std::mem::take(&mut self.visible);
        self.visible = Some(self.arm_or(base, true, v));
        self
    }
    /// `surface` with the absent case spelled, for the reconciler's own paint.
    pub(crate) fn surface_opt(mut self, e: Option<Chain>) -> Self {
        if let Some(m) = e {
            self.surface = Some(m.into_prop());
        }
        self
    }
    pub fn bind_ref(mut self, handle: impl Into<riode_core::dsl::RefTarget>) -> Self {
        match handle.into() {
            riode_core::dsl::RefTarget::Element(element_ref) => self.element_ref = Some(element_ref),
            riode_core::dsl::RefTarget::Portal(portal_ref) => self.portal_ref = Some(portal_ref),
        }
        self
    }
    pub fn hit_test(mut self, policy: impl IntoProp<HitTest>) -> Self {
        self.hit_test = Some(policy.into_prop());
        self
    }
    /// `activate=` — when this box's `click` fires: `auto` (default), `up`, or `down`.
    ///
    /// `auto` derives it from the press chain, which is right almost everywhere: a press nothing can
    /// take back is a click already, so a fire-and-forget trigger answers while the finger is still
    /// down instead of after it lifts. `up` is for a box that would rather stay cancellable inside a
    /// surface that owns no gesture, and `down` for the reverse — a fire-and-forget trigger inside
    /// one that does.
    pub fn activate(mut self, when: impl IntoProp<Activation>) -> Self {
        self.activation = Some(when.into_prop());
        self
    }
    pub fn attach<B: Behavior>(self, behavior: B) -> Self {
        behavior.attach(self)
    }

    /// `drag="x snap=0,110,220 elastic=0.15 momentum"` — the gesture the box
    /// owns, declared where the box is.
    ///
    /// The literal is parsed while compiling by `riode_primitives_grammar::drag`, the same
    /// parser `drag!(…)` calls, and lowered to the spec's own chain; this setter
    /// is the other half of one idea — it binds the spec to the node, exactly as
    /// `attach={use_drag(…)}` did. A spec built from live data passes through
    /// unchanged: `drag={spec}`.
    pub fn drag(self, spec: crate::drag_spec::DragSpec) -> Self {
        self.attach(spec.bind())
    }
    pub fn child_segments(mut self, segments: Vec<ChildSegment>) -> Self {
        self.child_segments = segments;
        self
    }
    /// Appends one child segment at the current position.
    ///
    /// `child_segments` replaces the whole list, which would strand a text run authored
    /// before it. This is the append the `view!` macro uses when children interleave.
    pub fn push_segment(mut self, segment: ChildSegment) -> Self {
        self.child_segments.push(segment);
        self
    }
    pub fn children_of(mut self, build: impl Fn() -> Vec<Element> + 'static) -> Self {
        self.child_segments
            .push(ChildSegment::Dynamic(Rc::new(build)));
        self
    }

    pub fn has_dynamic_segments(&self) -> bool {
        self.child_segments
            .iter()
            .any(|s| matches!(s, ChildSegment::Dynamic(_)))
    }

    // A prop mapper, not logic: every line is one field handed to the def.
    #[allow(clippy::too_many_lines)]
    pub fn into_def(mut self) -> ContainerDef {
        // A stated axis makes this box a viewport: it clips, keeps the preload band, gets a
        // rubber band, and its content flows along the same axis. One word, four facts — which
        // is why the word belongs to `<scroll>` and not to a content box.
        self = crate::scroll::finalize_scroll(self);
        // The declared transition serves two consumers, in priority order:
        // gated prop changes, then the exit. Whichever doesn't claim it gets
        // the element's default (or the exit's).
        let declared_transition = self.transition.take();
        // The gated-transition routing: with `transition=` armed, each gated
        // follower prop resolves through the animated layer instead of
        // snapping. x and y are the whole surface, and not for lack of a track:
        // `Sizing` is an intent (`Fixed`/`Percent`/`Fit`) with no midpoint, and
        // `Transform` is a matrix whose entries do not interpolate — half a 90°
        // rotation is the zero matrix. A follower over either would have to
        // branch on the variant per frame, so the scalar surfaces are the honest
        // domain. The chain is the same one an author writes by hand; the
        // `x_when` list is handed over as data because that is how this builder
        // holds it.
        // A transition interpolates a number, so the chain below is built in points: the unit is
        // resolved once, here, and the follower it yields is a length in points again. That is the
        // one place a written `px` is resolved early — an animated coordinate *is* a number of
        // points per frame — and it is stated rather than hidden, because the alternative is a
        // spring that integrates a unit it cannot know.
        if let Some(transition) = declared_transition {
            if !self.conditional_x.is_empty() {
                let fallback = self.x.take().unwrap_or(Prop::Static(Length::ZERO)).map(in_points);
                let gates = std::mem::take(&mut self.conditional_x);
                let gates = gates.into_iter().map(|(when, value)| (when, value.map(in_points)));
                self.x = Some(transition.gates(fallback).gate_all(gates).bind().map(Length::from));
            }
            if !self.conditional_y.is_empty() {
                let fallback = self.y.take().unwrap_or(Prop::Static(Length::ZERO)).map(in_points);
                let gates = std::mem::take(&mut self.conditional_y);
                let gates = gates.into_iter().map(|(when, value)| (when, value.map(in_points)));
                self.y = Some(transition.gates(fallback).gate_all(gates).bind().map(Length::from));
            }
        }
        // The provenance the inspector prints: the same sort the paint applies, with the names
        // marked where `ORDER` alone did not decide it.
        #[cfg(feature = "devtools")]
        let props = applied_props::applied(&self.prop_entries);
        let has_dyn_kids = self.has_dynamic_segments();
        let visuals = self.resolve_visuals();
        let (static_paint, dyn_paint) = self.resolve_paint();
        // Read before the def consumes the builder: the record is folded from fields the struct
        // literal takes next.
        let accessibility = self.settled_accessibility();
        // The bounds are folded before the literal too, for the same reason: a method call on
        // `&self` inside it would borrow what the literal is about to take apart field by field.
        let flex = self.settled_flex();
        let aux = self.resolve_aux();
        let placement = self
            .placement
            .resolve(self.position, self.anchor, self.aspect_ratio);
        let scroll = settled_scroll(
            self.scrollable.as_ref().and_then(|p| p.evaluate()),
            self.scroll,
            self.clip_parts.fold(self.clip),
            self.overscroll.evaluate(),
        );
        let bindings = DynamicBindings {
            width: visuals.dyn_w,
            height: visuals.dyn_h,
            // A group states its margin through the layout snapshot, where the parts already merge;
            // this slot is the surface element's, one wrapper out.
            margin: None,
            content: None,
            primitive_paint: None,
            transform: visuals.dyn_tf,
            camera: visuals.dyn_camera,
            paint: dyn_paint,
            presence: visuals.dyn_presence,
            visible: visuals.dyn_visible,
            z_index: visuals.dyn_z,
            pose: aux.pose,
            // The mode is a group's own business here: it rides `group_layout`'s snapshot, which the
            // layout drain writes in one go. The slot exists for a caller's arm, one wrapper out.
            position: None,
            scroll_offset_x: aux.scroll_x,
            scroll_offset_y: aux.scroll_y,
            group_layout: aux.group_layout,
            children: if has_dyn_kids {
                Some(self.child_segments.clone())
            } else {
                None
            },
        };
        ContainerDef {
            #[cfg(feature = "devtools")]
            props,
            key: self.key,
            providers: self.provider.into_iter().collect(),
            core: CoreProps {
                z: visuals.z,
                margin: self.margin.evaluate(),
                flex,
            },
            width: visuals.width,
            height: visuals.height,
            transform: visuals.transform,
            camera: visuals.camera,
            paint: static_paint,
            // The static reads: a field the caller stated live is folded in here too, so the style's
            // first frame and every drain afterwards agree about it.
            layout: self.flow.fold(self.layout.clone()),
            self_align: self
                .self_align
                .as_ref()
                .and_then(|p| p.evaluate())
                .or_else(|| self.self_place.as_ref().and_then(|p| p.evaluate())),
            self_justify: self
                .self_justify
                .as_ref()
                .and_then(|p| p.evaluate())
                .or_else(|| self.self_place.as_ref().and_then(|p| p.evaluate())),
            sharing: Sharing {
                rows: self.share_rows.take(),
                cols: self.share_cols.take(),
                ..Sharing::NONE
            },
            slot: self.slot,
            padding: self.padding.evaluate(),
            clip: scroll.1,
            cursor: self.cursor.as_ref().map(Prop::evaluate),
            accessibility,
            placement: riode_core::dsl::placement::Placement {
                position: placement.position,
                anchor: placement.anchor,
                insets: self.insets.resolve(),
                reserve: self.reserve,
                within: self.insets.resolve_within(),
                world: self.world,
            },
            is_overlay: self.is_overlay.evaluate(),
            disabled: self.disabled.evaluate(),
            selected: self.selected.evaluate(),
            has_layer: self.has_layer,
            scrollable: scroll.0,
            overscroll: scroll.2,
            exit: self.exit.take().and_then(|s| {
                riode_core::dsl::presence::ExitDeclaration::parse(
                    &s,
                    declared_transition.unwrap_or_else(|| {
                        riode_core::anim::Transition::ease_with(0.2, riode_core::anim::Ease::OutCubic)
                    }),
                )
            }),
            layout_id: self.layout_id.take(),
            layout_motion: self.layout_motion,
            enter: self.enter.take().and_then(|s| {
                riode_core::dsl::presence::ExitDeclaration::parse(
                    &s,
                    declared_transition.unwrap_or_else(|| {
                        riode_core::anim::Transition::ease_with(0.3, riode_core::anim::Ease::OutCubic)
                    }),
                )
            }),
            scroll_timeline: timeline::resolve(self.from.take(), self.timeline.take()),
            isolate_children: self.isolate_children.evaluate(),
            aspect_ratio: placement.aspect_ratio,
            presence: visuals.presence,
            visible: visuals.visible,
            hit_test: self
                .hit_test
                .as_ref()
                .map_or_else(HitTest::default, Prop::evaluate),
            activation: self
                .activation
                .as_ref()
                .map_or_else(Activation::default, Prop::evaluate),
            handlers: self.handlers,
            axes: {
                let mut bits = riode_core::dsl::axis::AxisBits::from_specs(
                    <GroupElement as HasAxes>::AXES,
                );
                if let Some(handle) = self.axes.take() {
                    bits.handle = handle;
                }
                Some(bits)
            },
            element_ref: self.element_ref,
            portal_ref: self.portal_ref,
            bindings,
            child_segments: self.child_segments,
        }
    }

    fn resolve_visuals(&self) -> VisualProps {
        // The slot *is* the arm now — a gated assignment composed into the prop — so these resolve
        // like any other prop: a static value at build, a binding otherwise.
        let (z, dyn_z) = resolve_slot(self.z_index.clone());
        let (width, dyn_w) = resolve_slot(self.width.clone());
        let (height, dyn_h) = resolve_slot(self.height.clone());
        let (transform, dyn_tf) = resolve_slot(self.transform.clone());
        let (camera, dyn_camera) = resolve_slot(self.camera.clone());
        let (presence, dyn_presence) = resolve_presence(self.presence.clone());
        let (visible, dyn_visible) = resolve_slot(self.visible.clone());
        VisualProps {
            z: z.unwrap_or(0),
            dyn_z,
            width,
            dyn_w,
            height,
            dyn_h,
            transform: transform.unwrap_or(Transform::IDENTITY),
            dyn_tf,
            camera,
            dyn_camera,
            presence: presence.unwrap_or(LayoutPresence::Present),
            dyn_presence,
            visible: visible.unwrap_or(true),
            dyn_visible,
        }
    }

    fn resolve_paint(&self) -> (LayerPaint, Option<Rc<dyn Fn() -> LayerPaint>>) {
        // Write order, not application order: the precedence rule needs to know which arm a caller
        // wrote last, and `apply_prop_entries` sorts by `(ORDER, NAME)` itself for the layering.
        let prop_entries = self.prop_entries.clone();
        let has_dyn_paint = self.underlay.as_ref().is_some_and(|p| p.is_dynamic())
            || self.surface.as_ref().is_some_and(|p| p.is_dynamic())
            || self.shape.as_ref().is_some_and(|p| p.is_dynamic())
            || self.after_children.as_ref().is_some_and(|p| p.is_dynamic())
            || self.composite.as_ref().is_some_and(|p| p.is_dynamic())
            || prop_entries.iter().any(|entry| entry.dynamic);
        let static_paint = static_paint(
            PaintProps {
                underlay: &self.underlay,
                shape: &self.shape,
                surface: &self.surface,
                after_children: &self.after_children,
                composite: &self.composite,
            },
            &prop_entries,
            has_dyn_paint,
        );
        let dyn_paint = has_dyn_paint.then(|| {
            let shape_p = self.shape.clone();
            let underlay_p = self.underlay.clone();
            let surface_p = self.surface.clone();
            let overlay_p = self.after_children.clone();
            let effect_p = self.composite.clone();
            Rc::new(move || {
                let mut paint = LayerPaint {
                    underlay: underlay_p.as_ref().map(|p| p.evaluate()),
                    shape: shape_p.as_ref().map(|p| p.evaluate()),
                    surface: surface_p.as_ref().map(|p| p.evaluate()),
                    after_children: overlay_p.as_ref().map(|p| p.evaluate()),
                    composite: effect_p.as_ref().map(|p| p.evaluate()),
                    resolution: 0.0,
                    // No DSL prop declares a boundary yet: the group builder passes what it has,
                    // and every paint keeps the clamp the renderer did before it was declarable.
                    boundary: Default::default(),
                    mask: None,
                };
                apply_prop_entries(&prop_entries, &mut paint);
                paint
            }) as Rc<dyn Fn() -> LayerPaint>
        });
        (static_paint, dyn_paint)
    }

    fn resolve_aux(&self) -> AuxBindings {
        let scroll_x = scroll_binding(self.scroll_offset_x.clone());
        let scroll_y = scroll_binding(self.scroll_offset_y.clone());
        let pose_x = pose_binding(self.x.clone(), &self.conditional_x);
        let pose_y = pose_binding(self.y.clone(), &self.conditional_y);
        let pose = PoseBindings {
            x: pose_x,
            y: pose_y,
            scale: None,
            rotation: None,
        };
        let pose = pose.is_bound().then_some(pose);
        // A live layout prop needs the group-layout drain even with no arm writing layout at all: the
        // field is the arm now, so the binding is the price of a value that moves.
        let live_layout = self.padding.is_dynamic()
            || self.margin.is_dynamic()
            || self.overscroll.is_dynamic()
            || self.is_overlay.is_dynamic()
            || self.isolate_children.is_dynamic()
            || self.flow.is_live()
            || self.placement.is_live()
            || self.scrollable.as_ref().is_some_and(Prop::is_dynamic)
            || self.self_align.as_ref().is_some_and(Prop::is_dynamic)
            || self.self_justify.as_ref().is_some_and(Prop::is_dynamic)
            || self.self_place.as_ref().is_some_and(Prop::is_dynamic)
            || self.clip_parts.is_live();
        // A viewport states its clip, its axis and its band through `settled_scroll`, and all three
        // land on `ContainerDef` — so *being* one is not a reason to open the drain. What is, is a piece
        // of it that moves, and each of those is a `Prop` asked above.
        let group_layout = live_layout.then(|| {
            let (position_base, anchor_base, ratio_base) =
                (self.position, self.anchor, self.aspect_ratio);
            let flow = self.flow.clone();
            let flow_base = self.layout.clone();
            let scrollable = self.scrollable.clone();
            let scroll_axis = self.scroll;
            let overscroll_base = self.overscroll.clone();
            let clip_base = self.clip;
            let clip_parts = self.clip_parts.clone();
            let placement_ov = self.placement.clone();
            let padding = self.padding.clone();
            let margin = self.margin.clone();
            let isolate_children = self.isolate_children.clone();
            let is_overlay = self.is_overlay.clone();
            let self_align = self.self_align.clone();
            let self_justify = self.self_justify.clone();
            let self_place = self.self_place.clone();
            Rc::new(move || {
                let placement = placement_ov.resolve(position_base, anchor_base, ratio_base);
                // Re-derived here, not captured: these are the reads that make a live hover-dependent
                // clip or rubber band re-resolve on the frame it changes.
                let scroll = settled_scroll(
                    scrollable.as_ref().and_then(|p| p.evaluate()),
                    scroll_axis,
                    clip_parts.fold(clip_base),
                    overscroll_base.evaluate(),
                );
                
                DynamicGroupLayout {
                    padding: padding.evaluate(),
                    margin: margin.evaluate(),
                    layout: flow.fold(flow_base.clone()),
                    clip: scroll.1,
                    scrollable: scroll.0,
                    position: placement.position,
                    anchor: placement.anchor,
                    aspect_ratio: placement.aspect_ratio,
                    overscroll: scroll.2,
                    isolate_children: isolate_children.evaluate(),
                    is_overlay: is_overlay.evaluate(),
                    self_align: self_align
                        .as_ref()
                        .and_then(|p| p.evaluate())
                        .or_else(|| self_place.as_ref().and_then(|p| p.evaluate())),
                    self_justify: self_justify
                        .as_ref()
                        .and_then(|p| p.evaluate())
                        .or_else(|| self_place.as_ref().and_then(|p| p.evaluate())),
                }
            }) as Rc<dyn Fn() -> DynamicGroupLayout>
        });
        AuxBindings {
            pose,
            scroll_x,
            scroll_y,
            group_layout,
        }
    }
}

/// One per-item axis override, written the one way all three of its props write it.
///
/// The base is `None` — "the container decides" — and the value an arm falls back on is the plain
/// write before it, which `flow_field` already takes from `current`. Shared by `self-align`,
/// `self-justify` and the `self-place` shorthand so the three cannot drift about what an inert arm
/// means or about which write wins.
fn per_item_axis(
    current: Option<Prop<Option<Alignment>>>,
    gate: &Option<Rc<dyn Fn() -> bool>>,
    value: impl IntoProp<Alignment>,
) -> Option<Prop<Option<Alignment>>> {
    flow_overrides::flow_field(gate, current, None, value.into_prop().map(Some))
}

/// What a box's scroll hint implies about the rest of its layout, stated once.
///
/// A hint with nothing to hint at is a box that "looks like it scrolls" and does not, so being a viewport
/// means clipping both axes and having a rubber band to spend. The implication lives here rather than in
/// the `scrollable` setter, so a plain write and an arm cannot disagree about what being one means.
fn settled_scroll(
    stated: Option<bool>,
    axis: Option<crate::scroll::ScrollAxis>,
    clip: ClipAxes,
    overscroll: f32,
) -> (bool, ClipAxes, f32) {
    // A scroll axis makes the box a viewport, and a viewport cuts its content — `axis="none"` is
    // overflow-hidden, which is exactly a box that clips without owning an offset.
    let mut clip = if axis.is_some() { ClipAxes::BOTH } else { clip };
    let scrollable = stated.unwrap_or_else(|| axis.is_some_and(crate::scroll::ScrollAxis::moves));
    if !scrollable {
        return (false, clip, overscroll);
    }
    clip = ClipAxes::BOTH;
    let overscroll = if overscroll == 0.0 {
        crate::scroll::DEFAULT_OVERSCROLL
    } else {
        overscroll
    };
    (true, clip, overscroll)
}

impl IntoElement for GroupElement {
    fn into_element(self) -> Element {
        // A box that states an axis *is* a viewport, and a viewport is not a box with a clip: it is
        // the box plus the machine the axis implies — two channels, clamps, thumbs, keys, snap.
        // `into_def` is the plain box, which is what the machine's own interior boxes take.
        #[cfg(feature = "scroll")]
        if self.scroll.is_some() {
            return crate::scroll::assemble(self);
        }
        self.into_def().into_element()
    }
}

#[cfg(test)]
mod conditional_prop_tests {
    use super::*;
    use riode_core::dsl::ApplyGroupProp;
    use std::cell::RefCell;

    #[derive(Clone)]
    struct BlendValue(BlendMode);

    impl ApplyGroupProp for BlendValue {
        fn apply_group(self, paint: &mut LayerPaint) {
            paint.composite = Some(Chain::collect([self.0]));
        }
    }

    #[allow(non_camel_case_types)]
    struct base_shape;

    impl PaintSlot for base_shape {
        const NAME: &'static str = "base_shape";
        const ORDER: u32 = 10;
        const EXCLUSIVE: Option<&'static str> = Some("shape");
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    #[allow(non_camel_case_types)]
    struct alternate_shape;

    impl PaintSlot for alternate_shape {
        const NAME: &'static str = "alternate_shape";
        const ORDER: u32 = 10;
        const EXCLUSIVE: Option<&'static str> = Some("shape");
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    #[allow(non_camel_case_types)]
    struct first_order;

    impl PaintSlot for first_order {
        const NAME: &'static str = "first_order";
        const ORDER: u32 = 10;
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    #[allow(non_camel_case_types)]
    struct later_order;

    impl PaintSlot for later_order {
        const NAME: &'static str = "later_order";
        const ORDER: u32 = 20;
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    fn composite_mode(group: &GroupElement) -> BlendMode {
        let def = group.clone().into_def();
        let paint = def
            .bindings
            .paint
            .map(|evaluate| evaluate())
            .unwrap_or(def.paint);
        paint
            .composite
            .expect("test prop installs an effect")
            .landing()
    }

    /// The provenance the inspector prints is the *same* sort the paint applies, computed once at
    /// build: a tie is marked on both entries, and an order nobody shares is not marked.
    #[cfg(feature = "devtools")]
    #[test]
    fn the_applied_props_are_sorted_with_the_tie_marked() {
        use super::applied_props::applied;

        let group = GroupElement::default()
            .prop::<later_order>(Prop::Static(BlendMode::Screen))
            .prop::<alternate_shape>(Prop::Static(BlendMode::Multiply))
            .prop::<first_order>(Prop::Static(BlendMode::Multiply));

        let listed: Vec<(u32, &'static str, bool)> = applied(&group.prop_entries)
            .into_iter()
            .map(|prop| (prop.order, prop.name, prop.tied))
            .collect();
        assert_eq!(
            listed,
            vec![
                (10, "alternate_shape", true),
                (10, "first_order", true),
                (20, "later_order", false),
            ],
            "two props at order 10 are a tie; order 20 is not"
        );
    }

    #[test]
    fn prop_paint_order_is_independent_of_declaration_order() {
        let group = GroupElement::default()
            .prop::<later_order>(Prop::Static(BlendMode::Screen))
            .prop::<first_order>(Prop::Static(BlendMode::Multiply));

        assert_eq!(composite_mode(&group), BlendMode::Screen);
    }

    #[test]
    fn conditional_props_restore_base_and_replace_same_or_exclusive_prop() {
        let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let active = riode_core::reactive::Signal::new(Rc::clone(&runtime), false);
        let alternate = riode_core::reactive::Signal::new(runtime, false);
        let active_for_prop = active;
        let alternate_for_prop = alternate;

        let group = GroupElement::default()
            .prop::<base_shape>(Prop::Static(BlendMode::Multiply))
            .prop_when::<base_shape>(
                move || active_for_prop.get(),
                Prop::Static(BlendMode::Lighten),
            )
            .prop_when::<alternate_shape>(
                move || alternate_for_prop.get(),
                Prop::Static(BlendMode::Screen),
            );

        assert_eq!(composite_mode(&group), BlendMode::Multiply);
        active.set(true);
        assert_eq!(composite_mode(&group), BlendMode::Lighten);
        alternate.set(true);
        assert_eq!(composite_mode(&group), BlendMode::Screen);
        alternate.set(false);
        assert_eq!(composite_mode(&group), BlendMode::Lighten);
        active.set(false);
        assert_eq!(composite_mode(&group), BlendMode::Multiply);
    }
}
