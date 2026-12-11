// Responsibility: The positional passthrough bundle a component spreads onto its box —
// w/h, margins, and parent-relative placement, nothing that touches the component's
// own layout.

use riode_core::foundation::Sizing;
use riode_core::reactive::prop::Prop;
use riode_primitives_macros::Props;

/// A typed bundle of strictly positional `<g>` props (T6.8: the `#[props]`
/// field form — one field per attribute, the setter route via `#[prop(set)]`).
///
/// This is the explicit form of the passthrough: a component that wants
/// callers to reach its box takes `props: GroupPositionProps` and spreads it
/// onto its own `<g {..props}>`. The bundle carries only facts about where
/// the box sits in its parent — `w`/`h`, placement, and the margins. It
/// deliberately carries nothing that re-arranges the component's children
/// (`col`/`row`, `gap`, `p`, `justify`, `align`) and no paint or stage props
/// (`fill`, `shadow`, … — the marker channel), so a caller can place a
/// component but never re-layout or repaint its insides.
///
/// Size and placement fields hold `Prop<T>` — the derive's setter converts
/// a plain value through `IntoProp`, and a signal stays live. Margins and
/// `absolute` hold plain values, the same static form the setters take.
#[derive(Clone, Props)]
pub struct GroupPositionProps {
    #[prop(set)]
    pub w: Option<Prop<Sizing>>,
    #[prop(set)]
    pub h: Option<Prop<Sizing>>,
    #[prop(set)]
    pub x: Option<Prop<f32>>,
    #[prop(set)]
    pub y: Option<Prop<f32>>,
    #[prop(set)]
    pub z: Option<Prop<i32>>,
    #[prop(set)]
    pub m: Option<f32>,
    #[prop(set)]
    pub mx: Option<f32>,
    #[prop(set)]
    pub my: Option<f32>,
    #[prop(set)]
    pub mt: Option<f32>,
    #[prop(set)]
    pub mr: Option<f32>,
    #[prop(set)]
    pub mb: Option<f32>,
    #[prop(set)]
    pub ml: Option<f32>,
    #[prop(set)]
    pub absolute: Option<bool>,
}
