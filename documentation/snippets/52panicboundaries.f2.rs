// 52PanicBoundaries.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::runtime::Incident;

fn Pg52_F2_dump(engine: &Engine) {
    for incident in engine.incidents() {
        // "panic@#3 ×12 — frame > reconcile > Card at src/view.rs:88:9"
        eprintln!("{}", incident.headline());
        if let Some(stack) = &incident.detail {
            eprintln!("{stack}");
        }
    }
}
