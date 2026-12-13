// 03Text.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

use riode::text::config::TextSpan;

#[component]
pub fn Pg03_F8_Terms() -> impl IntoElement {
    let paragraph = text("By continuing you agree to the ")
        .fs(14)
        .color("#9CA3AF")
        .append_span("Pg03_F8_Terms of Service", TextSpan::default().weight(600).color(Color::from(0x6366F1)))
        .append(" and the ")
        .append_span("Privacy Policy", TextSpan::default().weight(600).color(Color::from(0x6366F1)))
        .append(".");

    view! { <col w="fill">{paragraph}</col> }
}
