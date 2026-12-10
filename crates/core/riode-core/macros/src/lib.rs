// Responsibility: Generates component scopes and typed component prop builders.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use syn::{parse_macro_input, ItemFn};

mod axes_group;
mod component;
mod context_args;
mod component_axes;
mod engine;
mod expose;
mod template;
mod runtime_path;
mod scope_args;

use axes_group::expand_axes_group;
use expose::{expand as expand_expose, Expose};
use engine::fmt as fmt_engine;
use scope_args::parse_scope_arg;

/// Formats a template string with reactive holes, producing a computed value.
#[proc_macro]
pub fn use_format(input: TokenStream) -> TokenStream {
    match runtime_path::resolve() {
        Ok(runtime) => fmt_engine::format_impl_entry(input, runtime),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Publishes one of a component's declared axes from the state the body keeps.
///
/// ```ignore
/// #[axes] struct PanelAxes { open: bool }
///
/// #[component]
/// fn Panel(#[axe(group)] axes: PanelAxes) -> impl IntoElement {
///     let open = use_signal(false);
///     expose!(open = open);
///     view! { <g @=axes><Button on:click={move |_| open.toggle()}>"x"</Button></g> }
/// }
/// ```
///
/// The source is read lazily, so a caller's `if @open` asks the signal when the prop resolves. It
/// needs a `#[axe(group)]` argument, because that is what puts the instance's handle in scope.
#[proc_macro]
pub fn expose(input: TokenStream) -> TokenStream {
    let parsed = parse_macro_input!(input as Expose);
    match runtime_path::resolve() {
        Ok(runtime) => expand_expose(parsed, &runtime).into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Declares a component's axis interface: the names it publishes, as one type.
///
/// `#[axes] struct ButtonAxes { hovered: bool, pressed: bool }` generates the type, its specs (in
/// declaration order, which is the bit order) and the trait impls a component tag and a `@=axes`
/// splat need. The fields are vocabulary, not storage.
#[proc_macro_attribute]
pub fn axes(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        let attr: TokenStream2 = attr.into();
        return syn::Error::new_spanned(attr, "`#[axes]` takes no arguments")
            .to_compile_error()
            .into();
    }
    let input = parse_macro_input!(item as syn::DeriveInput);
    let runtime = match runtime_path::resolve() {
        Ok(runtime) => runtime,
        Err(err) => return err.to_compile_error().into(),
    };
    match expand_axes_group(input, &runtime) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Marks a function as a component with reactive hook scope and typed props builder.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = match parse_scope_arg(attr) {
        Ok(args) => args,
        Err(err) => return err.to_compile_error().into(),
    };

    let input = parse_macro_input!(item as ItemFn);
    match component::expand_component(input, args) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}
