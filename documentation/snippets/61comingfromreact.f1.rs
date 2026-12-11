// 61ComingFromReact.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() {
    let _ = {
    let count = use_signal(0);
    count.set(count.get() + 1);
    let label = count.map(|n| format!("{n}"));   // derived, memoised
    };
}
