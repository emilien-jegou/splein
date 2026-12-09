// 09Signals.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let items = use_signal(Vec::<String>::new());   // Signal<Vec<String>>
    let wrong = use_signal(|| Vec::<String>::new()); // Signal<{closure}>
    };
}
