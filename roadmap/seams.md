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

- [ ] 🧭 **A `{expr}` cannot be a view root** — `view! { {x} }` is not a spelling; only a literal root
  (`view! { "x" }`) or an element is. That is why sixteen doc snippets under
  `documentation/src/components/sections` still write `<text>{x}</text>`.
  - Why: it is the one place "a child is decided by its type" stops, and the boundary is a construction
    detail leaking into the surface.
  - Where: `crates/core/riode-elements/macros/src/engine/mod.rs`, the root `Node::Block` arm passes the
    block to `IntoElement::into_element` with no run factory.
  - Gate: a root helper in `splice.rs` that splices through `text::run` and returns exactly one `Element`,
    plus a decision recorded for the zero/many cases (a `Vec` at the root is a user error today; it must
    stay one, with a message rather than a silent first-wins).
  - Needs: a decision — `view! { {x} }` reads worse than `view! { <text>{x}</text> }` to me. If that holds,
    close this as `[!]` with the reason and leave the eight snippets alone.

  ```rust
  // before — a run cannot be a view root, so it borrows a `<text>` it never wanted
  view! { <text>{data.data.get()}</text> }

  // after — a root helper splices through `text::run` and yields the one element
  view! { {data.data.get()} }
  ```

- [ ] 🧭 **`.child()` and `.splice()` accept different values** — `GroupElement::child` takes
  `IntoChildList` (elements only), `splice` takes `IntoSplice` (elements or text). Two adjacent methods
  on one type, one of which refuses what the other accepts.
  - Where: `crates/core/riode-elements/src/group/mod.rs` (`children`/`child`),
    `group/text_props.rs` (`splice`).
  - Gate: either `IntoChildList` gains the text impls (it lives in core, so it can), or `child` is
    documented as "elements only, use `splice` for a value" at both sites.

  ```rust
  // before — two adjacent methods, one accepting the text the other refuses
  card.splice(label)      // label: Prop<String> — the container's run
  card.child(label)       // error: `Prop<String>: IntoChildList` is not satisfied

  // after — `child` takes the value too, so one name covers both halves
  card.child(label)
  ```

- [ ] 🐛 **The template is read when the method is called, not when the tree is built** —
  `.splice(x).text_fs(12)` paints at the default type; the props must come first. The macro always emits
  props first, so only hand-written builders hit it, and `.text()` already had the same order dependency
  before the seam existed.
  - Where: `group/text_props.rs` `splice`/`text_run`.
  - Gate: a doc comment on both methods stating the order, or a deferred materialisation (the segment
    carries the `Prop<String>` and `into_def` builds the run once the template is final).

  ```rust
  // before — the template is read when the method is called, so the order is the type
  card.splice(label).text_fs(12)     // the default 14 px: the run was already built
  card.text_fs(12).splice(label)     // 12 px

  // after — the run is built when the tree is, so either order paints at 12
  card.splice(label).text_fs(12)     // 12 px
  card.text_fs(12).splice(label)     // 12 px — the spelling did not change, the moment did
  ```

- [ ] 🧱 **The `on_unimplemented` message is never observed** — `IntoSplice` carries
  `#[diagnostic::on_unimplemented]`; nothing asserts that a wrong child actually prints it.
  - Where: `splice.rs`.
  - Gate: a `compile_fail` doc test with `expected` on the message, or a `trybuild` case if the workspace
    grows one.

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

- [ ] 🧱 **No workspace-wide test run since the seam landed** — this session ran `riode-core`,
  `riode-elements`, the `riode` pins and `cargo lint`. Roughly 25 crates have suites that were not
  executed, notably `riode-engine-wgpu` (37 integration files) and the `riode-toolkit-*` family.
  - Gate: `cargo test --workspace` green, or at least one run per crate that links `view!`.
