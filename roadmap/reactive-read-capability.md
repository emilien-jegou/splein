# Reactive read capability

An application hook should accept a signal, memo or `Prop<T>` through one read-only capability.
`Prop<T>` remains Riode's read-only component input; do not introduce a redundant prop type.

## p1

- [ ] 🧭 **Share tracked reads** — give `Signal<T>`, memo results and `Prop<T>` a common public
  read-only trait, reusing or evolving `SignalRead<T>`. The application caller is a reusable
  `use_price_label` hook used with each kind of source.
  - Why: helpers should not need separate implementations for a component prop and a signal.
  - Where: `crates/core/riode-core/src/reactive/{readable,prop,signal,computed}.rs`.
  - Gate: compile the same hook with all three inputs; assert tracked updates and no writable method
    on the shared read capability.
  - Needs: `memo.md` and `reactive-call-reads.md`; a generic trait bound does not automatically make
    `price()` callable, so establish the final signature with a compile probe.
  ```rust
  // before — the helper selects one concrete source
  fn read_price(price: Signal<f32>) -> f32 { price.get() }
  // after — proposed shared read capability, including Prop<f32>
  fn read_price(price: impl SignalRead<f32>) -> f32 { price.get() }
  ```

- [ ] 🧭 **Keep prop resolution honest in generic hooks** — preserve static, dynamic and
  context-backed prop semantics instead of freezing a value or promising a borrow of a temporary.
  - Why: a context marker requires a valid node evaluation context; a dynamic prop produces an
    owned value and is not necessarily a borrowable slot.
  - Where: `crates/core/riode-core/src/reactive/{prop,context,readable}.rs`, retained observers.
  - Gate: tracked and untracked probes cover static, signal-backed, closure-backed and context-backed
    props, missing context and source replacement without stale dependencies.
  - Needs: define when a hook can resolve context; persistent setup and replaceable inputs remain
    separate lifecycle decisions.
  ```rust
  // before — a component maps its prop locally
  let label = price.map(|v| format!("{v}"));
  // after — a reusable hook accepts the same prop through the shared read capability
  let label = use_price_label(price);
  ```

- [ ] 🧭 **Separate reading from ticker attachment** — ordinary hooks depend on a read capability,
  while animation adapters retain their runtime and ticker capabilities separately.
  - Why: today's `Readable<T>` includes animation attachment; a price formatter should not need it.
  - Where: `crates/core/riode-core/src/reactive/{readable,animated,velocity}.rs`, transition adapters.
  - Gate: the application price hook accepts all supported readers, and existing transition and
    velocity probes continue to compile and update.
  ```rust
  // before — Readable also exposes ticker attachment
  let value = source.read();
  // after — a generic helper needs only a tracked read
  let value = SignalRead::get(&source);
  ```
