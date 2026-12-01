// Responsibility: Compile-probes view macro paths through a renamed facade dependency.

use aurora::prelude::*;
use aurora::__primitives::props::*;

/// Exercises core runtime paths and element-owned literal parsers through the facade alias.
pub fn renamed_facade_view() -> impl IntoElement {
    view! {
        <g glass={{ backend: Baseline, frost: 20.0 }}>
            <text color="#FFFFFF">"renamed facade"</text>
        </g>
    }
}

/// Exercises root text lowering, which emits the facade's text-literal macro.
pub fn renamed_facade_root_text() -> impl IntoElement {
    view! { "renamed root text" }
}
