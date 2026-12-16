// 66Images.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <img src="./avatar.png" w=48 h=48 tint=Color::hex(0x9CA3AF) />          // modulated pixels
            <svg src="icon.svg" w=16 h=16 tint=Color::hex(0x9CA3AF) />              // the icon's currentColor
        </g>
    }
}
