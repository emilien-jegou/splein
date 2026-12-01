// Responsibility: Template holes lowered to tracked reads — `use_format!` and `view!` text interpolation.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, ToTokens};

/// Formats a template string with reactive holes, producing a computed value.
///
/// The template is a string literal whose holes may be:
///
/// - `{}` — positional: consumes the next trailing argument expression.
/// - `{name}` — a named argument (`name = expr`) if one was passed, else the
///   in-scope identifier `name` (the implicit capture `format!` performs in
///   Rust 2021).
/// - `{name:spec}` — the same, with a format spec carried through.
///
/// Every hole argument is read through `::riode::reactive::fmt::FmtRead`
/// inside the generated closure, so a hole that is a `Signal` or a
/// `Computed` re-triggers the template when it changes; plain values are
/// read as-is. Escapes: `{{` and `}}` are literal braces, exactly as in
/// `format!`. The result is a `Computed<String>` — bind it to a prop that
/// takes one and the string recomputes whenever any hole source changes.
pub(crate) fn format_impl_entry(input: TokenStream, runtime: TokenStream2) -> TokenStream {
    format_impl(input, runtime)
}

/// The `view!` text-node lowering: a bare string literal, holes or not.
///
/// No holes: the literal itself, so static text stays a `&str`. Holes: the
/// tracked computed with implicit capture of in-scope idents — every hole
/// must name an ident, since a string literal in RSX has no argument list;
/// a positional hole is a compile error naming the remedy. Emitted by the
/// elements macro crate over every text node.
fn format_impl(input: TokenStream, runtime: TokenStream2) -> TokenStream {
    match syn::parse::<FormatCall>(input) {
        Ok(call) => call.expand(&runtime).into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// One parsed template invocation: the literal plus its args.
struct FormatCall {
    template: syn::LitStr,
    args: Vec<FormatArg>,
}

/// A trailing argument: positional, or named with `ident = expr`.
struct FormatArg {
    name: Option<String>,
    expr: syn::Expr,
}

impl syn::parse::Parse for FormatCall {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let template: syn::LitStr = input.parse()?;
        let mut args = Vec::new();
        while !input.is_empty() {
            input.parse::<syn::Token![,]>()?;
            if input.is_empty() {
                break;
            }
            // `name = expr` names the hole; a bare expr is positional (or
            // implicitly captured by an `{name}` hole spelling the ident).
            let name = if input.peek(syn::Ident) && input.peek2(syn::Token![=]) {
                let ident: syn::Ident = input.parse()?;
                input.parse::<syn::Token![=]>()?;
                Some(ident.to_string())
            } else {
                None
            };
            args.push(FormatArg { name, expr: input.parse()? });
        }
        Ok(FormatCall { template, args })
    }
}

/// One hole in the template: what replaces it and what spec applies.
struct Hole {
    /// The tracked-read expression that yields the formatted value.
    expr: TokenStream2,
}

impl FormatCall {
    /// Splits the template into literal pieces and holes, resolving each
    /// hole to its argument expression.
    fn plan(&self) -> syn::Result<(String, Vec<Hole>)> {
        // Scanning is shared with `view!`'s text lowering (both macro
        // crates must agree on what a hole is); this side only resolves
        // each hole to its argument.
        let raw = self.template.value();
        let (pieces, scanned) = riode_property_schema::holes::pieces(&raw);
        let mut holes = Vec::new();
        let mut positional = 0usize;
        for found in &scanned {
            let name = found.name.clone();
            let is_positional = found.is_positional();
            let source = if is_positional {
                let index = positional;
                positional += 1;
                self.positional_arg(index)?
            } else {
                self.named_arg(&name)?
            };
            // Method syntax, not a fully-qualified call: `FmtRead::fmt_read`
            // demands its argument be exactly `&Self`, which a plain value's
            // blanket impl (`Self = &T`) cannot satisfy. Method-call syntax
            // autorefs, so one spelling serves reactive sources and plain
            // values alike.
            let expr = quote! { (&(#source)).fmt_read() };
            holes.push(Hole { expr });
        }
        Ok((riode_property_schema::holes::join_pieces(&pieces, &scanned), holes))
    }

    /// The tracked-computed expansion over a planned template.
    fn expand(&self, runtime: &TokenStream2) -> TokenStream2 {
        self.expand_plan(self.plan(), runtime)
    }

    /// The tracked-computed expansion over an already-planned template.
    fn expand_plan(
        &self,
        plan: syn::Result<(String, Vec<Hole>)>,
        runtime: &TokenStream2,
    ) -> TokenStream2 {
        match plan {
            Ok((literal, holes)) => {
                let args = holes.iter().map(|hole| &hole.expr);
                quote! {
                    #runtime::reactive::fmt::use_format_computed(move || {
                        use #runtime::reactive::fmt::FmtRead as _;
                        ::std::format!(#literal, #(#args),*)
                    })
                }
            }
            Err(err) => err.to_compile_error(),
        }
    }

    /// The expression a positional hole consumes.
    ///
    /// Raw: [`Self::hole`] applies the tracked read to every hole's source,
    /// positional and named alike.
    fn positional_arg(&self, index: usize) -> syn::Result<TokenStream2> {
        self.args
            .get(index)
            .map(|arg| arg.expr.to_token_stream())
            .ok_or_else(|| {
                syn::Error::new(
                    Span::call_site(),
                    format!(
                        "positional hole {{{}}} has no argument: pass it (`use_format!(\"…{{}}…\", value)`) \
                         or name the hole (`{{value}}`)",
                        index
                    ),
                )
            })
    }

    /// The expression a named hole refers to: an explicit `name = expr`
    /// argument, or the implicit capture of the in-scope ident.
    fn named_arg(&self, name: &str) -> syn::Result<TokenStream2> {
        if let Some(arg) = self.args.iter().find(|arg| arg.name.as_deref() == Some(name)) {
            return Ok(arg.expr.to_token_stream());
        }
        // Implicit capture: the hole names a local in scope, so the
        // generated closure reads it there.
        let ident = syn::parse_str::<syn::Ident>(name).map_err(|_| {
            syn::Error::new(Span::call_site(), format!("`{name}` is not a valid hole name"))
        })?;
        Ok(quote! { #ident })
    }
}
