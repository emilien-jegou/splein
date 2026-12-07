# seams.md — gaps left in the child-value boundary, the documentation pins, and verification debt

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The child seam shipped (`IntoSplice`, `GroupElement::splice`, `text::run`; documented in
`documentation/` under Group and Text). What follows is what it does *not* accept yet, and
the checks that are still missing around it.

## The child-value boundary

*(Landed 2026-12-09: `impl<T: Display + Clone + 'static> IntoSplice for Signal<T>` and the same for
`Computed<T>`, so `{count}` with `count: Signal<f32>` is one reactive run — the value is formatted
through `map`, which is what keeps it reactive rather than a snapshot. And `impl<T: IntoElement>
IntoSplice for Vec<T>` replaced the `Vec<Element>`-only impl, so `{rows}` with `Vec<GroupElement>`
splices without a hand-written flatten. Both are pinned in `group/splice_tests.rs`.)*

*(Landed 2026-12-09 as well: `impl<T: IntoSplice> IntoSplice for Option<T>` — `Some` splices, `None`
splices nothing — so `{maybe_label}` with `Option<String>` no longer needs an `<if>` and an
`unwrap_or_default()`. Pinned beside the other two in `group/splice_tests.rs`.)*

- [!] 🧭 **A `{expr}` cannot be a view root** — `view! { {x} }` is not a spelling: the root
  `Node::Block` arm lowers through `IntoElement::into_element`, so a `String`, a `Signal<f32>` or a
  `Prop<String>` — every type the child seam accepts — cannot be a root. The wrapper
  `<text>{x}</text>` is the only way in.
  - **Deferred 2026-12-10, and the reason is the wrapper's own props.** The item said the fix would
    retire sixteen doc snippets. Counted: seventeen `<text …>{…}</text>` occurrences under
    `documentation/src/components/sections`, and **fourteen of them carry `fs`/`fw`/`color`** — they
    are not wrappers around a run, they are the statement of a typography. A root run has no
    container to own that, so `text::run`'s default is all it could carry, and `{x}` would quietly
    replace `fs=13`. The three that carry no props (`43Toolkits`, `44QueryStore`, `46IntlUtil`) are
    `match` arms whose root is already exactly one element — the capability would buy three lines.
  - What would reopen it: a `view!` that *is* a container, i.e. a root whose props exist. Until a
    root declares typography there is nothing for a root run to inherit, and the boundary the item
    names is not leaking — it is doing what it says: the container decides how text looks, and a
    root has no container.
  - Where, if it reopens: `crates/core/riode-elements/macros/src/engine/mod.rs` (`Node::Block` arm)
    and a `root_child` beside `view_child` in `crates/core/riode-core/src/dsl/splice.rs`. The
    zero/many question answers itself there: one `Element` by construction, so a `Vec` at the root
    stays a compile error through the trait's `on_unimplemented`, not a silent first-wins.

- [!] 🐛 **The template is read when the method is called, not when the tree is built** —
  `.splice(x).text_fs(12)` paints at the default type; the props must come first. The macro always emits
  props first, so only hand-written builders hit it, and `.text()` already had the same order dependency
  before the seam existed. **Deferred 2026-12-09**, with the order now stated at the two places that
  matter (`children` explains the moment, `text`/`splice` point at it): the real fix is a deferred
  materialisation, and it is not a local change — the segment would have to carry the `Prop<String>`
  and be resolved in `into_def`, so `ChildSegment` grows a text variant, and `flatten_segments` (which
  every count assertion uses) can no longer answer without a template. Cheap alternatives are worse: a
  setter that walks `child_segments` re-styling runs cannot tell a run this box built from a text
  element the caller passed in.
  - Where: `group/text_props.rs` `children`/`text_run`.
  - Reopens when: the child list gains a deferred variant for a reason of its own (the same shape would
    serve the `<for>` rebuild path), at which point this becomes free.
- [ ] 🧱 **The `on_unimplemented` *message* is still never observed** — `IntoSplice` carries
  `#[diagnostic::on_unimplemented]`, and as of 2026-12-10 the *mechanism* is pinned: a
  `compile_fail,E0277` doc test on the trait proves a value that is neither an element nor text is
  refused at the child position. What is not pinned is the text a person reads.
  - Why it still stands: asserting the rendered message needs a UI-test harness (`trybuild`,
    `ui_test`), and this workspace vendors neither. A bare `compile_fail` cannot tell one E0277
    from another, so the doc test is the honest ceiling without a new dev-dependency.
  - Where: `crates/core/riode-core/src/dsl/splice.rs` (the trait's doc), and `splice_tests.rs` for
    the positive half.
  - Gate: a `trybuild` `.stderr` case naming the message — `cannot be a child` / `neither an
    element nor text` — added when the workspace takes on a UI harness for its other compile-fail
    probes too.

## Documentation pins

- [ ] 🧱 **Only nine pages are compile-pinned** — `group`, `text`, `components`, `alignment`, `scroll`,
  `auto grid`, `portal`, `signals` and `panic` have a pin under
  `crates/core/riode-facade/tests/*_page_snippets.rs`; four files carry them, and
  `group_page_snippets.rs` alone carries the first six. Every `libs/*` page and the remaining
  sections have nothing.
  - Why: two `view!` bodies with two roots sat in `libs/dbus` and `libs/io` precisely because nothing
    compiled them. They are fixed; the hole that let them survive is not.
  - Gate: a pin module per remaining page group, or one harness that extracts `rust` fences from the
    `.mdx` sources and compiles them; the gate is that breaking a documented snippet fails a test.

- [?] 🔬 **`docs/` still shows the old wrapper** — 37 `<text` occurrences under `docs/` (research and design
  notes). Not verified whether these describe the current surface or are historical records.
  - Gate: a decision — either they are records and stay as written, or the ones that describe today's
    surface are corrected.

## Verification debt

- [ ] 🧱 **Verification debt, half discharged** — run 2026-12-10 and green: `riode-core` (489 lib +
  3 doc), `riode-elements` (242 + 13 integration files), `riode-primitives` (84), `riode-input` (55),
  `riode-widgets` (9), `riode-a11y` (7), `riode-devtools` (9), `riode` (the page pins, 37), and
  `riode-toolkit-{common,query,store,util}` (105). That covers every crate in the `view!` chain.
  - What still owes a run: `riode-engine-wgpu` (37 integration files, the largest suite in the tree)
    and the remaining `riode-toolkit-*` crates. Neither links `view!` — they are the frame's own
    consumers, which is why they are second.
  - Gate: `cargo test -p riode-engine-wgpu` plus the toolkit remainder green, then this leaves the
    file. It is not `--workspace`: the workspace rule here is one crate per invocation.
