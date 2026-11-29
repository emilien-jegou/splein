// Responsibility: The `TaskSpec` derive entry point; expansion logic lives in maio-macro-support.

//! `#[derive(TaskSpec)]` for `maio` task specs.

use proc_macro::TokenStream;
use syn::parse_macro_input;

/// Binds a task struct to its journal kind and revision.
///
/// ```ignore
/// #[derive(TaskSpec)]
/// #[task(kind = "image:rasterize", version = 1)]
/// pub struct ImageTask { pub width: u32, pub height: u32 }
/// ```
#[proc_macro_derive(TaskSpec, attributes(task))]
pub fn task_spec(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syn::DeriveInput);
    maio_macro_support::expand_task_spec(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
