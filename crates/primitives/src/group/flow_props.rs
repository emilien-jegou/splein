// Responsibility: The child-flow passthrough bundle a `<col>`/`<row>` spreads onto its box.

use super::GroupElement;
use riode_core::dsl::prop::Px;
use riode_core::foundation::{Alignment, Distribution, Pack, Wrap, Gap, Place, Track, TrackList};
use std::rc::Rc;

/// A typed bundle of the props that decide how a container's children flow.
///
/// The flow vocabulary belongs to the tags that state an axis, so it gets its own bundle
/// rather than living on [`GroupProps`](super::GroupProps): a component that wraps a `<col>`
/// or a `<row>` takes `flow: GroupFlowProps` and spreads it onto that tag, while a component
/// that wraps a `<g>` takes `GroupProps` and cannot re-arrange the inside of its box at all.
/// The split is the spread-level counterpart of the compile error `<g gap=8>` gets.
///
/// ```ignore
/// let f = col::flow_props().gap(12.0).items("center");   // builder form
/// let f = col::flow_props! { gap: 12.0 };                // literal form
/// <col {..f} />                                          // later attrs win
/// ```
///
/// One bundle can be spread onto many elements: each op clones the value it carries.
#[derive(Clone, Default)]
pub struct GroupFlowProps {
    ops: Vec<Rc<dyn Fn(GroupElement) -> GroupElement>>,
}

impl GroupFlowProps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies every stored op to a builder, in the order the props were written. This is
    /// what a `{..flow}` spread expands to.
    pub fn apply_to(&self, builder: GroupElement) -> GroupElement {
        self.ops.iter().fold(builder, |builder, op| op(builder))
    }

    fn op(&mut self, apply: impl Fn(GroupElement) -> GroupElement + 'static) {
        self.ops.push(Rc::new(apply));
    }

    /// Records one flow prop: the value is resolved once and cloned per application.
    fn prop<T: Clone + 'static>(
        mut self,
        value: impl Into<T>,
        set: impl Fn(GroupElement, T) -> GroupElement + 'static,
    ) -> Self {
        let value = value.into();
        self.op(move |builder| set(builder, value.clone()));
        self
    }

    /// Space between children, on both axes.
    pub fn gap(self, value: impl Into<Gap>) -> Self {
        self.prop(value, |builder, v| builder.gap(v))
    }

    /// Physical horizontal space between children.
    pub fn gap_x(self, value: impl Px) -> Self {
        self.prop::<f32>(value.px(), |builder, v| builder.gap_x(v))
    }

    /// Physical vertical space between children.
    pub fn gap_y(self, value: impl Px) -> Self {
        self.prop::<f32>(value.px(), |builder, v| builder.gap_y(v))
    }

    /// Main-axis distribution of the children.
    pub fn justify(self, value: impl Into<Distribution>) -> Self {
        self.prop(value, |builder, v| builder.justify(v))
    }

    /// Cross-axis alignment of the children.
    pub fn items(self, value: impl Into<Alignment>) -> Self {
        self.prop(value, |builder, v| builder.items(v))
    }

    /// Both axes at once, in the `place-content` sense.
    pub fn place(self, value: impl Into<Place>) -> Self {
        self.prop(value, |builder, v| builder.place(v))
    }

    /// The horizontal tracks of a wrapping flow.
    pub fn cols(self, value: impl Into<TrackList>) -> Self {
        self.prop(value, |builder, v| builder.cols(v))
    }

    /// The vertical tracks, on the same vocabulary.
    pub fn rows(self, value: impl Into<TrackList>) -> Self {
        self.prop(value, |builder, v| builder.rows(v))
    }

    /// The horizontal *implicit* tracks: the width of every column past `cols`.
    pub fn auto_cols(self, value: impl Into<Track>) -> Self {
        self.prop(value, |builder, v| builder.auto_cols(v))
    }

    /// The vertical implicit tracks: the height of every row past `rows`.
    pub fn auto_rows(self, value: impl Into<Track>) -> Self {
        self.prop(value, |builder, v| builder.auto_rows(v))
    }

    /// How the wrapped line bands distribute along the cross axis.
    pub fn content(self, value: impl Into<Distribution>) -> Self {
        self.prop(value, |builder, v| builder.content(v))
    }

    /// Where the next item goes: `sequential` (default) or into the shortest lane (`masonry`).
    pub fn pack(self, value: impl Into<Pack>) -> Self {
        self.prop(value, |builder, v| builder.pack(v))
    }

    /// Whether the children wrap, and how.
    pub fn wrap(self, value: impl Into<Wrap>) -> Self {
        self.prop(value, |builder, v| builder.wrap(v))
    }
}
