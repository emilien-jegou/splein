// 33DynamicProp.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn Pg33_F1_price_label(price: impl SignalRead<f32>) -> String {
    // the trait's read: a capability parameter has no call form
    format!("{:.2} EUR", price.get())
}

fn Pg33_F1_labels(price: Signal<f32>, doubled: Computed<f32>, price_prop: Prop<f32>) -> [String; 3] {
    // a signal, a memo and a prop all fit the same bound
    [
        Pg33_F1_price_label(price),
        Pg33_F1_price_label(doubled),
        Pg33_F1_price_label(price_prop),
    ]
}
