# Design tokens: the recipe (T1.15)

Riode has no theming system, by design. What it has is one mechanism —
`Context` + `Provider` — and a rule about what may ride it. This page is
the recipe; the plan (§T1.15) explicitly defers a token *system* until
the manifest work in §11.7 exists to build it on.

## The rule, stated once

> Only props with a prop-shaped surface can carry a token. A token is a
> **marker bound to a prop**, never a value a component body inspects.

So:

- **Colors, sizes, chains** — token-shaped. They land in props, which is
  where a theme belongs.
- **Lengths are a `const`** — `GAP: f32 = 12.0`. A spacing token is a
  number, not a prop; lengths cannot ride a context because a context
  delivers a *value at a prop site*, and a gap site wants a number the
  same way a literal would.
- **The read is lazy and marker-shaped** — `THEME.get()` returns a
  `Ctx` marker you bind into props or `.map()` over. A component body
  has no node yet, so the body must never *inspect* a token — only hand
  the marker onward.

## The recipe

```rust
use riode::prelude::*;

// One static identity per token family. `initContext!()` mints a unique
// CtxId per call site — a family is its static, never a runtime value.
static THEME: Context<Theme> = initContext!();

#[derive(Clone, Copy)]
struct Theme {
    ink: Color,
    muted: Color,
    accent: Color,
    gap: f32,
}

#[component]
fn App() -> impl IntoElement {
    // A signal the hook owns; `use_signal!` (keyed) when a subtree can reorder.
    let theme = use_signal(Theme {
        ink: Color::hex(0xF4F4F5),
        muted: Color::hex(0x9CA3AF),
        accent: Color::hex(0x6366F1),
        gap: 12.0,
    });
    view! {
        // One grant per family; nearest enclosing provider wins.
        <Provider grant={THEME.provide(theme)}>
            <Surface />
        </Provider>
    }
}
```

```rust
// Consuming: a marker bound straight into a prop.
#[component]
fn Surface(children: Children) -> impl IntoElement {
    view! {
        <row fill={THEME.get().map(|t| t.accent)} gap={THEME.get().map(|t| t.gap)}>
            {children}
        </row>
    }
}
```

## Live tokens

A token that moves is the same recipe with a signal inside the marker
chain — `THEME.get().map(|t| t.accent)` re-evaluates when the provided
signal changes, so dark/light switching is one write:

```rust
let dark = Signal::new(Rc::clone(&runtime), false);
let ink = dark.map(|d| if d { Color::hex(0xF4F4F5) } else { Color::hex(0x18181B) });
```

No `Theme`/`ThemeExt` tables, no variant selection, no per-widget token
resolution. That is the whole point: inject a struct through
`Provider` and stop. The real theming story — variant selection,
per-widget resolution, a studio that edits tokens — wants the §11.7
manifest underneath it first, and anything built here now would be
replaced by it.

## Anti-patterns

- **A context that carries a theme struct with methods** — the context
  carries data; behavior lives in the components that read it.
- **Reading a token eagerly in a component body** — the body has no
  node yet; bind the marker, don't unwrap it.
- **A spacing token as a `Signal<f32>` threaded through props by
  hand** — `gap_when(move || dense.get(), 8.0)` is the live form when a
  gap must actually move; the constant stays a constant otherwise.
