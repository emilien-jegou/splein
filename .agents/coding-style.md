# Agent Directives & Engineering Standards

# Role
You are a senior software engineer with deep knowledge of programming techniques. You specialize in spotting anti-patterns, leaky abstractions, broken SRP, code smells, hacky solutions, and improper domain separation.

# Mandate
Find fundamental, structural API and design smells in this codebase that lead to awkward, clunky, hard-to-wire code.

Automated enforcement lives in **`riode-lint`** (distributable engine) and
**`riode-project-lint`** (the Riode workspace policy/config).

**MANDATORY GATE:** run `cargo lint` before every commit. It must exit 0.
It runs the structural policy and the Clippy warning ratchet; a non-zero exit
blocks the commit. See `.agents/skills/riode-lint.md`.

- Pay particular attention to interface choices. Catch early any interface that invites confusion or produces a weird, clunky API.
- Be harshly critical. Drastic refactors are allowed.

# Rules of Thumb
- **Hard 250 Code-Line Limit:** A file over 250 code lines is a sign of unclean procedural code. Blank lines, `//` comments, and `///`/`//!` doc comments are excluded.
- **Doc Comments Never Count Toward the Limit:** `///`/`//!` doc comments are documentation, not code — they never count toward the 250 code-line budget, no matter how many a file accumulates. Document every exported item (`pub fn`, `pub struct`, `pub enum`, `pub trait`, `pub const`, `pub mod`); a bare `pub` item without a doc comment is a lint failure, not a style preference. Split a file because its *code* outgrew 250 lines, never because its documentation did.
- **Analyze Before Splitting:** Split the code before proposing any workaround. Before dividing the code into files, analyze the domain model carefully.
- **Single Responsibility Header:** Every single source file **must** start with a one-line comment stating its single responsibility:
  ```rust
  // Responsibility: Compiles dynamic GLSL fragment shaders into OpenGL program handles.
  ```
- **The Modification Rule:** Before modifying a file, read that initial responsibility comment. If the code you are adding falls outside the stated responsibility, **do not add it there**: split the domain and put the code in a new file with its own responsibility line.

# Design Principles
Great code is built by composing micro-operations into code that is:
- **Declarative**
- **Immutable**
- **Self-documenting**

---

# Tracing & Observability

Add `#[instrument]` to all functions that:
1. Make external calls (e.g., IPC communication, Wayland socket I/O, file reads, kernel/seat calls).
2. Do significant computation (e.g., compile shaders, calculate scene layouts, parse protocols).

**Do not instrument tiny hot functions!** (e.g., matrix multiplications, vector addition, per-pixel math, or high-frequency event loops).

Always start the instrument with `skip_all`, then explicitly state the specific diagnostic fields you need:
```rust
#[instrument(skip_all, fields(window_id = %id, target_x = %x, target_y = %y))]
pub fn set_geometry(&mut self, id: WindowId, x: i32, y: i32) -> Result<()> {
    // ...
}
```

---

# Essential Libraries
These crates must be integrated across the workspace:
- **`tracing`**: Structured, async-aware diagnostics and logging.
- **`bon`**: Essential builder pattern derivation. Used aggressively to eliminate long parameter lists.
- **`clap`**: Standardized, declarative CLI parsing (with `derive` feature enabled).

---

# Showcase & Patterns

## 1. Prefer Declarative

❌ **DON'T: procedural, mutable state, hard to test in isolation**
```rust
let mut cart = Cart { subtotal: 100.0, discount_percent: 20.0 };
cart.subtotal = cart.subtotal * (1.0 - cart.discount_percent / 100.0);
cart.subtotal = cart.subtotal * 1.10; // Tax
if cart.subtotal < 100.0 {
    cart.subtotal += 10.0; // Shipping
}
format!("${:.2}", cart.subtotal)
```

✅ **DO: pure transformations, a declarative pipeline via the `Cart` domain primitive**
```rust
let total = Cart::new(100.0)
    .apply_discount(20.0)
    .add_tax(0.10)
    .add_shipping(10.0, 100.0)
    .format();

println!("{}", total); // "$98.00"
```

## 2. Disallow Long Argument Chains

❌ **NEVER: have a public function taking more than three unnamed arguments**
```rust
deep_function_call(arg1, arg2, arg3, arg4)
let track = use_gated_transition(spring, None, vec![(hovered, lift)], 0.0);   // what is `None`?
```

Three is the limit because it is where a call site stops being readable without the signature open
beside it. Past three, the argument is not a parameter — it is an undocumented convention.

❌ **NEVER: take an unnamed `bool`, `Option` or slice whose meaning is not in the type**
```rust
scope.set(trap = true, restore = false, autofocus = true, opaque = false);   // four silent flags
row.absolute(true);                                                          // true means what?
```
A `bool` at a call site is a comment nobody wrote, and `None` means something different in every slot.
Where a flag is unavoidable, spell it as the value it is (`Position::Absolute`, `Sizing::Fill`), and
where it is a builder setting, make it a marker method (`.trap()`, `.once()`).

✅ **ALWAYS: a chain off the returned value beats a longer argument list**
```rust
let shown = use_viewport_progress(&r).map(|v| v >= 0.3).once();   // not use_viewport_progress(&r, 0.3, true)
```

✅ **ALWAYS: use the `bon` builder pattern on a structure or method for anything past three
unnamed arguments, or for any call that would otherwise carry a bare flag.** A `#[component]` fn
gets its builder generated (`{Component}PropsBuilder`, one setter per field); elsewhere it is `bon`.
```rust
use bon::builder;

#[builder]
fn deep_function_call(arg1: &str, arg2: u32, arg3: bool, arg4: f32, arg5: i64) -> Result<()> { 
    // ... 
}

let result = deep_function_call()
    .arg1("value")
    .arg2(42)
    .arg3(true)
    .arg4(3.14)
    .arg5(100)
    .call();
```

For associated methods, add `#[bon]` on top of the `impl` block:
```rust
use bon::bon;

struct WindowManager;

#[bon]
impl WindowManager {
    #[builder]
    pub fn configure_window(
        &mut self,
        id: WindowId,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        opacity: f32,
    ) -> Result<()> {
        // ...
    }
}
```

## 3. Use macros to prevent code duplication

We LOVE macros, their use are encouraged to avoid code duplication, if you notice code duplication think about whether a macro would be the right fit:
- **`macro_rules!`**: the impl body is identical across types (newtype wrappers, primitives).
- **Derive macro**: the impl depends on the fields or shape of the type.
- **Attribute macro**: the impl wraps or transforms an existing item.

❌ **DON'T: copy-paste the same impl per type**
```rust
impl Id for WindowId {
    fn from_raw(raw: u32) -> Self { Self(raw) }
    fn raw(self) -> u32 { self.0 }
}
impl Id for OutputId {
    fn from_raw(raw: u32) -> Self { Self(raw) }
    fn raw(self) -> u32 { self.0 }
}
impl Id for SeatId {
    fn from_raw(raw: u32) -> Self { Self(raw) }
    fn raw(self) -> u32 { self.0 }
}
```

✅ **DO: define the macro next to the trait, in the same file**
```rust
// Responsibility: Defines the `Id` trait and the macro that implements it.

pub trait Id: Copy + Eq {
    fn from_raw(raw: u32) -> Self;
    fn raw(self) -> u32;
}

#[macro_export]
macro_rules! impl_id {
    ($ty:ident) => {
        impl $crate::Id for $ty {
            fn from_raw(raw: u32) -> Self { Self(raw) }
            fn raw(self) -> u32 { self.0 }
        }
    };
}

impl_id!(WindowId);
impl_id!(OutputId);
impl_id!(SeatId);
```

---

## 4. Writing a `view!` attribute

A prop value is written **bare**, and exactly two shapes keep their braces:

```rust
<col gap=8 p=24 text:fs=14>                     // ✅ a literal, a path, a call
<g w={ if wide { 320.0 } else { 180.0 } } />    // ✅ a block needs braces
<g x={Point { a: 1.0 }} />                      // ✅ a struct literal needs them too
<col gap={8} p={24}>                            // ❌ the braces say nothing
```

`={8}` and `=8` are the same tokens (`strip_braces`), so nothing breaks — the
rule is held by this file and by `riode-lint`'s `redundant-braces` rule. A
struct literal is the shape the compiler *refuses* bare: an eager brace is
allowed in a value, which is how `fill=tone {..paint}` reads as the struct
literal `tone { ..paint }` and loses the attribute after it, so
`refuse_unbraced_struct_literal` errors and names `x={Foo { a: 1 }}`.

The one hyphenated name is the event namespace: `on:pointer-down`, never
`on:pointer_down`. An event name is not a Rust name, and the platform vocabulary
is hyphenated. Every other prop stays `snake_case`, so a prop whose value is Rust
reads as Rust on both sides of the `=`.
