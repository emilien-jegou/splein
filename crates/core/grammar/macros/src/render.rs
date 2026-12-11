// Responsibility: Emits the two doors a `riode_grammar!` declaration opens — the exported dispatch
// macro plus its bridge to this crate, and the run-time twin that reads the same table.

use crate::declaration::Declaration;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, LitStr, Token, Type};

/// The dispatch macro, its hidden bridge, and the run-time twin.
///
/// The bridge exists because a downstream crate that writes `accent!("coral")` cannot name this
/// crate — it only knows the declaring one. `pub use` puts the proc macro in the declaring crate's
/// root, and `$crate::…` then resolves wherever the dispatch macro is called.
pub(crate) fn declaration(declaration: &Declaration) -> TokenStream2 {
    let Declaration {
        docs,
        vis,
        name,
        ty,
        table,
        ..
    } = declaration;
    let dispatch = format_ident!("__riode_grammar_{}", name);
    let twin = format_ident!("parse_{}", name);
    let twin_doc = format!(
        "The run-time twin of [`{name}!`]: the same words, for a `&str` that only exists at run \
         time. A build-time literal and this function cannot disagree — both read one table."
    );
    let words = spelled(&declaration.words);
    let word_literals: Vec<LitStr> = words.iter().map(|word| word.normalized.clone()).collect();
    let values: Vec<&Expr> = words.iter().map(|word| word.value).collect();
    let expected = expected_list(&words);
    let name_text = name.to_string();
    quote! {
        #(#docs)*
        #[macro_export]
        macro_rules! #name {
            ($__riode_value:literal) => {
                $crate::#dispatch! { #name : #ty { #table } => $__riode_value }
            };
        }

        #[doc(hidden)]
        pub use ::riode_grammar_macros::__riode_grammar_value as #dispatch;

        #(#docs)*
        #[doc = #twin_doc]
        #vis fn #twin(value: &str) -> ::riode_grammar::Result<#ty> {
            let word = ::riode_grammar::text::normalize(value);
            match word.as_str() {
                #(#word_literals => ::core::result::Result::Ok(#values),)*
                other => ::core::result::Result::Err(::riode_grammar::Error::new(
                    0,
                    ::std::format!(
                        "`{}` has no word `{}` — expected one of: {}",
                        #name_text, other, #expected
                    ),
                )),
            }
        }
    }
}

/// One dispatch: `accent : Accent { … } => "coral"`.
pub(crate) struct Value {
    name: Ident,
    words: Vec<(LitStr, Expr)>,
    literal: LitStr,
}

impl Parse for Value {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let name = input.parse()?;
        input.parse::<Token![:]>()?;
        // The value type is fixed by the declaration; the dispatch only needs the table.
        let _: Type = input.parse()?;
        let table;
        syn::braced!(table in input);
        let words = syn::parse2::<crate::declaration::Words>(table.parse()?)?.into_words();
        input.parse::<Token![=>]>()?;
        Ok(Self {
            name,
            words,
            literal: input.parse()?,
        })
    }
}

/// The expression the literal meant, or a compile error at the literal naming the words it had.
pub(crate) fn value(value: Value) -> syn::Result<TokenStream2> {
    let words = spelled(&value.words);
    let written = riode_grammar::text::normalize(&value.literal.value());
    match words.iter().find(|word| word.normalized.value() == written) {
        Some(found) => {
            let expression = &found.value;
            Ok(quote! { #expression })
        }
        None => Err(syn::Error::new(
            value.literal.span(),
            format!(
                "`{}` has no word `{written}` — expected one of: {}",
                value.name,
                expected_list(&words)
            ),
        )),
    }
}

/// A spelling and the value it builds, with the spelling read the way every grammar reads a word.
struct Spelled<'a> {
    /// The word as the grammars compare it, carrying the author's span.
    normalized: LitStr,
    /// What the word builds.
    value: &'a Expr,
}

/// Every word, normalized, keeping the first spelling of each — a table may list `out_cubic` and
/// `out-cubic` as one word, and the twin's `match` may not repeat an arm.
fn spelled(words: &[(LitStr, Expr)]) -> Vec<Spelled<'_>> {
    let mut kept: Vec<Spelled<'_>> = Vec::new();
    for (word, value) in words {
        let normalized = riode_grammar::text::normalize(&word.value());
        if kept.iter().any(|seen| seen.normalized.value() == normalized) {
            continue;
        }
        kept.push(Spelled {
            normalized: LitStr::new(&normalized, word.span()),
            value,
        });
    }
    kept
}

/// The words an error quotes back, in the order the declaration listed them.
fn expected_list(words: &[Spelled<'_>]) -> String {
    words
        .iter()
        .map(|word| format!("`{}`", word.normalized.value()))
        .collect::<Vec<_>>()
        .join(", ")
}
