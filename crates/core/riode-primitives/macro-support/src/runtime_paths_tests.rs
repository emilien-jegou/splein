// Responsibility: Verifies renamed, self, and facade-fallback generated runtime paths.

use super::{rewrite_stream, RuntimePaths};
use quote::quote;

#[test]
fn replaces_all_runtime_crates_with_consumer_aliases() {
    let paths = RuntimePaths {
        facade: quote!(::aurora),
        primitives: quote!(::paint),
    };
    let output = rewrite_stream(
        quote! {
            ::riode::__contract::Element
            ::riode_primitives::props::fill
            fn nested() { let _: ::riode::dsl::Element; }
        },
        &paths,
    )
    .to_string();

    assert!(output.contains(":: aurora :: __contract :: Element"));
    assert!(output.contains(":: paint :: props :: fill"));
    assert!(output.contains(":: aurora :: dsl :: Element"));
}

#[test]
fn self_dependency_paths_become_crate_relative() {
    let paths = RuntimePaths {
        facade: quote!(crate),
        primitives: quote!(crate),
    };
    let output = rewrite_stream(
        quote! { ::riode::__contract::Element ::riode_primitives::image::ImageElement },
        &paths,
    )
    .to_string();

    assert!(output.contains("crate :: __contract :: Element"));
    assert!(output.contains("crate :: image :: ImageElement"));
    assert!(!output.contains(":: riode"));
}

#[test]
fn missing_domain_dependencies_use_hidden_facade_reexports() {
    let paths = RuntimePaths {
        facade: quote!(::aurora),
        primitives: quote!(::aurora::__primitives),
    };
    let output = rewrite_stream(quote! { ::riode_primitives::props::fill }, &paths).to_string();

    assert!(output.contains(":: aurora :: __primitives :: props"));
}

#[test]
fn core_is_the_runtime_fallback_when_no_facade_is_a_direct_dependency() {
    let paths = RuntimePaths::from_packages(
        None,
        Some(quote!(::riode_core)),
        Some(quote!(::paint)),
    );
    let output = rewrite_stream(quote! { ::riode::__contract::Element }, &paths).to_string();

    assert!(output.contains(":: riode_core :: __contract :: Element"));
}
