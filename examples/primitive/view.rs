// Responsibility: Demonstrates `<hello>` and its example-owned birth-date syntax.

use crate::hello;
use riode::prelude::*;

#[component(name = "primitive_demo::Page")]
pub fn Page() -> impl IntoElement {
    let birth_date = use_signal("00-00-1990");
    let toggle_birth_date = birth_date;
    view! {
        <g
            width="fill"
            height="fill"
            direction="vertical"
            alignment="center"
            distribution="center"
        >
            <hello name="John" birth_date="00-00-1990" />
            <hello name="John" birth_date="28yo" />
            <hello name="John" birth_date=28 />
            <hello name="John" birth_date=28.0 />
            <g on_click={move |_| {
                let next = if toggle_birth_date.get() == "00-00-1990" {
                    "28yo"
                } else {
                    "00-00-1990"
                };
                toggle_birth_date.set(next);
            }}>
                <hello name="John" birth_date={birth_date} />
            </g>
        </g>
    }
}
