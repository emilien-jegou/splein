# clunky.md — what felt strange in the DSL, the API and the tree around them

An observation log, not a plan: the queue lives in `roadmap/documentation.md`, and the items marked
**queued** there are the ones a page cannot fix on its own. Everything else is noted so it is not
rediscovered page by page.

Two passes wrote this file. The first (2026-12-15) compiled every documentation page's example and
read every fence against the tree. The second (2026-12-16) went through the DSL itself — `view!`'s
grammar, the attribute vocabulary, `#[component]`, the hooks — looking for what a user writing an
app would expect and not find, and for what they would write and be told the wrong thing about.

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
| 1 | 🐞 | A component prop is a snapshot, and a *number* prop accepts a signal silently | `<Card w={live}>` compiles and stops tracking; `<Card label={live}>` refuses to compile. One idea, two answers, neither one said. |
| 2 | 🐞 | `on:click={self.close}` is rewritten into `move \|_\| self.close()` | A value that reads as a value is a call. A field holding a closure is called instead of forwarded. |
| 3 | 🐞 | Every `#[component]` function takes a hidden `props_when` argument | `App::run(\|\| Page(PropsWhen::new()))` — the entry point of every app mints an implementation detail. |
| 4 | 🐞 | Paint and geometry grammar macros hardcode `::riode_primitives` | The facade's `__primitives` contract re-export is dead, and every app must depend on `riode-primitives` directly to write `fill="#fff"`. |
| 5 | 🕳️ | A styled paragraph is static | `<text>` refuses interpolation the moment a `<span>` appears. The only rich-text element is the only one that cannot be live. |
| 6 | 🐞 | The `<span>` diagnostic names four of the six attributes it accepts | `on:click` and `selection` are legal and unmentionable. |
| 7 | 🐞 | The `<for>` diagnostic points at a `<Group>` tag | No such tag exists; the element is `<g>`, `<col>` or `<row>`. |
| 8 | 🕳️ | A `{expr}` child of `<text>` requires exactly `String` | Nine pages wrote a signal, a number or an `Option` and got "expected `String`". |
| 9 | 🐞 | A paint prop has no reactive source at all, and `Paint` has no name in the prelude | `IntoPropValue<Paint>` covers four concrete types; every wrapper is refused, and the prelude exports the pieces of a paint but not the paint. |
| 10 | 🕳️ | `use_clipboard` and `use_window_size` are public but not in the prelude | Every other hook is; these two need `riode::reactive::…`. |
| 11 | 🕳️ | The toolkit hooks are split by a redundant runtime parameter | Eleven take `Rc<RefCell<ReactiveRuntime>>`, nine take nothing, `use_runtime()` exists. Copy-paste works for half of them. |
| 12 | 🕳️ | The `on:` namespace has no `input`, `change`, `submit` or `scroll` | The one editable control spells its handler `on_input`, takes a closure, and cannot cancel. |
| 13 | 🌀 | `<for>` keys are `format!`-ed strings | `key={.id}` allocates a `String` per row per rebuild and needs `Display`; `key={item.id}` means "call `item.id`". |
| 14 | 🌀 | `<for>` destructures only `x` or `(i, x)` | A list of records binds the record; no `Item { id, .. }` pattern. |
| 15 | 🌀 | The `text:` namespace repeats its own name for one row | `<g text:fs=13>` is `text_fs`; the shadow is `<g text:text_shadow=…>`, and `text:shadow` is refused. The member list prints both shapes side by side. |
| 16 | 🕳️ | `#[component]`'s dispatch macro lives at crate root | Two `Card`s in two modules collide crate-wide. This is the one real design constraint in the file. |
| 17 | 🌀 | Two spellings for every event, forever | `on:click` and `on_click` both reach the setter; a retired name elsewhere is a hard error. |
| 18 | 🌀 | A literal `src=` is baked at compile time, an expression `src=` is not | Same attribute, two lifecycles, and `src`/`source`/`graphic` all bake. |
| 19 | 💭 | A component's name is also a struct, with a `_riode_build: ()` field | The name is taken in the type namespace; the dummy field exists to force a braced struct. |
| 20 | 🌀 | A component's identity is `file!() :: name` | Moving a component to another file renames it and resets its hook slots. |
| 21 | 🌀 | A third-party lowercase tag's string attribute needs `const fn __parse_<method>` | The extension story has an unstated codegen contract; a plain `&str` prop cannot be written. |
| 22 | 🌀 | `computed` rides the prelude twice, as macro and as function | `computed(…)` and `signal.map(…)` return different types and both are called `computed`. |
| 23 | 🌀 | `#[axe]` (singular) declares axis vocabulary; `axes=` binds a handle | Two names for one concept, one of them a typo-shaped singular. |
| 24 | 🌀 | `when`, `axes`, `key`, `attach`, `surface_opt` are reserved words | An app cannot name a prop any of them, and nothing says so. |
| 25 | 🌀 | `fw` is a raw `u16` while every other scalar is a newtype | `<text fs=13>` takes `Px`; `<text fw=600>` takes an integer. |
| 26 | 🌀 | A bare attribute lowers to `true` whatever the setter wants | `<text wrap>` becomes `.wrap(true)` and the error is about `bool`. |
| 27 | 🌀 | `<g col>` is a direction flag; `<col>` is a tag | Two spellings of the same thing, one of them an attribute. |
| 28 | 🌀 | `_at` means a directory, a root, a source and an index | Four hooks, four meanings, one suffix. |

Everything below is the long form. The rest of the file keeps the 2026-12-15 pass and the items it
found, now tagged the same way.

---

## Values and dynamism

🐞 **A paint prop cannot be dynamic in any spelling, and the reason is the blanket impl.** `fill`
takes `IntoPropValue<Paint>`, implemented for exactly four types — `Paint`, `Color`, `Gradient`,
`u32` — and for nothing else. `Prop<T>` gets its conversion from the blanket
`impl<T: Clone + 'static> IntoPropValue<T> for Prop<T>`, which yields `IntoPropValue<Color>` for
`Prop<Color>` and never `IntoPropValue<Paint>`. Rust does not chain, so:

```rust
<g fill=0x1C1C22 />                                  // u32 → Paint        ✓
<g fill={Color::rgb(28, 28, 34)} />                  // Color → Paint      ✓
<g fill={computed(move || Color::rgb(28,28,34))} />   // Prop<Color>        ✗ no IntoPropValue<Paint>
<g fill={theme.fill} />                              // Signal<Paint>      ✗ stays a snapshot, see below
```

The prelude makes it sharper: `foundation::authoring` carries `Solid`, `Chain`, `Geo`, `Mask` and
`Color` — every *piece* of a paint — and not `Paint`, which is the type the slot asks for. So the one
prop that can never be live is also the one whose type has no name at the call site.

🌀 **`Paint` is not a `Solid`, and `Solid` is nameable.** `IntoPropValue<Paint>` is implemented for
`Color` (a colour is a paint) but not for `Solid` or `Chain`, so the two paint builders the prelude
does export cannot be handed to the paint slot:

```rust
<g fill={Solid::new(0x1C1C22)} />    // Solid is in the prelude; the slot wants Paint
<g fill="solid #1C1C22" />           // the grammar spelling of the same thing, which works
```

🌀 **`computed(…)` and `signal.map(…)` are not interchangeable, and nothing says so.** `computed`
yields `Prop<T>`, `map` yields `Computed<T>`, and a prop's bound decides which it accepts:

```rust
<g w={open.map(|o| if o { 320.0 } else { 0.0 })} />   // Computed<f32> — accepted
<g w={computed(move || 320.0)} />                     // Prop<f32> — refused by IntoProp<Sizing>
```

The prelude exports both spellings of the name — `pub use crate::computed;` (the macro) and
`computed` again through `reactive` — so a reader has one word for two types.

🌀 **Every prop is live except the colour ones, and "live" has its own short list of accepted
sources.** `dsl/prop.rs` implements `IntoProp<Sizing>` for exactly `Sizing`, `Size`, `f32`,
`Signal<f32>` and `Computed<f32>`. `IntoPropValue<Paint>` is implemented for `Paint`, `Color`,
`Gradient` and `u32` — no wrapper at all. So:

```rust
<g w={width} />                    // width: Signal<f32>            ✓ a size can be live
<g w={prop_from_computed()} />     // Prop<f32>                     ✗ not an IntoProp<Sizing>
<g w={THEME.get().map(|t| t.panel_w)} />   // Ctx<f32>              ✗ not an IntoProp<Sizing>
<g fill={bg} />                    // bg: Ctx<Color>                ✗ nothing wraps a paint
```

The article on context has the example that proves it — a `Ctx<Color>` has nowhere to go, while a
`Ctx<String>` and a `Ctx<f32>` are fine everywhere those exact types are accepted. Every reactive
source has to hit an impl that was written for its concrete type, and the paint slot never got one.

🌀 **Accessibility is dynamic nowhere.** `role` takes `Role`, `label` takes `impl Into<String>`,
`tab_index` takes `i32`. A box whose role or name changes with state — the one case a screen reader
must be told about — has no spelling:

```rust
<g role={computed(move || if open { Role::Button } else { Role::Group })} />   // refused
```

🌀 **`surface=[a, b]` looked like a list and is an array.** A page taught `surface={[Fill::solid(…),
Blur::new(8)]}`; Rust arrays are homogeneous, so it cannot typecheck. The real composition is that
props *append* to a slot — `fill=… blur=8` — which is a nicer story than the one the page told.

🌀 **`mask` needs two types for one prop.** `mask={MaskBox::new(24).feather(8)}` (what the page taught)
is wrong; it is `mask={Mask::new(MaskBox::new(24.0).feather(8.0))}`. A wrapper whose only job is to
be the prop's type is a wrapper a reader will get wrong.

🌀 **A bare attribute lowers to `true`, whatever the setter wants.** `<text wrap>` becomes
`.wrap(true)`; the setter takes `Into<TextWrap>`, and the error is about `bool` not converting. A
flag on a non-bool prop should say "this prop takes a value" instead.

🌀 **`fw` is a raw `u16` and everything else is a newtype.** `<text fs=13>` reaches
`fs(impl Into<Px>)`; `<text fw=600>` reaches `fw(u16)`. A weight is the one scalar with no unit and
no grammar, in a vocabulary where every other scalar has both.

🌀 **`src` reaches one slot under three names, and a literal is baked.** `src`, `source` and
`graphic` all land on the same setter, and a *string literal* is lowered through `bake_src!` while an
expression is left for the runtime:

```rust
<img src="./avatar.png" />          // embedded at compile time
<img src={path_signal} />           // loaded at run time
<img source="./avatar.png" />       // also embedded — nothing says `source` is the same slot
```

Nothing at the call site says which of the two lifecycles you asked for, and nothing says which name
is canonical.

🌀 **`when`, `axes`, `key`, `attach`, `surface_opt` are reserved on a box.** They are read before the
prop path (`scan_attributes` handles `when` and `axes` first, `key` is a builtin row), so an app
cannot define a component prop with any of those names — and the error it gets is about the
attribute, not about the reservation.

## The prop grammar

🌀 **The `text:` namespace repeats its own name for exactly one row.** A member is flattened onto
its namespace and must land on a table row, so the member for `text_fs` is `fs` — and the member for
`text_text_shadow` is `text_shadow`:

```rust
<g text:fs=13 />                    // member `fs`          → row `text_fs`     ✓
<g text:text_shadow="0 4 8 #000" /> // member `text_shadow` → row `text_text_shadow` ✓
<g text:shadow="0 4 8 #000" />      // refused: there is no row `text_shadow`
<text text_shadow="0 4 8 #000" />   // the leaf's spelling of the same row
```

The refusal lists the members, and that list contains `fs`, `color`, `wrap` … and `text_shadow`, so
the one word a reader has to double is also the one that looks like a typo in an error message listing
its own alternatives.

🌀 **Two spellings for every event, and no sunset.** `on:click` is the convention; `on_click` is
legal forever because `is_flat_member` recognises it. The tree is otherwise ruthless about retired
spellings — `material`/`overlay`/`effect` hard-error with "the painted slot is `fill=`" — so the
handler namespace is the one place an old spelling never dies.

🌀 **`on:key` is the key-down event and `on:key-up` is the up event.** The pair looks like it should
be `on:key-down`/`on:key-up`. It is not, and the member list is the only place to learn it.

🌀 **`<g col>` and `<col>` are the same axis stated two ways.** `col` and `row` are `AXIS` rows with
no value (`.col()`), so a `<g>` can state its axis as an attribute:

```rust
<g col gap=8> … </g>     // a column, spelled as an attribute
<col gap=8> … </col>     // the same box, spelled as a tag
```

`<col col>` is refused with a good message, which is the tell that the two overlap on purpose. It is
one concept with two doors, and the docs teach one.

🌀 **`<text>` has two vocabularies and `<g>` has the other half.** `color`, `wrap`, `max_lines` on
the leaf; `text:color`, `text:wrap`, `text:max_lines` on the container. Correct by construction —
the leaf styles itself, the container styles its anonymous runs — and every page that shows both
mixes them.

## Components and tags

🐞 **A component's own function takes a hidden `props_when`.** `#[component]` appends
`props_when: PropsWhen` to the generated wrapper's signature (and with `#[axe]` arguments, `axes`
after it). So a component with no arguments still has one, and every hand-written call site — the
app's entry point above all — has to mint the threading bag:

```rust
#[component]
pub fn Page() -> impl IntoElement { view! { <g /> } }

// what the user must write, because the generated signature is `Page(props_when)`:
App::config().run(|| Page(PropsWhen::new()));
```

`PropsWhen` is in the prelude for exactly this reason. An implementation detail is part of the public
signature of every component in the framework.

🐞 **`on:click={self.field}` is a call.** The attribute lowering special-cases a *field access* on the
right-hand side of an `on:` attribute and rewrites it into a closure that calls the member:

```rust
<g on:click={self.close} />     // lowers to: move |_| (self).close()
<g on:click={close} />          // a bare path stays a value
```

A field holding a `Handler` is called instead of forwarded, and the two spellings differ by whether
the expression happens to be a field access.

🐞 **`#[component]` puts its dispatch macro at crate root.** `#[macro_export] macro_rules! Page_attr`
means two components named `Card` in two modules collide crate-wide. A documentation gate cannot
compile sixty pages that each open with `Page` without renaming every page's items; an app cannot
own a `Card` per module either. This is the one thing that felt like a real design constraint rather
than a papercut.

🌀 **A component tag is recognised by its capital letter.** `view!` reads a lowercase tag as an element
and a capitalised one as a component, so the crate-root collision above is also why a generator has
to keep its prefixes capitalised. `<P_38Button>` is an element; `<Pg38_Button>` is a component.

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

🌀 **`#[axe]` and `axes=` are two spellings of one concept.** An argument marked `#[axe]` declares
axis vocabulary and then vanishes from the signature; `axes=` binds the handle. The singular
attribute, the plural argument, and the mask are three names for one thing.

💭 **A component prop is a snapshot, and a number prop is a snapshot you did not ask for.** The
generated setters take `impl Into<T>` for one shape and `impl IntoPropValue<T>` for numbers, and
*evaluate immediately* into the props struct:

```rust
#[component]
fn Card(label: String, w: f32) -> impl IntoElement { … }

<Card label={name} />   // error: a `Prop<String>` is not a `String`
<Card w={live} />       // compiles — and stores `live`'s value at build time
```

Two failures for one intention, and only one of them is visible. If props should be live, they should
take `IntoPropValue` uniformly and store the `Prop`; if they should be values, the number case should
refuse a signal too. Today the type decides, silently.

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

## `view!` as a grammar

🌀 **Three spellings for a conditional child.** Rust `if` between elements, an `<if>` tag, and an
`<match>` tag all lower to `ChildSegment::Dynamic`:

```rust
<g>
    if open { <text>"open"</text> }                        // Rust
    <if cond={other}> <text>"other"</text> </if>            // tag
    <match on={state}> <case when=…> … </case> </match>     // tag
</g>
```

One runtime representation, three doors. The Rust form is the pleasant one and the reason the others
need a justification.

🌀 **`<for>` contributes rows, not a node, and the error names a tag that does not exist.**
`ForNode::expand` says it outright — "it contributes rows, not a node, so style the parent `<Group>`
instead". There is no `<Group>`: the tags are `<g>`, `<col>`, `<row>` (and `<group>` for the long
lowercase spelling). The advice points at a component that does not exist, so the reader who follows
it gets "cannot find `Group` in this scope".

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
checks. `enter=`/`exit=`, `split=`/`mask=`, `text:editable`/`text:single_line` are all pairs that do
nothing or misbehave alone and are not checked.

🌀 **A third-party lowercase tag's string attribute needs a `const fn`.** For a non-builtin tag, a
string literal is lowered to `const { Tag::Element::__parse_<method>(value) }`:

```rust
// a custom element with a `label` prop: `<Badge label="new" />` requires
impl BadgeElement {
    pub const fn __parse_label(v: &str) -> Self { … }   // name is a codegen convention
}
```

The extension story is otherwise pleasant — any lowercase tag is `Tag::build()` plus setters — and
this one rule is unstated, so a `&str`-taking setter works everywhere except at a literal.

## The text run

🕳️ **A `{expr}` child of `<text>` requires exactly `String`.** Inside `<text>`, a bare `{expr}` child
is a `String` prop, so it needs a `String`; a hole inside a string is interpolated. Nine pages wrote
this and every one of them was an `Option` or a signal:

```rust
<text fs=13>{count}</text>          // needs count: String
<text fs=13>"{count} clicks"</text> // interpolation, accepts a signal
<text fs=13>{message}</text>        // Option<String> — "expected String"
```

A child that accepts anything `Display` would fix nine pages and one concept.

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
added to the count). Either the rule or the idiom is the standard, and today both are.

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

---

## If only five of these were fixed

1. **A component prop that is a `Prop`.** One bound for every prop, `IntoPropValue` on the setter,
   `Prop<T>` in the struct, and a component body that reads `.get()`. It settles #1, makes the
   number/string split disappear, and gives a component the same liveness an element has.
2. **`Paint` (and `Gradient`, `Shadow`, `Stroke`) nameable from `riode::prelude`.** It unblocks every
   dynamic colour, every theme, and the page about dynamic props.
3. **A `#[component]` that needs no `PropsWhen` at the call site.** Either the threading bag is
   minted inside the wrapper for the plain-function door, or the generated call site is the only one.
   Right now the first line of every app is a struct it should never name.
4. **A `{expr}` child of `<text>` that accepts anything `Display`**, and a `<span>` that carries one.
   Nine pages, and the only rich-text path in the framework is the static one.
5. **`#[component]`'s dispatch macro out of crate-root scope.** Two `Card`s in one crate is not a
   hypothetical, and it is the one item here that no amount of documentation can paper over.
