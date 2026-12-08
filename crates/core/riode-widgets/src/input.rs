// Responsibility: The Input component — the field wrapper pinned to a single line.


use riode_core::dsl::axis::AxesGroup;
use riode_core::dsl::element::IntoElement;
use riode_core::foundation::{Chain, Color, Sizing};
use riode_elements::text::LineHeight;
use riode_macros::{axes, component};
use riode_primitives::primitives::fill::Paint;

use crate::field::{field, FieldContext, FieldSpec, OnInput};

/// A single-line field: the editable run's own surface — `s`, `lh`, `weight`,
/// `color`, `caret_fill`, `selection_fill`, `max_chars` — passed through
/// unrenamed, plus the box (`w`, `h`, `fill`, `p`, `rounded`) and the
/// placeholder swap.
///
/// The value semantics: `value` is the content the run STARTS with; after
/// that the run owns the string and mutates itself, and the caller observes
/// every edit through `on_input` (the run's own callback name — there is no
/// `on_change` here). There is no built-in validation and no label wrapper;
/// composition is those jobs.
///
/// Focus: the run takes focus on press through the engine's selection router;
/// the wrapper declares `focused`, so a caller may write
/// `<Input if @focused { stroke=… }>`.
/// The axes this field publishes: the ring lights on `@focused`, and that is the whole interface.
#[axes]
pub struct InputAxes {
    focused: bool,
}

#[component]
#[allow(clippy::too_many_arguments)] // The props expose the run's configuration directly.
pub fn Input(
    value: Option<String>,
    placeholder: Option<String>,
    on_input: Option<OnInput>,
    s: Option<f32>,
    lh: Option<LineHeight>,
    weight: Option<u16>,
    color: Option<Color>,
    caret_fill: Option<Chain>,
    selection_fill: Option<Chain>,
    max_chars: Option<u32>,
    w: Option<Sizing>,
    h: Option<Sizing>,
    fill: Option<Paint>,
    p: Option<f32>,
    rounded: Option<f32>,
    #[axe(group)] axes: InputAxes,
) -> impl IntoElement {
    field(
        FieldContext::of(axes.handle(), props_when),
        FieldSpec {
            initial: value.unwrap_or_default(),
            single_line: true,
            placeholder,
            on_input,
            s,
            lh,
            weight,
            color,
            caret_fill,
            selection_fill,
            max_chars,
            w,
            h,
            fill,
            p,
            rounded,
        },
    )
}
