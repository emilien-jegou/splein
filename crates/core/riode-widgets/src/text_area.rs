// Responsibility: The TextArea component — the same field wrapper, unwrapped to many lines.


use riode_core::dsl::axis::AxesGroup;
use riode_core::dsl::element::IntoElement;
use riode_core::foundation::{Chain, Color, Sizing};
use riode_elements::text::LineHeight;
use riode_macros::{axes, component};
use riode_primitives::primitives::fill::Paint;

use crate::field::{field, FieldContext, FieldSpec, OnInput};

/// A multi-line field: exactly [`Input`](crate::Input)'s surface with
/// `single_line` left off — the run soft-wraps and `Enter` inserts a line.
///
/// The value semantics are the run's: `value` seeds the initial content, the
/// run owns the string afterwards, and `on_input` (never `on_change`)
/// observes every edit.
/// The axes this field publishes: the ring lights on `@focused`, and that is the whole interface.
#[axes]
pub struct TextAreaAxes {
    focused: bool,
}

#[component]
#[allow(clippy::too_many_arguments)] // The props expose the run's configuration directly.
pub fn TextArea(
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
    #[axe(group)] axes: TextAreaAxes,
) -> impl IntoElement {
    field(
        FieldContext::of(axes.handle(), props_when),
        FieldSpec {
            initial: value.unwrap_or_default(),
            single_line: false,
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
