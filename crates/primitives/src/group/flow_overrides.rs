// Responsibility: The flow fields a caller can state live — one `Prop` per field, folded over the static base.

use std::rc::Rc;

use riode_core::foundation::{
    Alignment, Direction, Distribution, Gap, LayoutConfig, Length, Pack, Track, TrackList, Wrap,
};
use riode_core::reactive::prop::{IntoProp, Prop};

/// The flow fields that can hold a live value, one `Prop` each.
///
/// `LayoutConfig` stays the *static* base: it is a core type shared with the style, and every field of
/// it is a plain value there. This is the fold — a field with a prop takes the prop's value, a field
/// without one keeps the base — and the snapshot (`DynamicGroupLayout`) is built from `fold`, so a live
/// field is live for exactly the reason `margin` and `padding` are: the layout drain re-resolves the
/// snapshot on every frame it is dirty.
///
/// One field per name rather than one conversion per name is what makes `if @axis { justify=… }` the
/// plain `justify(…)` under a gate: the setter composes the arm into the prop, so there is no `_when`
/// twin to drift.
#[derive(Default, Clone)]
pub(crate) struct FlowOverrides {
    pub direction: Option<Prop<Direction>>,
    pub distribution: Option<Prop<Distribution>>,
    pub alignment: Option<Prop<Alignment>>,
    pub gap: Option<Prop<Gap>>,
    pub gap_x: Option<Prop<Option<Length>>>,
    pub gap_y: Option<Prop<Option<Length>>>,
    pub wrap: Option<Prop<Wrap>>,
    pub cols: Option<Prop<Option<TrackList>>>,
    pub rows: Option<Prop<Option<TrackList>>>,
    pub auto_cols: Option<Prop<Option<Track>>>,
    pub auto_rows: Option<Prop<Option<Track>>>,
    pub pack: Option<Prop<Pack>>,
    pub content: Option<Prop<Option<Distribution>>>,
}

impl FlowOverrides {
    /// The base with every stated field applied.
    ///
    /// Called once at build (the static path) and once per layout drain (the snapshot), so a static
    /// write costs the same one fold it always did and a live one is re-folded.
    pub(crate) fn fold(&self, mut layout: LayoutConfig) -> LayoutConfig {
        if let Some(prop) = &self.direction {
            layout.direction = prop.evaluate();
        }
        if let Some(prop) = &self.distribution {
            layout.distribution = prop.evaluate();
        }
        if let Some(prop) = &self.alignment {
            layout.alignment = prop.evaluate();
        }
        if let Some(prop) = &self.gap {
            layout.gap = prop.evaluate();
        }
        if let Some(prop) = &self.gap_x {
            layout.gap_x = prop.evaluate();
        }
        if let Some(prop) = &self.gap_y {
            layout.gap_y = prop.evaluate();
        }
        if let Some(prop) = &self.wrap {
            layout.wrap = prop.evaluate();
        }
        if let Some(prop) = &self.cols {
            layout.cols = prop.evaluate();
        }
        if let Some(prop) = &self.rows {
            layout.rows = prop.evaluate();
        }
        if let Some(prop) = &self.auto_cols {
            layout.auto_cols = prop.evaluate();
        }
        if let Some(prop) = &self.auto_rows {
            layout.auto_rows = prop.evaluate();
        }
        if let Some(prop) = &self.pack {
            layout.pack = prop.evaluate();
        }
        if let Some(prop) = &self.content {
            layout.content = prop.evaluate();
        }
        layout
    }

    /// Whether any field can move without the calling body running again.
    pub(crate) fn is_live(&self) -> bool {
        [
            self.direction.as_ref().is_some_and(Prop::is_dynamic),
            self.distribution.as_ref().is_some_and(Prop::is_dynamic),
            self.alignment.as_ref().is_some_and(Prop::is_dynamic),
            self.gap.as_ref().is_some_and(Prop::is_dynamic),
            self.gap_x.as_ref().is_some_and(Prop::is_dynamic),
            self.gap_y.as_ref().is_some_and(Prop::is_dynamic),
            self.wrap.as_ref().is_some_and(Prop::is_dynamic),
            self.cols.as_ref().is_some_and(Prop::is_dynamic),
            self.rows.as_ref().is_some_and(Prop::is_dynamic),
            self.auto_cols.as_ref().is_some_and(Prop::is_dynamic),
            self.auto_rows.as_ref().is_some_and(Prop::is_dynamic),
            self.pack.as_ref().is_some_and(Prop::is_dynamic),
            self.content.as_ref().is_some_and(Prop::is_dynamic),
        ]
        .into_iter()
        .any(|live| live)
    }
}

/// One flow field written under a condition: the arm while it holds, the base while it does not.
///
/// A flow field is a *value*, not a part, so an inert arm gives the base back rather than stating
/// nothing — and the base is the caller's own write when there is one, else the field `layout` already
/// held. Without a gate this is the plain write, which is why one setter serves both.
pub(crate) fn flow_field<T: Clone + 'static>(
    gate: &Option<Rc<dyn Fn() -> bool>>,
    current: Option<Prop<T>>,
    base: T,
    value: impl IntoProp<T>,
) -> Option<Prop<T>> {
    let value = value.into_prop();
    let Some(condition) = gate.clone() else {
        return Some(value);
    };
    let base = current.unwrap_or(Prop::Static(base));
    Some(base.when(move || condition(), value))
}
