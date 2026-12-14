// Responsibility: Lowers the `cols=`/`rows=` literal track grammar to a `TrackList` at macro time.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use riode_grammar::track::{Floor, Repeat, Track};
use syn::LitStr;

/// `cols="200pt | fill"` or `cols="repeat(auto, clamp(180pt, fill, 320pt))"` → a `TrackList` expression.
///
/// Only a **string** reaches this function: a number written unquoted is an expression the macro hands
/// to the builder, where `TrackList::from(u32)` reads it as a count. That is why there is no count
/// form here, and why `cols="3pt"` is one 3 px track while `cols=3` is three columns.
///
/// The grammar is `riode-grammar::track`'s — the same one `TrackList::from_str` reads — so the explicit
/// list, the two separators and every refusal are one answer for the attribute and for a list that only
/// exists as data. Rendering here rather than passing the string through is what makes a misspelling a
/// build error instead of a debug assertion at startup.
pub(super) fn parse_track(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let tracks = riode_grammar::track::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(list(&tracks))
}

/// `auto-rows="160pt"` / `auto-cols="clamp(100pt, fill, 240pt)"` → one `Track` expression.
///
/// The grammar is `riode_grammar::track::parse_one`'s: the same tokens as a list, read once, so a
/// form the list accepts keeps its meaning here and the two shapes that state a *structure* (`a | b`,
/// `repeat(…)`) are refused at the literal rather than silently reinterpreted.
pub(super) fn parse_track_one(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let track = riode_grammar::track::parse_one(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(one(&track))
}

/// A whole track list as tokens.
fn list(tracks: &[Track]) -> TokenStream2 {
    let tracks = tracks.iter().map(one);
    quote! { ::riode::foundation::TrackList::new(::std::vec![#(#tracks),*]) }
}

/// One track as tokens: every number carries its suffix, so the rendered expression cannot be read
/// as an integer literal where a length belongs.
fn one(track: &Track) -> TokenStream2 {
    let track_ty = quote! { ::riode::foundation::Track };
    let floor_ty = quote! { ::riode::foundation::Floor };
    let repeat_ty = quote! { ::riode::foundation::Repeat };
    match track {
        Track::Fixed(px) => quote! { #track_ty::Fixed(#px) },
        Track::Percent(ratio) => quote! { #track_ty::Percent(#ratio) },
        Track::Vw(ratio) => quote! { #track_ty::Vw(#ratio) },
        Track::Vh(ratio) => quote! { #track_ty::Vh(#ratio) },
        Track::Vmin(ratio) => quote! { #track_ty::Vmin(#ratio) },
        Track::Vmax(ratio) => quote! { #track_ty::Vmax(#ratio) },
        Track::Fit => quote! { #track_ty::Fit },
        Track::FitMin => quote! { #track_ty::FitMin },
        Track::FitMax => quote! { #track_ty::FitMax },
        Track::Fill { weight } => quote! { #track_ty::Fill { weight: #weight } },
        Track::Clamp { min, weight, max } => {
            let min = match min {
                Floor::Px(px) => quote! { #floor_ty::Px(#px) },
                Floor::Fit => quote! { #floor_ty::Fit },
            };
            quote! { #track_ty::Clamp { min: #min, weight: #weight, max: #max } }
        }
        // A bound renders as two boxed tracks: the grammar refuses anything that is not a length, so
        // the pair is always two numbers at layout time.
        Track::Min(a, b) => {
            let (a, b) = (one(a), one(b));
            quote! { #track_ty::Min(::std::boxed::Box::new(#a), ::std::boxed::Box::new(#b)) }
        }
        Track::Max(a, b) => {
            let (a, b) = (one(a), one(b));
            quote! { #track_ty::Max(::std::boxed::Box::new(#a), ::std::boxed::Box::new(#b)) }
        }
        Track::Repeat { count, tracks } => {
            let count = match count {
                Repeat::Exactly(count) => quote! { #repeat_ty::Exactly(#count) },
                Repeat::Auto => quote! { #repeat_ty::Auto },
            };
            let tracks = tracks.iter().map(one);
            quote! {
                #track_ty::Repeat {
                    count: #count,
                    tracks: ::std::vec![#(#tracks),*],
                }
            }
        }
    }
}

#[cfg(test)]
mod track_tests {
    use super::*;

    fn tracks(value: &str) -> syn::Result<String> {
        parse_track(
            &LitStr::new("cols", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
        .map(|tokens| tokens.to_string().replace(' ', ""))
    }

    /// A written track is a length — and a track is **laid out**, so it is a length in points, it
    /// states its unit, and a device unit is refused with the sentence every arranged length gives.
    ///
    /// This is the track half of the unit model: the number used to be read as pixels, which made
    /// `cols="220pt"` a column that narrowed on a 2× display.
    #[test]
    fn a_stated_number_is_a_point_track_and_a_device_unit_is_refused() {
        let rendered = tracks("2pt").expect("a length parses");
        assert!(
            rendered.contains("Track::Fixed(2f32)"),
            "`cols=\"2pt\"` is two points: {rendered}"
        );
        assert!(
            tracks("2").is_err(),
            "`cols=\"2\"` states no unit, so it is refused"
        );
        let refused = tracks("2px").expect_err("a track is laid out");
        assert!(
            refused.to_string().contains("device unit"),
            "the refusal says which unit is wrong: {refused}"
        );
    }

    #[test]
    fn an_explicit_list_keeps_its_order_and_its_units() {
        let rendered = tracks("200pt | fill(2) | clamp(180pt, fill, 320pt)").expect("a list parses");
        assert!(rendered.contains("Track::Fixed(200f32)"), "{rendered}");
        assert!(rendered.contains("Track::Fill{weight:2u16}"), "{rendered}");
        assert!(
            rendered.contains("Track::Clamp{min:::riode::foundation::Floor::Px(180f32),weight:1u16,max:320f32}"),
            "{rendered}"
        );
    }

    #[test]
    fn an_auto_repeat_renders_its_count_and_its_sequence() {
        let rendered = tracks("repeat(auto, 180pt)").expect("an auto repeat parses");
        assert!(rendered.contains("Repeat{count:::riode::foundation::Repeat::Auto"), "{rendered}");
        assert!(rendered.contains("Track::Fixed(180f32)"), "{rendered}");
    }

    /// The vocabulary lives in `riode-grammar`, which tests it exhaustively; what this module owes
    /// is that a failure names the *prop* the author wrote.
    #[test]
    fn a_refusal_names_the_prop() {
        for value in ["three", "fold", "repeat(auto, fill)", "repeat(auto-fit, 180)"] {
            let error = tracks(value).expect_err(&format!("`{value}` is refused"));
            let message = error.to_string();
            assert!(
                message.contains("`cols`") && message.contains(value),
                "`{value}`: expected a message naming the prop, got `{message}`"
            );
        }
    }

    /// The implicit track: one track, rendered as one value rather than a `TrackList`.
    #[test]
    fn an_implicit_track_renders_one_track_and_names_its_prop() {
        let rendered = parse_track_one(
            &LitStr::new("auto_rows", proc_macro2::Span::call_site()),
            &LitStr::new("clamp(100pt, fill, 240pt)", proc_macro2::Span::call_site()),
        )
        .expect("an implicit track parses")
        .to_string()
        .replace(' ', "");
        assert!(rendered.starts_with("::riode::foundation::Track::Clamp"), "{rendered}");
        assert!(!rendered.contains("TrackList"), "one track, not a list: {rendered}");

        let error = parse_track_one(
            &LitStr::new("auto_rows", proc_macro2::Span::call_site()),
            &LitStr::new("160pt | 80pt", proc_macro2::Span::call_site()),
        )
        .expect_err("a list is refused");
        let message = error.to_string();
        assert!(
            message.contains("`auto_rows`") && message.contains("160pt | 80pt"),
            "expected a message naming the prop, got `{message}`"
        );
    }

    /// The same grammar under the other name: `rows` is a track list, not a count of its own.
    #[test]
    fn the_same_grammar_reads_under_rows() {
        let rendered = parse_track(
            &LitStr::new("rows", proc_macro2::Span::call_site()),
            &LitStr::new("120pt | fill", proc_macro2::Span::call_site()),
        )
        .expect("rows parses")
        .to_string()
        .replace(' ', "");
        assert!(rendered.contains("Track::Fixed(120f32)"), "{rendered}");
    }
}
