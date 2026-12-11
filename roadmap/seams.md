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
## Documentation pins

- [!] 🧱 **Only nine pages are compile-pinned** — `group`, `text`, `components`, `alignment`, `scroll`,
  `auto grid`, `portal`, `signals` and `panic` have a pin under
  `crates/core/riode-facade/tests/*_page_snippets.rs`; four files carry them, and
  `group_page_snippets.rs` alone carries the first six. Every `libs/*` page and the remaining
  sections have nothing.
  - Why: two `view!` bodies with two roots sat in `libs/dbus` and `libs/io` precisely because nothing
    compiled them. They are fixed; the hole that let them survive is not.
  - Gate: a pin module per remaining page group, or one harness that extracts `rust` fences from the
    `.mdx` sources and compiles them; the gate is that breaking a documented snippet fails a test.
  - **Deferred 2026-12-13** *(owner's call: "we don't care if rust doc is not type-checked")*. The
    harness was built and measured before that call, so the price is known rather than guessed: a
    throwaway crate whose `build.rs` turns each `rust` fence into a doc test, `cargo test --doc` as
    the gate, 191 fences across 69 pages. It compiled 27 and failed 162 — the pages are written as
    fragments, as DSL that is not Rust, and as programs that assume a prelude the doctest does not
    inherit. Making the gate green means rewriting the documentation to suit the gate, which buys a
    guarantee nobody asked for: a snippet that would not compile if pasted. The two broken `view!`
    bodies that motivated the item were fixed by reading, and nothing guards the next one.
  - Reopens when: a documented snippet ships broken a second time, and the fix is then the one that
    cost only 27 rewrites — a pin for the page that broke.

- [!] 🧱 **Eight platform and shim crates are excluded from the workspace, and only their own OS
  can gate them** — the five `crates/platforms/*` and six `crates/shims/*` are `exclude`d in the
  root manifest, each with its own gitignored lockfile, which is deliberate: they pull protocol
  stacks the demo graph should not. The cost surfaced 2026-12-10 and was paid 2026-12-16: nothing in
  the workspace built them, so `riode-platform-wayland` had drifted nine errors behind
  `riode-devkit` (`LayerPaint` and `ComponentRootFn` had left the prelude, `PointerEvent` grew `id`,
  and the crate still named `riode_engine_wgpu` types directly instead of the `backend` module the
  H10 seam introduced). All nine were drift, not design: the present path H10 was said to owe was
  already there.
  - **The deferral's premise was wrong, and that is the finding.** This item argued on 2026-12-11
    that re-pointing the crate would be "a hundred-plus lines against a `Presenting`-shaped engine
    written by reading rather than by running". It was nine one-line repoints, because the shape
    existed and only the *names* had moved. A stale crate is not a rewrite waiting to happen; it is
    a rename debt that grows a line a week, and reading over it is what let it grow.
  - **The durable half landed with it:** `scripts/check-parked.sh` (`dev parked`) checks every
    parked crate a native build *can* check, and prints the ones it cannot with the reason. Three of
    the eleven are checked — `riode-platform-wayland`, the `riode-wayland` shim and the
    `riode-wgpu` shim — and the platform crate's eleven tests pass: the poll classifier at four, the
    stage composer at five, the protocol-sync pair at two.
  - **Still deferred, and only this:** the eight cross-OS crates (android, ios, macos, windows, and
    their shims) cannot be compiled here at all — they need the NDK, the Xcode SDKs or the Windows
    SDK — so `dev parked` names them as unchecked rather than reporting them green. A gate for them
    is a runner with those SDKs, which is a machine, not a commit.
  - Where: `Cargo.toml` (`exclude`), `scripts/check-parked.sh`, `scripts/toolbox.nu`,
    `crates/platforms/riode-platform-wayland/src/`.
  - Needs: a runner with the other SDKs, or a release that names those crates as untested.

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
