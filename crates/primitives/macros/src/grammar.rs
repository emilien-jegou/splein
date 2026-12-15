// Responsibility: The call-site grammar macros — `transition!`, `drag!` — parsed by the grammar crate
// their family lives in at expansion, and rendered as the expression a caller would have written by
// hand.

use proc_macro2::{Literal, Span, TokenStream as TokenStream2};
use quote::quote;
use riode_grammar::transition::{self, Ease, Mode, Physics, Preset, Spring};
use riode_grammar::Error as GrammarError;
use riode_primitives_grammar::drag;
use syn::LitStr;

/// `transition!("spring:bounce=0.4:duration=0.6")` — a `Transition`, checked
/// while compiling.
pub(crate) fn transition_macro(input: TokenStream2) -> syn::Result<TokenStream2> {
    let literal = literal(input, "transition")?;
    let spec = transition::parse(&literal.value()).map_err(|error| failed(&literal, error))?;
    Ok(render_transition(spec))
}

/// `drag!("x snap=0,110,220 elastic=0.15 momentum")` — a `DragSpec`, checked
/// while compiling.
pub(crate) fn drag_macro(input: TokenStream2) -> syn::Result<TokenStream2> {
    drag_spec(input)
}

/// `filter!("grayscale, saturate 0.5")` — a `ColorMatrix`, composed while
/// compiling.
///
/// The same grammar the `filter="…"` attribute reads, published as a value so a
/// theme, a test fixture or a default can spell it. Comma-separated members chain
/// left to right, matching CSS `filter: a b`.
pub(crate) fn filter_macro(input: TokenStream2) -> syn::Result<TokenStream2> {
    let literal = literal(input, "filter")?;
    crate::value_parser::filter_value(&literal)
}

/// `glyph_shadow!("0pt 2pt 4pt #00000066")` — the glyph run's shadow, as a value.
///
/// One colour for the whole shadow and layered falloff, exactly the box
/// `shadow=` grammar lowered to `scene::glyph_shadow::GlyphShadow` instead of
/// the box stage's payload. `glyph-shadow="none"` is the identity.
pub(crate) fn glyph_shadow_macro(input: TokenStream2) -> syn::Result<TokenStream2> {
    let literal = literal(input, "glyph_shadow")?;
    crate::value_parser::text_shadow_value(&literal)
}

/// The one place a drag literal is parsed: `drag!("…")` renders the `DragSpec`
/// its `.bind()` then claims a node for.
fn drag_spec(input: TokenStream2) -> syn::Result<TokenStream2> {
    let literal = literal(input, "drag")?;
    let spec = drag::parse(&literal.value()).map_err(|error| failed(&literal, error))?;
    Ok(render_drag(spec))
}

/// The macro's one argument: a string literal, never a `&str` variable.
///
/// This is the rule, not a limitation of the implementation — a variable's value
/// is not knowable at expansion, and a macro that quietly accepted one would be
/// the run-time path with extra steps. That is what `FromStr` is for.
fn literal(input: TokenStream2, name: &str) -> syn::Result<LitStr> {
    let span = input
        .clone()
        .into_iter()
        .next()
        .map_or_else(Span::call_site, |token| token.span());
    syn::parse2::<LitStr>(input).map_err(|_| {
        syn::Error::new(span, format!("`{name}!` takes one string literal — `{name}!(\"…\")` — because the grammar is parsed while compiling; parse a `&str` at run time instead"))
    })
}

/// A grammar failure, reported at the literal.
///
/// The offset is carried into the message because a proc-macro span cannot point
/// inside a string literal on stable Rust: naming the byte is the most precise
/// thing a build error can say about `"spring:bonce"`.
fn failed(literal: &LitStr, error: GrammarError) -> syn::Error {
    syn::Error::new(literal.span(), format!("`{}`: {error}", literal.value()))
}

/// The grammar's `Spec` as the expression core would build from the same words.
///
/// A preset renders as the preset constructor rather than as its current
/// numbers: `spring:snappy` should move when `snappy()` is retuned, exactly as
/// `Transition::snappy()` does.
pub(crate) fn render_transition(spec: transition::Spec) -> TokenStream2 {
    match spec.mode {
        Mode::Spring(Spring::Preset(preset)) => match preset {
            Preset::Snappy => quote! { ::riode::anim::Transition::snappy() },
            Preset::Bouncy => quote! { ::riode::anim::Transition::bouncy() },
            Preset::Smooth => quote! { ::riode::anim::Transition::smooth() },
        },
        Mode::Spring(Spring::Physics(Physics {
            stiffness,
            damping,
            mass,
        })) => {
            let (stiffness, damping, mass) = (
                number(stiffness.get()),
                number(damping.get()),
                number(mass.get()),
            );
            quote! { ::riode::anim::Transition::spring(::riode::anim::Spring::new(#stiffness, #damping, #mass)) }
        }
        Mode::Timed { duration, ease } => {
            let duration = number(duration.get());
            let ease = render_ease(ease);
            quote! { ::riode::anim::Transition::ease_with(#duration, #ease) }
        }
    }
}

/// A parsed curve as the constructor that means it. The custom one goes through
/// `Ease::curve`, which is where the CSS `x ∈ [0, 1]` clamp lives.
fn render_ease(ease: Ease) -> TokenStream2 {
    match ease {
        Ease::Linear => quote! { ::riode::anim::Ease::Linear },
        Ease::InCubic => quote! { ::riode::anim::Ease::InCubic },
        Ease::OutCubic => quote! { ::riode::anim::Ease::OutCubic },
        Ease::InOutCubic => quote! { ::riode::anim::Ease::InOutCubic },
        Ease::OutQuint => quote! { ::riode::anim::Ease::OutQuint },
        Ease::InOutQuint => quote! { ::riode::anim::Ease::InOutQuint },
        Ease::OutExpo => quote! { ::riode::anim::Ease::OutExpo },
        Ease::Steps { count } => quote! { ::riode::anim::Ease::Steps(#count) },
        Ease::InBack => quote! { ::riode::anim::Ease::InBack },
        Ease::OutBack => quote! { ::riode::anim::Ease::OutBack },
        Ease::InOutBack => quote! { ::riode::anim::Ease::InOutBack },
        Ease::Curve { x1, y1, x2, y2 } => {
            let (x1, y1, x2, y2) = (
                number(x1.get()),
                number(y1.get()),
                number(x2.get()),
                number(y2.get()),
            );
            quote! {
                ::riode::anim::Ease::curve(::riode::anim::Curve {
                    x1: #x1,
                    y1: #y1,
                    x2: #x2,
                    y2: #y2,
                })
            }
        }
    }
}

/// A parsed drag as the spec's own chain, one call per decision the author made
/// — so the expansion reads back like the code a caller would write, and a field
/// added to `DragSpec` later cannot break this macro.
pub(crate) fn render_drag(spec: drag::Spec) -> TokenStream2 {
    let axis = match spec.axis {
        drag::Axis::X => quote! { ::riode::DragAxis::X },
        drag::Axis::Y => quote! { ::riode::DragAxis::Y },
    };
    let mut out = quote! { ::riode::DragSpec::default().axis(#axis) };
    if !spec.snap.is_empty() {
        let points: Vec<Literal> = spec.snap.into_iter().map(number).collect();
        out = quote! { #out.snap([#(#points),*]) };
    }
    if let Some((low, high)) = spec.bounds {
        let (low, high) = (number(low), number(high));
        out = quote! { #out.bounds(#low, #high) };
    }
    if spec.elastic != 0.0 {
        let elastic = number(spec.elastic);
        out = quote! { #out.elastic(#elastic) };
    }
    if spec.momentum {
        out = quote! { #out.momentum() };
    }
    if let Some(transition) = spec.transition {
        let transition = render_transition(transition);
        out = quote! { #out.transition(#transition) };
    }
    out
}

/// An `f32` literal. Suffixed so nothing depends on inference at the call site,
/// and built from the bare value so a negative coordinate keeps its sign.
fn number(value: f32) -> Literal {
    Literal::f32_suffixed(value)
}

#[cfg(test)]
mod render_ease_tests {
    use super::*;

    /// The macro half of the curve vocabulary: a curve the grammar parses must expand to the
    /// value that means it, or an author's `transition="steps(4) 1s"` compiles into a different
    /// animation from the one their string named.
    #[test]
    fn a_step_curve_expands_to_its_own_steps() {
        let rendered = render_ease(Ease::parse("steps(4)").expect("the grammar parses it")).to_string();
        assert!(rendered.contains("Steps"), "got {rendered}");
        assert!(rendered.contains('4'), "the count travels: got {rendered}");
    }

    #[test]
    fn the_back_family_expands_to_its_own_variants() {
        for (word, variant) in [
            ("in-back", "InBack"),
            ("out-back", "OutBack"),
            ("in-out-back", "InOutBack"),
        ] {
            let rendered = render_ease(Ease::parse(word).expect("the grammar parses it")).to_string();
            assert!(rendered.contains(variant), "{word} gave {rendered}");
        }
    }
}
