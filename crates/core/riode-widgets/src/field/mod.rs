// Responsibility: The shared Input/TextArea body — one field box around the editable text run.

use std::rc::Rc;

use riode_core::dsl::axis::{Axes, bit};
use riode_core::dsl::element::IntoElement;
use riode_core::dsl::PropsWhen;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::LeafBuilder;
use riode_core::foundation::{Chain, Color, Solid, Sizing};
use riode_core::input::request_content_focus;
use riode_core::reactive::prop::Prop;
use riode_core::reactive::{use_signal, Signal};
use riode_elements::group::{group, GroupElement};
use riode_elements::text::{text, LineHeight, TextInput, TextElement};
use riode_primitives::primitives::fill::Paint;
use riode_primitives::primitives::fill::fill as fill_prop;
use riode_primitives::primitives::shapes::rounded_rect::rounded as rounded_prop;
use riode_primitives::props::stroke as stroke_prop;

mod imports {
    pub(crate) use crate::defaults::{ACCENT, FOCUS_RING_WIDTH, PLACEHOLDER_MUTED};
}

use imports::*;

#[cfg(test)]
mod tests;

/// The caller's edit observer, relayed verbatim to the run's `on_input`.
pub(crate) type OnInput = Rc<dyn Fn(&str)>;

/// Everything one field box shows, in the run's own vocabulary plus the box's.
///
/// A plain value struct rather than a builder: the two components build it from
/// their props, and nothing else constructs one.
#[derive(Clone)]
pub(crate) struct FieldSpec {
    /// The content the run starts with. The run owns the string after that;
    /// edits mutate the run and arrive back through `on_input`.
    pub(crate) initial: String,
    /// The muted run shown while the value is empty; `None` renders no placeholder.
    pub(crate) placeholder: Option<String>,
    /// The caller's edit observer, relayed verbatim to the run's `on_input`.
    pub(crate) on_input: Option<OnInput>,
    /// Whether the run is a single line: `Input` pins this on, `TextArea` off.
    pub(crate) single_line: bool,
    /// Font size (run's `s`).
    pub(crate) s: Option<f32>,
    /// Line height (run's `lh`).
    pub(crate) lh: Option<LineHeight>,
    /// Font weight (run's `weight`).
    pub(crate) weight: Option<u16>,
    /// Text ink (run's `color`); the placeholder always keeps its own muted ink.
    pub(crate) color: Option<Color>,
    /// Caret material; unset falls back to the accent.
    pub(crate) caret_fill: Option<Chain>,
    /// Selection band material; unset falls back to the accent at band strength.
    pub(crate) selection_fill: Option<Chain>,
    /// The run's character cap (run's `max_chars`).
    pub(crate) max_chars: Option<u32>,
    /// The wrapper box's width; unset stays the group default (`fit`).
    pub(crate) w: Option<Sizing>,
    /// The wrapper box's height; unset stays the group default (`fit`).
    pub(crate) h: Option<Sizing>,
    /// The wrapper box's fill.
    pub(crate) fill: Option<Paint>,
    /// Padding around the run, on every side.
    pub(crate) p: Option<f32>,
    /// The wrapper box's corner radius.
    pub(crate) rounded: Option<f32>,
}

/// The state a component's `#[axe] focused` declaration provides: the shared
/// mask the ring's condition reads and the engine writes, the call-site
/// conditional bag, and the resolved `@focused` bit.
pub(crate) struct FieldContext {
    /// The component's axes mask handle.
    pub(crate) axes: Axes,
    /// The call-site `if @axis { … }` bag (T5.9).
    pub(crate) props_when: PropsWhen,
    /// The bit of `@focused` in the box's own `AXES`.
    pub(crate) focused_bit: u8,
}

impl FieldContext {
    /// Resolves the context from the handle and the call-site bag.
    ///
    /// The bit is read from the *box's* list, never the component's: the router writes the bits of
    /// the node that declared them (`GroupElement::AXES`), and a component's group is a subset in
    /// its own order — reading `focused` at the group's index 0 would read the box's `hovered`.
    pub(crate) fn of(axes: Axes, props_when: PropsWhen) -> Self {
        Self {
            axes,
            props_when,
            focused_bit: bit(riode_elements::group::AXES, "focused"),
        }
    }
}

/// Assembles the field box: the wrapper group, its ring, and the placeholder
/// overlay around the always-mounted editable run.
pub(crate) fn field(ctx: FieldContext, spec: FieldSpec) -> GroupElement {
    // The emptiness the placeholder overlay reads; the relay below flips it on
    // every edit, and the overlay's dynamic visibility follows the flip.
    let empty = use_signal(spec.initial.is_empty());
    let relay = relay(&spec, empty);
    let mask = ctx.axes.clone();
    let focused_bit = ctx.focused_bit;
    let mut field_box = group()
        .axes(ctx.axes)
        .when(ctx.props_when)
        // The ring reads the same mask the router writes (T5.8); with
        // focus-within it lights the frame the run inside takes focus.
        .prop_when::<stroke_prop>(
            move || mask.has(focused_bit),
            (FOCUS_RING_WIDTH, ACCENT),
        );
    if let Some(w) = spec.w {
        field_box = field_box.w(w);
    }
    if let Some(h) = spec.h {
        field_box = field_box.h(h);
    }
    if let Some(paint) = spec.fill.clone() {
        field_box = field_box.prop::<fill_prop>(Prop::Static(paint));
    }
    if let Some(p) = spec.p {
        field_box = field_box.p(p);
    }
    if let Some(r) = spec.rounded {
        field_box = field_box.prop::<rounded_prop>(r);
    }
    // A press anywhere on the box — the padding, the empty run's zero-width
    // line — asks for the run's focus. The run is mounted either way, so the
    // request resolves in the same dispatch.
    let field_ref = use_ref();
    let pressed = field_ref.clone();
    field_box = field_box
        .bind_ref(field_ref)
        .on_pointer_down(move |_| request_content_focus(&pressed));
    // The run is the box's only flow child, always mounted: the press target
    // exists whatever the placeholder shows, and the run's content and caret
    // never die in a swap.
    field_box = field_box.child(editable_run(&spec, &relay).into_element());
    if spec.placeholder.is_some() {
        // The placeholder overlays the run's box while it is empty — and is
        // never a field: it takes no slot, paints nothing when the run has
        // content, and no press or selection ever reaches it (the box's
        // handler is the only thing on that press chain that absorbs).
        field_box = field_box.child(
            group()
                .absolute(true)
                .visible(Prop::Dynamic(Rc::new(move || empty.get())))
                .child(placeholder_run(&spec).into_element())
                .into_element(),
        );
    }
    field_box
}

/// The editable run: the caller's pass-throughs on the run's own setters, the
/// widget's accent defaults where the run has none, and the relayed callback.
pub(crate) fn editable_run(spec: &FieldSpec, relay: &TextInput) -> TextElement {
    let mut run = text(spec.initial.clone())
        .key("field-run")
        .editable(true)
        .single_line(spec.single_line)
        .caret_fill(spec.caret_fill.clone().unwrap_or_else(|| Chain::from(Solid::new(ACCENT))))
        .selection_fill(
            spec.selection_fill
                .clone()
                .unwrap_or_else(|| Chain::from(Solid::new(ACCENT.with_alpha(0.30)))),
        );
    if let Some(s) = spec.s {
        run = run.fs(s);
    }
    if let Some(lh) = spec.lh {
        run = run.lh(lh);
    }
    if let Some(w) = spec.weight {
        run = run.fw(w);
    }
    if let Some(c) = spec.color {
        run = run.color(c);
    }
    if let Some(max) = spec.max_chars {
        run = run.max_chars(max);
    }
    let handler = relay.0.clone();
    run.on_input(move |next: &str| handler(next))
}

/// The placeholder run: non-editable, non-selectable, muted — it can never
/// take focus or selection because it is not a field.
pub(crate) fn placeholder_run(spec: &FieldSpec) -> TextElement {
    let mut run = text(spec.placeholder.clone().unwrap_or_default())
        .key("field-placeholder")
        .color(PLACEHOLDER_MUTED);
    if let Some(s) = spec.s {
        run = run.fs(s);
    }
    if let Some(lh) = spec.lh {
        run = run.lh(lh);
    }
    if let Some(w) = spec.weight {
        run = run.fw(w);
    }
    run
}

/// The run's edit relay: the caller's `on_input` forwarded verbatim, with the
/// widget's own emptiness bookkeeping for the placeholder swap folded in.
fn relay(spec: &FieldSpec, empty: Signal<bool>) -> TextInput {
    let caller = spec.on_input.clone();
    TextInput(Rc::new(move |next: &str| {
        empty.set(next.is_empty());
        if let Some(report) = &caller {
            report(next);
        }
    }))
}
