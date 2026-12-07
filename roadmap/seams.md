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

- [!] 🧱 **The platform crates are excluded from the workspace, so nothing gates them** — the six
  `crates/platforms/*` and seven `crates/shims/*` are `exclude`d in the root manifest, each with its
  own gitignored lockfile, which is deliberate: they pull protocol stacks the demo graph should not.
  The cost surfaced 2026-12-10: `riode-platform-wayland` no longer compiles against the current
  `riode-shared` — `LayerPaint` and `ComponentRootFn` have moved out of the prelude, `PointerEvent`
  grew an `id` field, and `riode_engine_wgpu` is not even a dependency there, so the crate cannot
  name the types it presents with. Nothing noticed, because nothing in the workspace builds it.
  - **Deferred 2026-12-11 *(owner's call on the day: "if you find something that doesn't feel right,
    defer it — since tasks may have become irrelevant")*.** The finding stands and is worth knowing:
    a published backend (`publish = true`) has been drifting against a seam nobody exercises. But
    re-pointing it is not a gate, it is a rewrite of a host integration that no build, no test and no
    app in this tree runs — a hundred-plus lines against a `Presenting`-shaped engine written by
    reading rather than by running. Guessing a compositor backend's present path is how a plausible
    diff lands that nobody can check, which is worse than a recorded break.
  - What would reopen it, in order of likelihood: a host that actually ships this backend (the
    `load-plugin` path in `scripts/toolbox.nu`, or a compositor CI runner), or the same question
    reaching a crate the workspace *does* build — the gate and the re-point are one job, and the job
    starts where something runs.
  - Where, when it reopens: `Cargo.toml` (`exclude`), `crates/platforms/riode-platform-wayland/src/
    {runner.rs,host.rs}`; the same question applies to the other five and to `crates/shims/*`.
  - Needs: the owner's decision on where a non-`cargo lint` gate runs, plus a machine that can run it.

## Verification debt

Discharged 2026-12-10. Every crate in the `view!` chain re-ran green after the defensive audit's
lands: `riode-core` (489 lib + 3 doc), `riode-elements` (242 lib + 11 integration), `riode-primitives`
(84), `riode-widgets` (9), `riode-a11y` (7), `riode-devtools` (9), the `riode` facade (its page pins,
37), every `riode-toolkit-*` crate (the largest are `riode-net` 56, `riode-toolkit-common` 46,
`riode-toolkit-io` 32, and `riode-toolkit-auth` 24 plus `riode-toolkit-polkit` 21 + 3 doc), and
`riode-engine-wgpu`'s whole integration suite.

One footgun, recorded because it cost a diagnosis: the nine `riode-toolkit-auth`/`-polkit` tests that
fork a conversation need the helper binary built (`cargo build -p riode-toolkit-auth --bin
riode-pam-helper`) — without it they fail with "child did not prompt", which reads like a logic bug
and is a missing file. `RIODE_PAM_HELPER` names the path when it lives elsewhere.
