# clunky.md — what felt strange in the DSL, the API and the tree around them

An observation log, not a plan: the queue lives in `roadmap/documentation.md`, and the items marked
**queued** there are the ones a page cannot fix on its own. Everything else is noted so it is not
rediscovered page by page.

Two passes wrote this file. The first (2026-12-15) compiled every documentation page's example and
read every fence against the tree. The second (2026-12-16) went through the DSL itself — `view!`'s
grammar, the attribute vocabulary, `#[component]`, the hooks — looking for what a user writing an
app would expect and not find, and for what they would write and be told the wrong thing about. A
third pass the same day went back through the findings with the owner and settled several of them;
those entries say **Decided:** and the verdict, so the next reader does not re-argue them.

## The tags

| tag | means |
| --- | --- |
| 🐞 | **bug** — the tree contradicts its own contract: an error message, a doc comment, or a facade promise says one thing and the code does another. Fixing it is a defect fix, not a design debate. |
| ⚠️ | **unverified bug** — the shape is wrong in the source and I read it there, but I did not compile a probe to watch it fail. |
| 🕳️ | **hole** — something an app expects to be able to write, and cannot write at all. |
| 🌀 | **oddity** — it works exactly as built. The spelling misleads, or the ergonomics cost something the user will feel, and no page can smooth it over. |
| 💭 | **concept** — a model decision worth questioning. Not wrong; load-bearing, and strange enough that it should be argued for deliberately. |

## Ranked, worst first

| # | tag | what | the cost in one line |
| --- | --- | --- | --- |
| 1 | 🐞 | A slot takes a handle whose inner type is already the slot type, and the cells that bridge a source to a target are hand-written | `w={f32_signal}` works and `w={size_signal}` does not; `fill={paint_signal}` works and `fill={color_signal}` does not — same prop, same wrapper, opposite answer. |
| 2 | 🐞 | A component prop is a value evaluated at the call site | A one-shot body plus eager props means a prop that changes can produce no change at all — Solid's one-shot bodies without Solid's lazy getters. |
| 3 | 🐞 | `on:click={self.close}` is rewritten into `move \|_\| self.close()` | A value that reads as a value is a call. A field holding a closure is called instead of forwarded. |
| 4 | 🐞 | Every `#[component]` function takes a hidden `props_when` argument | `App::run(\|\| Page(PropsWhen::new()))` — the entry point of every app mints an implementation detail. |
| 5 | 🐞 | Paint and geometry grammar macros hardcode `::riode_primitives` | The facade's `__primitives` contract re-export is dead, and every app must depend on `riode-primitives` directly to write `fill="#fff"`. |
| 6 | 🕳️ | A styled paragraph is static | `<text>` refuses interpolation the moment a `<span>` appears. The only rich-text element is the only one that cannot be live. |
| 7 | 🕳️ | A `{expr}` child of `<text>` requires exactly `String` | Nine pages wrote a signal, a number or an `Option` and got "expected `String`". |
| 8 | 🐞 | The `<span>` diagnostic names four of the six attributes it accepts | `on:click` and `selection` are legal and unmentionable. |
| 9 | 🐞 | The `<for>` diagnostic points at a `<Group>` tag | No such tag exists; the element is `<g>`, `<col>` or `<row>`. |
| 10 | 🕳️ | `use_clipboard` and `use_window_size` are public but not in the prelude | Every other hook is; these two need `riode::reactive::…`. |
| 11 | 🕳️ | The toolkit hooks are split by a redundant runtime parameter | Eleven take `Rc<RefCell<ReactiveRuntime>>`, nine take nothing, `use_runtime()` exists. Copy-paste works for half of them. |
| 12 | 🕳️ | The `on:` namespace has no `input`, `change`, `submit` or `scroll` | The one editable control spells its handler `on_input`, takes a closure, and cannot cancel. |
| 13 | 🌀 | `prop=[…]` is a Rust array: homogeneous, so a chain slot has no literal | `surface=[Fill::solid(…), Blur::new(8)]` cannot typecheck in any spelling — and two pages teach it. |
| 14 | 🌀 | Three naming regimes for one vocabulary: builtin props take both spellings, named props only snake, `on:` members kebab by lint | Nothing enforces the kebab doctrine the schema itself states. |
| 15 | 🌀 | `<for>` keys are `format!`-ed strings | `key={.id}` allocates a `String` per row per rebuild and needs `Display`; `key={item.id}` means "call `item.id`". |
| 16 | 🌀 | `<for>` destructures only `x` or `(i, x)` | A list of records binds the record; no `Item { id, .. }` pattern. |
| 17 | 🌀 | The `text:` namespace repeats its own name for one row | `<g text:text_shadow=…>` doubles the word while `text:shadow` is refused. |
| 18 | 🕳️ | `#[component]`'s dispatch macro lives at crate root | Two `Card`s in two modules collide crate-wide, and path-qualified tags are refused, so there is no way out. |
| 19 | 🌀 | An element and a component are one concept with two constructors | Both end at `Element`; what actually differs is liveness and hook scope, decided by which macro built the builder. |
| 20 | 🌀 | Three doors for a conditional child, and the tag ones are legacy | Rust `if`/`match` already work between children and lower to the same node the tags build. |
| 21 | 🌀 | `#[axe]`, the injected `axes` parameter, and `axes=` at a call site | One word in three positions, spelled two ways. |
| 22 | 🌀 | `<g col>` is a direction flag; `<col>` is a tag | Two spellings of the same thing, one of them an attribute — one use in the whole tree. |
| 23 | 🌀 | Two spellings for every event, forever | `on:click` and `on_click` both reach the setter; a retired name elsewhere is a hard error. |
| 24 | 🌀 | `src`, `source` and `graphic` all reach one slot | Three names, no canonical one, and a literal `src` has a different lifecycle from an expression. |
| 25 | 🌀 | A component's name is also a struct, with a `_riode_build: ()` field | The name is taken in the type namespace; the dummy field exists to force a braced struct. |
| 26 | 🌀 | A component's identity is `file!() :: name` | Moving a component to another file renames it and resets its hook slots. |
| 27 | 🌀 | A third-party lowercase tag's string attribute needs `const fn __parse_<method>` | The extension story has an unstated codegen contract; a plain `&str` prop cannot be written. |
| 28 | 🌀 | `computed` rides the prelude twice, as macro and as function | `computed(…)` and `signal.map(…)` return different types and both are called `computed`. |
| 29 | 🌀 | `when`, `axes`, `key`, `attach`, `surface_opt` are reserved words | An app cannot name a prop any of them, and nothing says so. `surface_opt` is a reconciler internal exposed as an attribute row. |
| 30 | 🌀 | `fw` is a raw `u16` while every other scalar is a newtype | `<text fs=13>` takes `Px`; `<text fw=600>` takes an integer. |
| 31 | 🌀 | A bare attribute lowers to `true` whatever the setter wants | `<text wrap>` becomes `.wrap(true)` and the error is about `bool`. |
| 32 | 🌀 | `_at` means a directory, a root, a source and an index | Four hooks, four meanings, one suffix. |
| 33 | 🌀 | A conditional attribute works for some props and is a compile error for the rest | `if @hovered { w=320 }` and `gap=12` compile; `role="button"` and `hit_test="opaque"` are refused — the difference is a schema flag. |
| 34 | 🌀 | Six bound families for one "give this prop a value" gesture | Three props of one inspector row need three different spellings, and only one of them can be live. |
| 35 | 🌀 | Five types for one length, and the sides take the only one with no liveness | `p=8` is `Padding`, `pt=4` is `Px`, `w=8` is `Sizing`. |
| 36 | 🐞 | A conditional prop on a component tag never reaches the prop: required panics, optional silently yields `None` | `<Comp if @x { opt="hi" } />` cannot become `Some("hi")` — the write lands in a `PropsWhen` bag that the body applies to its box. |
| 37 | 🐞 | The exposed-attribute channel is written and never read | `.expose(name, value)` fills `GroupDef.exposed_attributes`, `read::<T>()` has zero callers, and conditions inline the caller's expression instead. |

Everything below is the long form. The rest of the file keeps the 2026-12-15 pass and the items it
found, now tagged the same way.

---

## Values and dynamism

🐞 **The handle impls are generic over the slot type; the value impls are per source — so the two
halves do not compose.** `IntoPropValue<T> for Signal<T>` is one generic impl, and it is why
`opacity={signal}` works. `IntoPropValue<Paint>` is written by hand for `Paint`, `Color`, `Gradient`
and `u32`. Rust does not chain, so a wrapper around a *source* never reaches a slot declared as the
*target*:

```rust
<g fill=0x1C1C22 />                                  // u32 → Paint          ✓ (value, per source)
<g fill={Color::rgb(28, 28, 34)} />                  // Color → Paint        ✓
<g fill={paint_signal} />                            // Signal<Paint>        ✓ (handle, per slot)
<g fill={color_signal} />                            // Signal<Color>        ✗
<g fill={computed(move || Color::rgb(28,28,34))} />   // Computed<Color>      ✗
<g w={f32_signal} />                                 // Signal<f32>          ✓ — hand-written
<g w={size_signal} />                                // Signal<Size>         ✗
```

The conversion is a matrix of *sources* against *slot types*, and every cell in it is a hand-written
impl: `Signal<f32> → Sizing` exists because someone needed it, `Signal<Size> → Sizing` does not
although `Size → Sizing` does. That is the same defect as the two trait names, one dimension further
out — and the `U: From<T>` shape in the proposal deletes the matrix by deriving every cell from the
`From` impl the types already carry.

🌀 **`Paint`, `Fill` and `Solid` are three different things, and only the least useful is in the
prelude.** The enum a paint *is* is `Paint { Solid(Color), Gradient(Gradient), List(Vec<Paint>) }`; the
stage the `fill` prop configures is `Fill` (`#[prop(name = fill, ctor = paint, args = Paint)]`); and
`Solid` — `foundation::solid::Solid`, exported by the prelude — is "A flat colour, as a `Pass`": the
engine's own fallback material for the *selection band*. So the prelude offers a name that reads as
"a solid colour" and is a selection pass, while neither the paint value nor the fill stage has a
public path at all:

```rust
<g fill={Solid::new(0x1C1C22)} />   // Solid is in the prelude; the slot wants Paint — refused
<g fill={Fill::solid(0x1C1C22)} />  // what two pages teach; `Fill` is not nameable from riode::
<g fill="#1C1C22" />                // the spelling that works, and the only one a user needs
```

🌀 **Nothing in the paint vocabulary requires the word "solid".** The grammar is a colour, a
`linear-gradient(…)`/`radial-gradient(…)` function, or a comma-separated list in paint order — there
is no `solid` keyword, because a bare colour already means one and that is what CSS teaches:

```rust
<g fill="#101014" />                                       // one flat colour
<g fill="linear-gradient(90deg, #101014, #1C1C22)" />      // a gradient
<g fill="#101014, linear-gradient(90deg, #101014, #fff)" /> // a list, painted in order
```

The `fill`/`paint`/`Solid`/`Fill` pile is engine vocabulary leaking into an attribute that needs one
word: the value, and a name for it in the prelude.

🌀 **A paint list is a `Vec<Paint>`, so the grammar has a list form and Rust does not.** `Paint::List`
exists and the comma spelling fills it, but the same list written as a value needs
`Chain::empty().with_pass(a).with_pass(b)` or `Chain::from_boxes(vec![Box::new(a) as Box<dyn Pass>,
…])`, because an array literal is homogeneous. `Chain::collect([a, b])` does not help — it takes one
`P: Pass` for every element. See **Decided** under the grammar section for the `prop=[…]` door this
closes.

🌀 **`computed(…)` and `signal.map(…)` are not interchangeable, and nothing says so.** `computed`
yields `Prop<T>`, `map` yields `Computed<T>`, and a prop's bound decides which it accepts:

```rust
<g w={open.map(|o| if o { 320.0 } else { 0.0 })} />   // Computed<f32> — accepted
<g w={computed(move || 320.0)} />                     // Prop<f32> — refused by IntoProp<Sizing>
```

`IntoProp<Sizing>` is implemented for `Sizing`, `Size`, `f32`, `Signal<f32>` and `Computed<f32>` —
which is why `map` works and `computed` does not. The prelude also exports both spellings of the
name — `pub use crate::computed;` (the macro) and `computed` again through `reactive` — so a reader
has one word for two types.

🌀 **Every prop is live except the colour ones, and "live" has its own short list of accepted
sources.** A size can be live; a colour cannot; and even a size only through the two types that
happen to have an impl:

```rust
<g w={width} />                    // width: Signal<f32>            ✓
<g w={prop_from_computed()} />     // Prop<f32>                     ✗ not an IntoProp<Sizing>
<g w={THEME.get().map(|t| t.panel_w)} />   // Ctx<f32>              ✗ not an IntoProp<Sizing>
<g fill={bg} />                    // bg: Ctx<Color>                ✗ nothing wraps a paint
```

`IntoProp<T>` is implemented for `Prop<T>`, `Signal<T>`, `Computed<T>` and `Ctx<T>` as a family — so
`Ctx<String>` and `Ctx<f32>` are fine everywhere a `String` or an `f32` is accepted — but `Sizing`
and `Paint` are newtypes that received a short, hand-written list instead, and neither list crosses
from a source type to the slot (see the matrix above). The article on context has the example that
proves it: a `Ctx<Color>` has nowhere to go.

🌀 **Accessibility is dynamic nowhere.** `role` takes `Role`, `label` takes `impl Into<String>`,
`tab_index` takes `i32`. A box whose role or name changes with state — the one case a screen reader
must be told about — has no spelling:

```rust
<g role={computed(move || if open { Role::Button } else { Role::Group })} />   // refused
```

🌀 **`surface=[a, b]` looked like a list and is an array.** A page taught `surface={[Fill::solid(…),
Blur::new(8)]}`; Rust arrays are homogeneous, so it cannot typecheck, and `surface` takes
`IntoProp<Chain>`, a live slot whose value is a chain of *different* stages. What the page meant is
the `.with_pass(…)` builder or the `fill=`/`blur=` append order; what it wrote is unteachable.

🌀 **`surface`, `underlay`, `composite` and `after_children` are decisions that did not reach the
table.** `roadmap/dsl.md` records them as "aliases and builder paths, untaught on `<g>`" — but the
schema lists every one as `BUILTIN | LITERAL`, so `<g surface=…>` compiles, and `surface_opt` — a
reconciler-internal `Option<Chain>` setter — is a table row too. `material`/`overlay`/`effect` are
the ones that were actually retired, and they fail loudly. **Decided:** the aliases go. A decision
recorded in a roadmap file and not in the schema is a decision the macro overrules.

🌀 **`mask` needs two types for one prop.** `mask={MaskBox::new(24).feather(8)}` (what the page taught)
is wrong; it is `mask={Mask::new(MaskBox::new(24.0).feather(8.0))}`. A wrapper whose only job is to
be the prop's type is a wrapper a reader will get wrong.

🌀 **`src` reaches one slot under three names, and a literal is not embedded.** `src`, `source` and
`graphic` all land on the same setter. A *string literal* goes through `bake_src!`, which at compile
time resolves the path, decodes the header for its size and registers an `ImageTask` with maio,
emitting `load_asset(<id>, w, h, "target/assets")`; the bytes load from `target/assets/<id>` at run
time, and a missing file is a warning plus a placeholder rather than a build error. **Decided:** keep
`src`, drop the two aliases. Nothing in the tree uses them.

🌀 **A bare attribute lowers to `true`, whatever the setter wants.** `<text wrap>` becomes
`.wrap(true)`; the setter takes `Into<TextWrap>`, and the error is about `bool` not converting. A
flag on a non-bool prop should say "this prop takes a value" instead.

🌀 **`fw` is a raw `u16` and everything else is a newtype.** `<text fs=13>` reaches
`fs(impl Into<Px>)`; `<text fw=600>` reaches `fw(u16)`. A weight is the one scalar with no unit and
no grammar, in a vocabulary where every other scalar has both.

🌀 **`when`, `axes`, `key`, `attach`, `surface_opt` are reserved on a box.** They are read before the
prop path (`scan_attributes` handles `when` and `axes` first, `key` is a builtin row), so an app
cannot define a component prop with any of those names — and the error it gets is about the
attribute, not about the reservation.

## One prop, one trait — **Proposed**

The behaviour is enforced weirdly because the trait is written twice. `IntoProp<T>` and
`IntoPropValue<T>` are the same trait: the same method shape, both returning `Prop<T>`, both
implemented for `Prop<T>`, `Signal<T>`, `Computed<T>` and `Ctx<T>`, 29 impls against 23, and the two
impl macros emit both side by side (`impl_display_prop!` writes each twice). They diverge only in the
domain types, so "does this prop accept a signal" is answered by which impl list its author
remembered — `w` takes `IntoProp<Sizing>` (and so accepts `Signal<f32>`), `fill` takes
`IntoPropValue<Paint>` (and so accepts nothing wrapped). Three leaks sit around the pair: leaf setters
take `impl Into<Color>`/`Into<Px>`/`Into<String>` and have no liveness at all, component setters
`.evaluate()` the moment they are handed a value, and the grammar macros emit `IntoPropValue`.

The shape that makes the answer vacuous — one trait, three generics, and no per-slot impl to forget:

```rust
pub trait IntoProp<T> { fn into_prop(self) -> Prop<T>; }

impl<T> IntoProp<T> for T                                  { … Prop::Static(self) }   // a value: read once
impl<T, U> IntoProp<U> for Signal<T>   where T: Into<U> + Clone + 'static { … }         // a handle: live
impl<T, U> IntoProp<U> for Computed<T> where T: Into<U> + Clone + 'static { … }
impl<T, U> IntoProp<U> for Ctx<T>      where T: Into<U> + Clone + 'static { … }
impl<T> IntoProp<T> for Prop<T>                            { self }
```

The domain conversions then stop being prop-layer work: they are the `From` impls the types already
carry — `From<f32>/From<Size>/From<i32> for Sizing`, `From<Color>/From<Gradient>/From<&str> for Paint`.
So `fill={theme.bg}` where `theme.bg: Signal<Color>` compiles because `Paint: From<Color>`, with no
new impl and nothing to remember. A slot *cannot* be missing its handle conversion, because there is
no per-slot conversion any more.

What a setter becomes:

```rust
pub fn w(mut self, v: impl IntoProp<Sizing>) -> Self { self.w = v.into_prop(); self }   // stores Prop<Sizing>
pub fn fill(mut self, v: impl IntoProp<Paint>) -> Self { … }
pub fn role(mut self, v: impl IntoProp<Role>) -> Self { … }
```

`Prop::Static` is the value-read-once case; `Prop::Dynamic`/`Prop::Context` is the live one. The two
halves of the rule the owner stated are therefore the two enum variants, and nothing else chooses:
a raw value cannot be mistaken for a binding and a binding cannot silently become a value.

The macro then chooses nothing. One `#out.#method(#value)` covers every family — no per-family bound
selection, no `IntoPropValue` branch, no grammar path deciding the bound, because the grammar macro
returns a `Prop<T>` (as it already does for a holed literal) like any other source. And the table can
enforce it instead of documenting it: the schema row already carries the name, the setter and the
flags, so the setter can be generated from the row, and one compile-time assertion per row —
`const _: () = assert_accepts::<Signal<Slot>, Slot>();` — fails the build if a setter takes a concrete
value.

`Option` keeps both meanings unchanged: a slot of `Option<T>` accepts `impl IntoProp<Option<T>>`, and
`Prop<Option<T>>` stays the dynamically-absent case.

**The parameter type is the contract, and the body never converts.** A component body runs once, so a
`Prop` in the props struct is necessary but not sufficient: the component **passes**, it does not
read. The child slot already does the rest, because a container's run is
`&mut dyn FnMut(Prop<String>) -> Element` — every text child is stored as a `Prop<String>` and read
per frame. So the signature alone decides liveness, and the body is identical in both cases:

```rust
#[component]
fn Card(label: Signal<String>) -> impl IntoElement {
    view! { <g>{label}</g> }          // live: the child slot holds the binding, not the string
}

#[component]
fn Badge(label: String) -> impl IntoElement {
    view! { <g>{label}</g> }          // static: a value is a `Prop::Static`
}

#[component]
fn Themed(accent: Ctx<Color>) -> impl IntoElement {
    view! { <g fill={accent} /> }     // the one source the slots do not carry yet — see below
}
```

`IntoSplice` already carries four of these: `String` and `&'static str` splice a static run,
`Prop<String>` splices itself, and `Signal<T: Display>`/`Computed<T: Display>` splice
`map(to_string).into_prop()` — a reactive run, not a snapshot (`dsl/splice.rs`). `evaluate()` therefore
has no place in a component body: it is the one spelling that turns a binding into a photograph, it
looks like the live version, and the only reason to want it is a `if`/`match` that should be a child
segment instead.

**The two gaps that stop this from being the whole story.** A `Ctx<T>` is not in the child list (nor in
the paint slot), so the theme case — the one every app writes — is the one that fails. And the
generated component setter takes `impl Into<T>`, so a `Prop<String>` parameter accepts a `Prop<String>`
and nothing else: `label="hi"` does not compile. `impl IntoProp<T>` fixes the second and makes the
parameter type a declaration of *sources* rather than of one type.

**Why the child list is hand-written, and what replaces it.** `IntoSplice` is not generic over text
sources for a stated reason: `impl<T: IntoElement> IntoSplice for T` is the element blanket, and a
blanket over `IntoProp<String>` beside it cannot be proven disjoint — "two local traits, no way to
prove a future type implements only one". The answer is the same move as this section's: **one
`Child`** (`Element` | `Text(Prop<String>)` | `List`), a single `impl<T: Into<Child>> IntoSplice for T`,
and one `From` impl per source on `Child`. Then the list disappears, `Ctx`, `Option`, `Signal<T>` and
`Vec<T>` compose through the same conversion, and the child slot and the prop slot are one design
instead of two parallel enumerations.

**Cost.** Delete `IntoPropValue` (23 impls, plus every signature that names it); delete the identity
half of `IntoProp` (the value blanket covers it); turn the leaf `impl Into<X>` setters into
`impl IntoProp<X>`; drop the eager `.evaluate()`/`.into()` in the generated component setters; replace
`IntoSplice`'s text list with `Child`. It is wide and mechanical, and it removes code rather than
adding it.

## What one slot opens elsewhere

If the slot is one type and every source converts into it, five other enumerations in the same
surface have no reason to exist. Each is listed with what it costs at a call site today.

🌀 **Six bound families for one idea.** Every setter in `GroupElement` was written by hand, so the
same "give this prop a value" gesture has six shapes:

| bound | setters | live? | literal? |
| --- | --- | --- | --- |
| `impl IntoPropValue<X>` | `fill`, `opacity`, `shadow`, `stroke`, `filter`, `blend`, `prop` | yes, per slot | via grammar |
| `impl Into<X>` | `p`, `m`, `gap`, `items`, `justify`, `place`, `position`, `anchor`, `cols`, `flow_wrap` | no | via grammar |
| `impl Px` | `pt`/`pl`/`pr`/`pb`, `px`/`py`, `mt`…`my`, `min_w`/`max_w`, `min_h`/`max_h`, `gap_x`/`gap_y`, `grow`, `fs` | **no** | no |
| `bool` | `absolute`, `clip`, `clip_x`, `clip_y`, `disabled`, `isolate_children`, `is_overlay`, `scrollable`, `reserve` | no | bare |
| `X` bare | `hit_test(HitTest)`, `cursor(CursorIcon)`, `axis(ScrollAxis)`, `scroll(ScrollAxis)`, `overscroll(f32)`, `drag(DragSpec)` | no | via grammar |
| `impl Fn() -> bool` + value | the 43 `*_when` twins | the value is | no |

```rust
// one row of an inspector, six props, three answers
<g w={width} />          // ✓ Signal<f32>
<g min_w={width} />      // ✗ impl Px
<g p={pad} />            // ✗ Into<Padding>
<g gap={gap} />          // ✗ Into<Gap>
<g fill={bg} />          // ✗ unless bg: Signal<Paint>
<g hit_test={ht} />      // ✗ HitTest, bare
<g disabled={off} />     // ✗ bool, bare
```

After the proposal: one bound, `impl IntoProp<Slot>`, on all of them.

🌀 **A conditional attribute is a per-prop opt-in that the user cannot see.** `if @hovered { … }` works
only for a prop the schema flags `CONDITIONAL` — `w`, `h`, `gap`, `p`, `m`, `x`, `y`, `z`,
`transform`, `visible`, `clip`, `anchor`, `position`, `aspect_ratio`, the axis flags — and is a
compile error for everything else:

```rust
<g if @hovered { w=320 } />               // ✓ w is a CONDITIONAL row, and `w_when` exists
<g if @hovered { gap=12 } />              // ✓ likewise
<g if @hovered { role="button" } />       // ✗ "this element target does not support the conditional assignment"
<g if @hovered { hit_test="opaque" } />   // ✗ the same sentence
```

Two props of one hover state compile and two do not, and the difference is a flag in the property
table — `CONDITIONAL` — that nothing in the DSL surfaces. The 43 `*_when` setters are the same
enumeration on the builder side, kept in step by hand; a component gets a *fourth* mechanism for the
same thing (`props_when` and the `PropsWhen` bag); and the paint props do not take either branch
(they route through the named-prop path, which needs a marker type named after the attribute). One
combinator — a condition folded into the value — replaces all of them: `w={value.when(hovered)}`.

🌀 **Three write paths per prop, four for a component.** `x(v)`, `x_when(cond, v)`, and
`prop::<X>(v)` exist for the same slot, and `prop_dynamic::<X>(args)` is the live twin of `prop` — the
generic door is the one that takes a *value*:

```rust
<g w=320 />                                   // the bespoke setter
<g if @hovered { w=320 } />                    // its _when twin
<g w={HoverWidth { … }} />                     // prop::<HoverWidth>, a named GroupViewProp
```

🌀 **Five types for one length, and the least live one is the most used.** `w`/`h` take
`IntoProp<Sizing>`; `p` takes `Into<Padding>`, `m` `Into<Margin>`, `gap` `Into<Gap>`; the individual
sides, the min/max pair and both axes of `gap` take `impl Px` — a trait that returns `f32`, so it has
no string grammar and no liveness at all. Plus `Size`, `Outsets` and `Edges` in the foundation for the
same idea:

```rust
<g p=8 pt=4 />            // Padding, then Px — two types for the same number, one of them live-able
<g gap=6 gap_x=6 />       // Gap, then Px
<g w=8 min_w=8 max_w=8 /> // Sizing, then Px, then Px
```

One `Len` with `From<f32>/From<i32>/From<&str>/From<Size>` and `IntoProp<Len>` on every one of them
collapses the five into the slot the proposal already needs.

🌀 **The same attribute name is a different type per tag.** `fill` is a `Paint` on `<g>` (via the
`Fill` stage) and a plain `Color` on `<vec>`, whose setter is `fill(impl Into<Color>)`. So
`fill="linear-gradient(…)"` is a `<g>` spelling and a `<vec>` error, and `fill={paint}` is a `<vec>`
error:

```rust
<g fill="linear-gradient(90deg, #fff, #000)" />   // ✓
<vec fill="linear-gradient(90deg, #fff, #000)" /> // ✗ `Color`, not `Paint`
<vec fill="#fff" />                               // ✓ — and this is where a reader learns nothing
```

🌀 **A handler has three contracts.** An `on:` setter takes `impl Fn(&Event) -> impl Into<Propagation>`
and can stop the event; `Handler<T>` exists in `input` and no setter takes it; the text element's
`on_input` takes `impl Fn(&str)` and returns nothing. With `IntoProp<Handler<T>>` a handler becomes a
value that can itself be a binding, and the return type is one.

🌀 **A child is four doors.** `impl<T: IntoElement> IntoSplice for T`, the text list, `Vec<Element>`,
`child_segments(Vec<ChildSegment>)` and `children_of(impl Fn() -> Vec<Element>)` — five paths to the
same slot, and the component/leaf split (`Vec<Element>` for a component, segments for a container) is
the same dual dispatch as the props. One `Child` and one `IntoSplice` collapses them.

🌀 **`attach` is a third door into an element.** Props and children are the two obvious ways in;
`attach<B: Behavior>(b)` mutates the finished `GroupElement` and is how gestures and drag are wired.
It is a good mechanism with no name in the vocabulary — nothing tells a reader that an element has
three entry points, not two.

## The prop grammar

🌀 **Three naming regimes, and only one of them is enforced.** The vocabulary a user writes has three
classes of name, each with its own rule:

- a **builtin prop** (`max_lines`, `tab_index`, `hit_test`, `scroll_offset_x`) is lowered through
  `plain_method`, which maps `-` to `_`, so `max_lines=` and `max-lines=` are the same attribute and
  nothing chooses between them;
- a **named or marker prop** (`text_shadow`, every component argument) must match `is_prop_name` —
  `[a-z][a-z0-9_]*` — so a hyphen is *refused*, and the marker name is built with
  `format_ident!("{}", key)`, which would panic on one;
- an **`on:` member** is kebab by doctrine and the only place the doctrine is checked:
  `riode-lint/src/elements.rs::underscore_event_sites` warns on `on:pointer_down`, with the practice
  "the event name is kebab-case".

The schema itself states the rule in prose — "an event name is not a Rust name; the vocabulary it
belongs to (ARIA, CSS, DOM events) is hyphenated" — and applies it to nineteen names out of a
hundred. The docs teach the snake spelling everywhere (`max_lines=`, `tab_index=`, `selection_fill=`,
`text_shadow=`, `bind_ref=`, `font_family=`, `scroll_offset_x=`, `layout_motion=`, `hit_test=`,
`isolate_children=`, …), so the taught spelling and the enforced spelling disagree. **Decided: kebab
is the spelling.** That means `is_prop_name` accepts and normalizes a hyphen before the marker is
built, a lint rule generalizes `underscore_event_sites` to every prop name in a view, and the ~20
names and their fences are renamed.

🌀 **`text_shadow` is two words that should be one word and a hyphen.** The table row is
`text_text_shadow` — the namespace prefix plus a name that already carries it — so the attribute is
`<text text_shadow=…>` and the container's is `<g text:text_shadow=…>`, the only member of its own
namespace that doubles the word:

```rust
<text text_shadow="0 4 8 #000" />       // the leaf
<g text:text_shadow="0 4 8 #000" />     // the container — member `text_shadow` → row `text_text_shadow`
<g text:shadow="0 4 8 #000" />          // refused: there is no row `text_shadow`
```

**Decided:** `<text glyph-shadow="0 4 8 #000">`, and the container member becomes
`text:glyph-shadow`. The doubled word disappears with the rename, and the shadow reads as what it is
— a glyph subsystem, not a layer chain, which `roadmap/dsl.md` already says in prose.

🌀 **`max_lines` should be `max-lines`,** and every other snake prop with it. Same decision as the
three regimes above; noted separately because this is the page-facing half.

🌀 **Two spellings for every event, and no sunset.** `on:click` is the convention; `on_click` is
legal forever because `is_flat_member` recognises it. The tree is otherwise ruthless about retired
spellings — `material`/`overlay`/`effect` hard-error with "the painted slot is `fill=`" — so the
handler namespace is the one place an old spelling never dies. **Decided:** remove the flat form. It
is 14 in-tree sites (one of them `scroll/gesture.rs`), and this project is in alpha: a retired name
is deleted, not deprecated.

🌀 **`on:key` is the key-down event and `on:key-up` is the up event.** The pair looks like it should
be `on:key-down`/`on:key-up`. It is not, and the member list is the only place to learn it. **Decided:**
rename `on:key` to `on:key-down`; a pair that differs by one suffix should differ by the suffix.

🌀 **`<g col>` and `<col>` are the same axis stated two ways.** `col` and `row` are `AXIS` rows with
no value (`.col()`), so a `<g>` can state its axis as an attribute:

```rust
<g col gap=8> … </g>     // a column, spelled as an attribute
<col gap=8> … </col>     // the same box, spelled as a tag
```

`<col col>` is refused with a good message, which is the tell that the two overlap on purpose, and
`reject_flow` carries a conditional-axis carve-out that exists only for these two rows. There is
**one** attribute use in the whole tree, and it is `02Group.mdx:54` teaching the door. **Decided:**
remove the rows and the carve-out; the tags are the axis.

🌀 **`<text>` has two vocabularies and `<g>` has the other half.** `color`, `wrap`, `max_lines` on
the leaf; `text:color`, `text:wrap`, `text:max_lines` on the container. Correct by construction —
the leaf styles itself, the container styles its anonymous runs — and every page that shows both
mixes them. **The passthrough is deliberate:** a `<g>` owns the text it contains, so `<g>"123"</g>`
is a run with the container's typography and `<g><text>"123"</text></g>` is a box around a leaf.
That is a feature, it is less verbose, and the docs must say so instead of demonstrating the wrapper
form — which is what `text-child-shorthand` currently warns against.

🌀 **`<text>` runs two mechanisms and the reader cannot tell.** A name starting with `text_` is a
"named prop" and goes through the marker path (`prop::<text::props::text_shadow>`); every other name
goes through the plain setter on the element. Both work; only one is documented as a mechanism.

## Components and tags

🐞 **A component prop is a value, and that is the one thing a prop must not be.** The generated
setters take `impl Into<T>` for one shape and `impl IntoPropValue<T>` for numbers, and *evaluate
immediately* into the props struct — and the body is a `FnOnce` that `enter_scope` runs exactly once
(no tracking, no re-run). So a prop is a snapshot, and a component rebuilds only when whatever called
it re-runs, i.e. a `<for>`/`<if>` segment or the root:

```rust
#[component]
fn Card(label: String, w: f32) -> impl IntoElement { … }

<Card label={name} />   // error: a `Prop<String>` is not a `String`
<Card w={live} />       // compiles — and stores `live`'s value at build time
<Card w={live} />       // if the argument is `Signal<f32>`: works, when the body writes <g w={w}/>
```

The model to copy is Solid's, and it is one line: **a component body runs once, and every dynamic
expression inside it is its own computation.** Solid gets that by handing every component a props
object of getters — `props.count` re-reads on each access, so the read is where the subscription
lives; that is also why destructuring props breaks reactivity there and why `splitProps` exists.
This tree already has the one-shot body and the fine-grained element prop; it is missing only the
getter, and it already owns the type: `Prop<T>` is `Dynamic(Rc<dyn Fn() -> T>)`. Storing the prop
instead of its value gives the same shape as Solid — and, unlike Solid, makes the mistake
impossible rather than documented.

**The invariant to hold:** changing a prop always has an effect. For a component that means the
setter stores a `Prop<T>` (not `T`) and the body reads it; for a number that means refusing a
`Signal` if the value is meant to be a constant. Today the *type* decides, silently.

🌀 **`#[component]` puts its dispatch macro at crate root.** `#[macro_export] macro_rules! Page_attr`
means two components named `Card` in two modules collide crate-wide, and `<module::Card>` is refused
outright ("path-qualified component tags are not supported"), so there is no way around it. A
documentation gate cannot compile sixty pages that each open with `Page` without renaming every
page's items.

🌀 **An element and a component are one concept with two constructors.** Both end at
`Element(Rc<dyn ElementNode>)`, and both lower to "a builder, its setters, and children":

| | lowercase tag | capital tag |
| --- | --- | --- |
| builder | `elements::<tag>::build()` | `CardProps::builder()` (macro-generated) |
| props | `Prop<T>`, read per frame | values, evaluated at the call site |
| hook scope | none | `component_scope_named` (scope, panic boundary, manifest) |
| attribute dispatch | none | `Card_attr!`, at crate root |

So the casing rule is not choosing between two *concepts*; it is choosing between two *generators*,
and what actually differs — liveness and hook scope — is invisible at the call site. Two more facts
point the same way: the `Component` trait (`render(self) -> Element`) exists, but a hand-written
`impl Component` cannot be used as a tag (the tag path needs the generated `*Props`), and `component()`
the constructor is shadowed in the prelude by `#[component]` the macro.

**Decided: one concept.** A tag is a builder with a props type; liveness is a property of the props
type, not of the casing. That disposes of the capital-letter rule, the crate-root `_attr`, the
path-qualified refusal, and the `<Group>`-shaped diagnostics in one move, and it makes the component
props fix above the *default* rather than a special case.

🌀 **`#[axe]`, the `axes` parameter and `axes=` are one word in three positions.** An argument marked
`#[axe]` declares axis vocabulary and vanishes from the signature; the wrapper then threads an
implicit `axes: Axes`; a call site binds one with `axes=handle` when a component shares its mask with
its box. `#[component(axes(...))]` was the older annotation and is already gone (`parse_scope_arg`
accepts only `name` and `scope`). **Decided:** one word. `axes` is the one that fits all three positions — `#[axes]` declares, `axes`
is the injected handle, `axes=` binds — and the singular is the only survivor of the old spelling, so
it is also the one to rename.

🌀 **The component's name is also a type, and that type has a dummy field.** `#[component]` emits
`pub struct Card { _riode_build: () }` beside `pub fn Card(props_when: PropsWhen)`. The struct exists
so `<Card>` resolves — the tag is a path to a type, and `::build(…)` is called on it — and the field
exists only to make it a braced struct rather than a unit one. The consequence a user meets: the
component's name is taken in the type namespace, so a `Card` type of their own is a collision with a
message about nothing they wrote.

🌀 **A component's identity is its file path.** The default instance name is
`concat!(file!(), "::", stringify!(Card))`. Moving a component between files changes what it is:
hook slots keyed by identity start over, and the devtools show a new name. `#[component(name = "…")]`
exists to pin it, and nothing makes that the default.

🌀 **A component argument cannot be `impl Trait`.** It is a props-struct field, so `impl Fn()` produces
five errors at once. The real prop for a callback is `Handler<T>`, with `.invoke(info)` returning
`Propagation` — invisible on the site until this pass, and still only mentioned where it is used.

🌀 **The `children` argument is magic by name.** A component takes children by naming an argument
`children`; every other argument is an attribute. A second slot — a header, a footer — has no
spelling at all, so the only way to pass two element-shaped arguments is two `Element` props.

🌀 **`@name` is an attribute, not an argument.** `<g @hovered=hover … if @hovered { … }>` is the whole
spelling, and `fn Card(@hovered: bool)` is a diagnostic about parameter names rather than the rule.
Two pages wrote the parameter form.

🌀 **One root, and a control node is not a root.** `view!` refuses several roots and refuses
`if`/`match`/`for` at a component's root. Sixteen pages opened with one or the other. The rules are
good; the fact that sixteen hand-written pages got them wrong suggests the wrapper could be implied
by the macro.

🌀 **A third-party lowercase tag's string attribute needs a `const fn`.** For a non-builtin tag, a
string literal is lowered to `const { Tag::Element::__parse_<method>(value) }`:

```rust
// a custom element with a `label` prop: `<Badge label="new" />` requires
impl BadgeElement {
    pub const fn __parse_label(v: &str) -> Self { … }   // name is a codegen convention
}
```

The extension story is otherwise pleasant — any lowercase tag is `Tag::build()` plus setters — and
this one rule is unstated, so a `&str`-taking setter works everywhere except at a literal. It goes
away entirely if §19's single constructor keeps props typed rather than parsed.

## `view!` as a grammar

🌀 **Three doors for a conditional child, and two are legacy.** Rust `if` between elements, the `<if>`
tag, and the `<match>`/`<case>` tags all lower to `ChildSegment::Dynamic`:

```rust
<g>
    if open { <text>"open"</text> }                          // Rust, and the only form to keep
    <if cond={other}> <text>"other"</text> </if>             // legacy tag
    <match on={state}> <case when=…> … </case> </match>      // legacy tags
</g>
```

**Decided: the Rust forms are the representation.** `if cond { … }` is already the framework's
conditional inside an opening tag (`<g if @hovered { w=… }>`), so a second spelling with a `cond=`
attribute teaches a word the rest of the DSL does not use — and `child_if.rs`/`child_match.rs` already
read Rust's own grammar (`Expr::parse_without_eager_brace`, the depth-0 `=>`, the guard's `if`), so
nothing is lost by deleting the tags: Rust `match` in child position already exists and already
shares `MatchNode` with `<case>`.

🌀 **`<for>` contributes rows, not a node, and the error names a tag that does not exist.**
`ForNode::expand` says it outright — "it contributes rows, not a node, so style the parent `<Group>`
instead". There is no `<Group>`: the tags are `<g>`, `<col>`, `<row>`. The advice points at a
component that does not exist, so the reader who follows it gets "cannot find `Group` in this scope".

🌀 **`<for>` keys are formatted strings.** Every key expression lands in
`format!("for:{scope_id}:{…}")`, so an item's identity must be `Display` and becomes a `String`
allocation per row per rebuild:

```rust
<for item in items key={.id}> … </for>       // format!("for:0:{}", item.id)
<for item in items key=|s| s.id> … </for>    // the closure form
<for item in items key={item.id}> … </for>   // reads as a call: (item.id)(row) — confusing error
```

A key is an identity, and the framework's is a string. `key=` omitted defaults to the index and
warns, which is the right call; the spelling of an explicit key is where a reader goes wrong.

🌀 **`<for>` destructures only `x` and `(i, x)`.** `parse_pattern` accepts a plain ident or a
two-element tuple, so a list of records binds the record:

```rust
<for (i, row) in rows.iter().enumerate() key={.id}> … </for>   // fine
<for Row { id, .. } in rows key={.id}> … </for>                // refused
```

🌀 **A styled paragraph is static.** The moment a `<text>` contains a `<span>`, the lowering switches
to a whole different path that refuses interpolation outright — "a styled paragraph's runs are static;
interpolate outside it":

```rust
<text fs=15>"Hello {name}"</text>                        // interpolates
<text fs=15>"Hello " <span color="#f00">"world"</span></text>   // fine
<text fs=15>"Hello " <span color="#f00">{name}</span></text>    // refused
```

🕳️ **The `<span>` diagnostic names four of the six attributes it accepts.** `SPAN_ATTRS` is
`fw, fs, color, italic, on:click, selection`; the message says "a `<span>` takes `fw`, `fs`,
`color`, or `italic`". A reader who wants a clickable or selectable span has no way to learn it from
the failure, which lists the members — and gets the list wrong.

🌀 **A `<span>` takes plain attributes only.** `if @hovered { color=… }` inside a span is refused, as
is `{..props}`; the paragraph path is a second, smaller grammar hiding inside `view!`.

🌀 **`<scroll>` must state `axis=`, and nothing else must state anything.** That is the good kind of
strictness — a viewport that cannot say which way it scrolls was removed on purpose. Noted because
it is the one exception, and a reader who learns `axis="vertical"` there will look for the same
explicitness elsewhere and not find it.

🌀 **`from=` and `timeline=` are a pair, refused alone.** Also good, and also the only pair the macro
checks. `enter=`/`exit=`, `split=`/`mask=` are other pairs the macro does not check.

## The text run

🕳️ **A `{expr}` child of `<text>` requires exactly `String`.** Inside `<text>`, a bare `{expr}` child
is a `String` prop, so it needs a `String`; a hole inside a string is interpolated. Nine pages wrote
this and every one of them was an `Option` or a signal:

```rust
<text fs=13>{count}</text>          // needs count: String
<text fs=13>"{count} clicks"</text> // interpolation, accepts a signal
<text fs=13>{message}</text>        // Option<String> — "expected String"
```

The container is the spelling that works, and it is the one to teach: `<g>{…}</g>` splices through
`IntoSplice`, which already accepts numbers, `bool`, `Option<T>`, `Prop<String>`, `Signal<T: Display>`
and `Computed<T: Display>` — so `<g>{label}</g>` is live where `<text>{label}</text>` is an error. The
leaf is not merely stricter, it is stricter in a way that pushes a reader toward the wrapper form the
passthrough exists to remove.

🌀 **A bare identifier is not text.** `>Frosted</g>` is `RawText` and fails as "unsupported child node";
it must be `>\"Frosted\"</g>`. A page written that way looks completely normal.

🌀 **Two namespaces for one concept.** A container sets its children's typography with `text:fs`; the
leaf sets its own with `fs`. Correct, and easy to mix — the pages mix them.

🌀 **`TextWrap`, `Variations` and friends are not in the prelude.** The prelude brings the `text`
*module*, so a page that writes `wrap=TextWrap::Wrap` needs `text::TextWrap`. Same for
`load_font_file`, which the font pages called without a path.

## Events and handlers

🕳️ **The `on:` namespace is the whole event surface, and it is thin.** Nineteen members: pointer,
key, wheel, swipe, pinch, long-press, drag, focus, blur, context-menu. There is no `on:input`,
`on:change`, `on:submit`, `on:scroll`, `on:double-click`, `on:paste`, `on:drop`. A framework whose
text element is editable has no event namespace entry for what editing produces.

🕳️ **The one editable control's handler is a different kind of handler.** `on:click` takes a handler
that returns `Propagation` and can stop the event; the text element's `on_input` takes
`impl Fn(&str)` and returns nothing:

```rust
<g on:click={move |info| { …; Propagation::Stop }} />      // can cancel
<text editable on_input={move |s: &str| { … }} />          // cannot cancel, cannot refuse the byte
```

Two handler contracts, and the one on the form-like control is the weaker.

🌀 **A `Propagation` from a text-run click and from a box click are different machinery.**
`<span on:click>` fires when a click lands on the span's bytes (`span_click.rs`), routed through the
runs rather than the hit test. Same spelling, different dispatch, no way to tell from the attribute.

🌀 **`on:click={self.close}` is rewritten into a call.** The attribute lowering special-cases a *field
access* on the right-hand side of an `on:` attribute and turns it into a closure that calls the
member:

```rust
<g on:click={self.close} />     // lowers to: move |_| (self).close()
<g on:click={close} />          // a bare path stays a value
```

The special case exists because a method is not a value, so `self.close` cannot be handed over as
one — but it fires on *syntax shape*, which makes it unpredictable: a field holding a `Handler` is
called instead of forwarded. **The predictable version, which costs nothing:** braces always mean
"this expression is the handler", and a value written without braces means "call this method with
the event":

```rust
<g on:click={move |_| self.close()} />   // always a handler
<g on:click={close} />                   // a fn item, a value
<g on:click=self.close />                // sugar, here and only here
```

## Scroll

🐞 **`scroll_area()` looks like a read and is a marker.** Calling it in a component body is a panic
placeholder, not a value. The old window example on `08Scroll` did exactly that, and the page then
explained the fix as if it were a detail.

🌀 **`segment` and `mounted` look interchangeable and are not.** A window built in a drain must use
`mounted`: a derivation created inside the drain is disposed with it and the cells freeze. A comment
is the only thing standing between a reader and the bug.

🌀 **An open axis needs `open_extent`, which is a strange name for "state a prop that reads the
viewport".** It is correct — only a prop may read the area — but nothing about the name says
"extent", "ratchet", or "not a number".

🌀 **`ScrollView` uses `width`/`height` where every element uses `w`/`h`.** Its own props, and the
inconsistency is visible in one line of any page that shows both.

🌀 **A public door behind a private function.** `use_scroll_info` is `pub(crate)`; the reader's door is
`ScrollInfoExt::scroll_info`, an extension-trait method on `Signal<f32>`. Two pages named the private
one.

## Hooks and state

🕳️ **`use_clipboard` and `use_window_size` are public and not in the prelude.** `reactive/mod.rs`
exports both; `prelude.rs` names neither. Every other hook in the crate rides the prelude, so these
two are reachable only by guessing the module path.

🌀 **`use_interval(seconds, action)` and `use_timeout(seconds, action)` are one-shot-ish and
unsupervised.** Neither returns a handle: no pause, no cancel, no "how many times". `use_interval_toggle`
returns a `Signal<bool>` and is named for the thing it returns rather than the thing it does, and
`riode-toolkit-common` grows a fourth variant `use_interval_once` because the core three do not
compose into it.

🌀 **`use_signal_keyed(key, initial)` exists so a hook slot can be named by hand.** A keyed hook
beside an unkeyed one is the shape of an identity system the user has to participate in; the
alternative — identity from position, which the scope machinery already does — is what every other
hook relies on.

## The toolkit hooks

🕳️ **Every hook needs a runtime the app never has, and only half of them.** The workspace carries two
conventions side by side:

```rust
use_monitor(runtime)          use_desktop_entries(runtime)     use_polkit(runtime)
use_icon_theme("Papirus")     use_query(key)                   use_router(Route::Home)
```

`use_runtime()` exists and returns the ambient runtime; `Rc<RefCell<ReactiveRuntime>>` is in the
public signature of eleven hooks and nowhere in an app's vocabulary. Whichever convention is right,
half the toolkit is wrong — and the runtime-taking half is exactly the half that cannot be copied
out of a page.

🌀 **`_at` means four different things.** `use_desktop_entries_at(dir)`, `use_icon_theme_at(root,
name)`, `use_display_at(runtime, index)`, `use_monitor_at(runtime, source)`. A suffix that means
"where the data lives" in four unrelated senses is a suffix that says nothing.

🌀 **`use_query(key).fetch(f).call()` next to `use_stored(key, default)`.** One is a builder, one is
not, and both are "hooks". The fetch closures also take `(&K, &Cancel)`, which no page's example
declared.

🌀 **`use_stored` silently requires serde.** `T: Serialize + DeserializeOwned`, so `use_stored("theme",
Theme::Dark)` needs two derives the page never showed. I replaced it with a `bool`, which is a hint
that the example was never run.

🌀 **`HookError::Cancelled` is documented as "not a failure: a caller reporting this as an error is a
bug".** An enum variant of the error type that must never be treated as one.

🌀 **A removed argument, documented only in the doc comment.** `Monitor::net_rates` takes a `Duration`
now and its own doc says the seconds form is gone; `Sound::set_default(node_id)` lost its direction
argument. Both pages taught the old spelling. A removal that lives only in a doc comment is a removal
the site will not notice.

## The facade's promise

🐞 **The grammar macros hardcode the primitives crate.** The facade says, in its own words, that a
module in core becomes a `riode::` path only by being named in `lib.rs`, and it publishes
`#[doc(hidden)] pub use riode_primitives as __primitives;` for "generated primitive macro paths". No
generated path uses it: `shorthand.rs` emits `::riode_primitives::props::shorthand::…`, and
`prop-macros`' value parsers emit `::riode_primitives::primitives::…` for `Shape`, `Stroke`,
`OutsetStroke`. So an app that depends only on the facade cannot compile:

```rust
<g fill="#fff" shape="squircle 12" stroke="1 #fff" />   // needs `riode-primitives` in Cargo.toml
```

`examples/demo1/Cargo.toml` declares `riode-primitives` directly, which is the workaround in place of
the contract. `macro_support::runtime_paths` already resolves a primitives path with the
`__primitives` fallback; two call sites bypass it.

🌀 **Two pages teach a spelling nothing can name.** `22SelectableText.mdx:48` writes
`selection_fill={[Fill::solid(…)]}` and `64Primitives.mdx:78` writes `surface={[…]}` — `Fill` has no
path from `riode::`, and the array is homogeneous anyway. Both are prose fences, so the snippet gate
never compiled them; the gate covers thirteen pages by hash only and these two are in neither set.

## The documentation site itself

🌀 **A nested backtick in one page fails all 88 pages.** `export const code = \`…\`` is a template
literal, so a single stray backtick on any page is an unterminated literal for the whole build, and
acorn's error names a line rather than the cause. It has now happened twice (`libs/auth.mdx`, then
`23VectorGraphic.mdx`), and both times the only way to find it was to build after each edit.

🌀 **`SectionShell` renders its `code` prop as Rust, always.** The hot-reload page's opening example was
a shell command highlighted as Rust, because there is no language on the prop.

🌀 **A new page is four registrations now.** `.mdx`, `content-map.ts`, `sections.ts` (`SECTIONS` plus a
`TOPICS` row), and — since the gate — a run of `scripts/doc-snippets.py` if the page carries an
example. The fourth is generated, but a page that forgets it fails the build with a message about
hashes rather than about pages.

🌀 **The backlog had no slot for "wrong page".** `documentation.md`'s model was "a feature without a
page is a documentation bug", which made every item a missing page. The actual failure mode was pages
that exist and teach the tree's previous spelling, so the file now has a section for them and
`40PropReference` — the page that is supposed to be the index of truth — turned out to be the least
true page on the site.

🌀 **Seven hand-written `*_page_snippets` files pinned seven pages.** Each was a copied example, so
neither the page nor the test knew about the other: the pins kept compiling after the pages changed
and the pages kept teaching after the pins were updated. That is the shape of a hand-maintained list,
and it is why the gate is generated.

🌀 **The documented idiom is the repo's own lint anti-pattern.** `text-child-shorthand` warns on
`<col><text>"x"</text></col>`, which the site writes in dozens of fences (and my generated snippets
added to the count). The container's own string child is the intended spelling — see the passthrough
note above — so the rule and the docs agree only once the rule's message says "unless the child
carries its own typography".

## The repo's gates

🌀 **`file-length` applies to `tests/`, while the linter's own `is_test_path` exemption covers other
rules.** A generated test file had to be reshaped around a 250-line budget meant for source modules —
the snippets now live in `documentation/snippets/` and the test is a generator target two hundred
lines long.

🌀 **`cargo lint` runs from a pre-commit hook and prints the devshell banner every time.** Harmless, and
it makes a one-line commit read like a build.

🌀 **`rg -rn` is `--replace n`, not "recursive, numbered".** Not the project's fault, and recorded here
because it produced two confident wrong conclusions before the output was visibly being rewritten:
the `n` replaced every match, so a symbol that exists looked absent and a retired one looked alive.
Its artifacts are still on disk in `crates/platforms/riode-platform-wayland/target/`.

---

## What an axis carries, and what a conditional write does not

**A conditional prop on a component tag is a write that never happens.** `if @x { p=v }` on a
`<Comp>` tag lowers into a `PropsWhen` bag, the body applies it to its own box with `when=bag`, and
the props struct is untouched. So `takes` decides from a field nobody wrote:

```rust
<SomeComp if @hovered { required = 0xffffff } />       // .expect() panics, even when true
<SomeComp if @hovered { optional_prop = "hello" } />   // Some(String) never arrives; unwrap_or(None) → None
```

Required and optional fail differently — loud and silent — and neither is the meaning the spelling
suggests. Two earlier stops make it worse: `@hovered` on a component must be declared in its
`#[axes]` (the vocabulary is closed to five names) or a `const` assertion fails, and a *literal*
value routes through `group::syntax::<prop>::__prop!(…)`, an element grammar module named after the
attribute, which a component argument does not have.

**An axis is one level, engine to owner, polled.** `Axes` is `Rc<Cell<AxisMask>>`, eight bits.
`write_axis_bit` is the only writer outside `Axes::set`: the input router sets `hovered`, `pressed`
and `focused` on **the node that holds the handle**, edge-triggered, and marks `PAINT` dirty —
"the invalidation the polled conditions rely on". So a condition is a closure re-evaluated per frame,
not a subscription, and `disabled`/`selected` are written by the owner's own props rather than the
router. `axes=` (a group) and `with_axes` (a component tag) pass the handle **down**, which is what
lets a component body read the pointer state of its own box — the one upward hop, and it is
parent→child→the same handle.

**So "children provide a reactive value to the parent" is true for exactly one child.** The mask is a
fixed bit set: bits are per axis, not per child, and the handle attaches to one node. Two boxes
sharing a handle alias their bits, so `hovered` would mean "any of them" and clearing one clears all.
There is no sibling→parent or deep-child→parent channel.

**The channel that looks like one is dead.** `@name=value` lowers to `.expose(name, value)`, which
pushes an `ExposedAttribute` — a name, an `Rc<dyn Fn() -> Box<dyn Any>>`, and a typed `read::<T>()` —
into `GroupDef.exposed_attributes`, and **nothing reads it**: the only two uses of the field are the
two `push`es, and `read::<T>()` has no caller. Conditions do not consult it either: `if @name` inlines
the caller's own expression (`(#binding).clone().into_prop_value().evaluate()`), so `@name=x` plus
`if @name` is a local alias for `x`, not a publish. A complete-looking publish with no consumer is
worse than none, because it reads as the answer to exactly this question.

**What would make the spelling mean what it says.** One write, not a bag: lower `if @x { p=v }` to the
same setter with the condition folded into the binding —

```rust
<Comp if @hovered { optional_prop = "hello" } />
// → .optional_prop(Prop::Dynamic(Rc::new(move || axes.has(HOVERED).then(|| "hello".to_string()))))
```

— and then the optional field is `Some(binding)` whenever the write exists, `None` only when the
author never wrote it, and a toggle happens in the value instead of in the assignment. Required-plus-
conditional stays a compile error (a non-`Option` prop has no absent state), the `PropsWhen` bag and
the 43 `_when` twins both disappear, and a `Prop` is what carries "appears and disappears" — which is
the same conclusion the one-slot proposal reaches from the other end.

## The removal list, with a size

Every "Decided: remove" above, counted in the tree (crates, examples, docs sources):

| item | sites | note |
| --- | --- | --- |
| flat `on_*` spelling | 14 | one is `scroll/gesture.rs`, the rest views |
| `source=` / `graphic=` | 0 | macro-only; two lines to delete |
| `<g col>` / `<g row>` | 1 | `02Group.mdx:54` teaching the door |
| `surface=` / `underlay=` / `composite=` / `after_children=` | 5 / 7 / 5 / 12 | mostly prose fences |
| `surface_opt` row | 1 | no call sites |
| `<if>` / `<match>` / `<case>` tags | — | Rust `if`/`match` already lower to the same node |
| snake → kebab prop names | ~20 names | hundreds of fences; needs `is_prop_name` + a lint rule |
| `text_shadow` → `glyph-shadow` | 13 | plus the `text_shadow!` macro and the marker struct |
| `#[axe]` → `axes` | — | declaration, parameter and call site, one word |

## If only five of these were fixed

1. **One trait, one storage.** `IntoProp<T>` alone, `T`/the four handles/the `From` impls as its
   three generic families, and every setter storing `Prop<T>` — see the proposal above. It settles #1
   and #2 together, makes the number/string split disappear, and it is the same model Solid uses:
   one-shot body, live read.
2. **One constructor for a tag.** Liveness and hook scope belong to the props type, not to the
   casing: this disposes of the capital-letter rule, the crate-root `_attr`, the refused
   path-qualified tag and the `<Group>`-shaped diagnostics together.
3. **`Paint` (and `Fill`) nameable from `riode::prelude`,** and `Solid` renamed to what it is — the
   selection fallback pass. The paint then has a spelling and the prelude stops naming the wrong
   "solid"; with #1 the slot accepts every handle for free.
4. **The Rust `if`/`match` as the only conditional child,** with the `<if>`/`<case>` tags deleted. It
   is the grammar the DSL already uses inside an opening tag, and the two lowerings already meet at
   `ChildSegment::Dynamic` / `MatchNode`.
5. **`#[component]`'s dispatch macro out of crate-root scope.** Two `Card`s in one crate is not a
   hypothetical, and it is the one item here that no amount of documentation can paper over — though
   #2 would retire it as a side effect.
