# signal-read-syntax.md — callable reads and explicit field reads

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

Signals and computed values support both `count()` and `count.get()` as tracked reads. Keep both
spellings; do not make `.get()` deprecated or migrate local handles away from it. The call form is
pleasant for a local signal, while `.get()` is clearer when a field or accessor already has call
syntax: `handle.offset().get()` and `y.offset.get()`.

## Why both spellings stay

- The call form is supported by callable implementations on signal-like handles; it remains a
  convenience, not a requirement or replacement for the `SignalRead::get` capability.
- A field read needs parentheses around its callable field, `(y.offset)()`, and an accessor returning
  a signal can produce a double call, `handle.offset()()`. Both are valid Rust, but `.get()` reads
  more clearly in those positions.
- Ordinary callable fields are different: `(self.handler)()` invokes a callback and must not be
  rewritten to `.get()`.

## Linter boundary

- `double-signal-call` warns only when the linter can identify the field or accessor as returning a
  `Signal`; it recommends `handle.offset().get()` or `y.offset.get()`.
- `.get()` reads and local calls such as `count()` are both accepted. There is no rule preferring
  one over the other in every context.
- The matcher is textual, not type-checking. It gathers declared signal fields and signal-returning
  methods across scanned Rust files, while excluding test-only declarations.
- A callable field without a matching signal declaration is left alone. Same-name declarations on
  unrelated types can collide because the linter is not a type checker.

## Accepted spellings

- A local `Signal<T>` read may use `count()` or `count.get()`.
- A local `Computed<T>` read may use `progress()` or `progress.get()`.
- A signal field uses the explicit method form when call syntax would require parentheses:
  `self.offset.get()`.
- A method returning a signal uses the accessor followed by `.get()`:
  `handle.offset().get()`.
- `SignalRead::get` remains the generic capability spelling. A type-erased or generic reader does
  not gain a call form merely because concrete `Signal` and `Computed` handles are callable.
- This rule is about readability at the concrete handle call site, not a ban on either API.
- It does not change write syntax: `count.set(next)` and `count.update(f)` remain as they are.

## What the matcher must distinguish

- The old `get-call-syntax` rule treated a supported spelling as debt; it is removed.
- A call of a signal-valued accessor immediately followed by a call is the new warning shape.
- A parenthesized field call is a warning only when the field is known as `Signal<T>`.
- A signal-returning method may be declared in a different scanned source file than its call site.
- `Box<dyn Fn()>`, handler fields and other callback-shaped values are not signal reads unless a
  same-name signal declaration creates a lexical collision.
- A `.get(key)` map lookup is not a reactive read and is outside this rule.
- Text in string literals and comments is not source syntax.
- The matcher stays advisory: a finding is a readability suggestion, not a compilation failure.

## Remaining work

- [?] **Verify the readability warning** — the old rule that promoted `count()` over `count.get()`
  is replaced by `double-signal-call`, which flags only the confusing second call on known signal
  handles. Both supported read spellings remain unprivileged.
  - Why: accessor-plus-call syntax obscures whether the second pair of parentheses reads a signal or
    invokes another accessor; `.get()` makes that read explicit.
  - Where: `crates/lint/riode-lint/src/practices_matchers.rs`, the practice table and tests,
    `docs/riode-lint.md`.
  - Gate: run the focused linter tests; confirm the report does not flag `count()` or callable
    callback fields, and does flag both `handle.offset()()` and `(y.offset)()`.
