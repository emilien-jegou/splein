# Primitive/component unification — research findings

*2026-12-01. Basis: full audit of the component path (`#[component]`, `engine/props.rs`,
`engine/ast.rs`) and the primitive path (builders, `__prop!` grammars, `GroupViewProp`
markers, `HasAxes`). Companion to `roadmap/dsl.md` T5.6–T5.8.*

## Current state

**Primitives** (`g`, `text`, `img`, `svg`) are four stacked mechanisms:

1. Hand-written builder structs with fluent setters (`group/mod.rs:69-1096`).
2. Build-time literal grammars: `fill="#223"` lowers inside `view!` expansion to typed
   constructor calls via the property's syntax module (`__prop!` → `parse_prop!`,
   `value_parser/expand.rs`); parse errors are compile errors. Non-builtin leaf tags
   have the `__parse_{field}` const-fn seam (`leaf_element.rs:48-62`).
3. Named-prop markers: `GroupViewProp` (`view_prop.rs:88-110`) with
   `NAME`/`ORDER`/`EXCLUSIVE`, applied sorted by `(ORDER, NAME)`; the
   `#[prop(name=…, order=…, ctor=…, args=…)]` derive (`view_props.rs:65-159`) generates
   the marker. `riode-primitives` attaches `fill`/`shadow`/`outline` to `<g>` through it
   with no registry.
4. Tag state: `HasAxes`/`AxisMask` (`dsl/axis.rs`); `if @hovered` resolves against the
   tag's exported `AXES` const at compile time.

**Components** (`#[component]`, `riode-core/macros`): the fn is renamed to a hidden
body; a generated `XProps`/`XPropsBuilder` (from fn parameters, `engine/props.rs:24-183`)
is what a PascalCase tag constructs (`ast.rs:115-175`); `build()` calls the body and
stamps a **fixed `SurfaceProps` table** (w/h/margins/x/y/z/handlers/element_ref,
`surface.rs:19-33`) onto the returned element. Conditional setters exist per-arg
(`__when_*`, `props.rs:133-178`).

## The leaks

1. **Positional-props passthrough is a return-type accident.** Lowercase tags lower to
   `tag::build()` plus chained setters (`generic.rs:296-313`), so a component whose body
   returns `GroupElement` silently accepts the whole `<g>` vocabulary; any other return
   type accepts only its own methods. Declared API ≠ usable tag API.
2. **Two prop systems, one syntax**: grammar-parsed, ordered markers on builtins vs.
   plain `impl Into<T>` builder args on components.
3. **`SurfaceProps` is a hardcoded intersection** of both worlds, stamped post-hoc.
4. **Conditions into components are a documented non-goal**
   (`conditional-api.md:316`, `04-element-coverage.md:49-52`): `if @hovered` on a
   component tag is a compile error by policy.
5. **Axes are hand-written, not generated**: the five `AxisSpec` consts
   (`dsl/axis.rs:36-63`) and every `HasAxes` impl are manual; only their consumption is
   macro-generated. No `axes!` generator exists.

## Unification path (now T5.6–T5.8 in roadmap/dsl.md)

- **T5.6 Explicit passthrough**: `props: GroupPositionProps` component argument,
  strictly **positional** — facts about where the box sits in its parent: `w`/`h`,
  margins (`ml`/`mr`/`mt`/`mb`/`mx`/`my`), self alignment. Deliberately excludes layout
  props (`col`/`row`, `gap`, `p`, `justify`/`items` — a caller must not re-arrange the
  component's own children) and paint props (T5.7's channel). The call site's
  positional attributes collect into the bundle (reusing the `GroupProps` op-list
  spread machinery), the component spreads `{..props}` onto its `<g>`. The return-type
  accident becomes a compile error. `SurfaceProps` mostly dissolves into it (its
  size/margin fields are positional, the rest are T5.7 markers).
- **T5.7 Component prop markers**: a derive that lets component args ride the
  `GroupViewProp` contract (grammar + ORDER + EXCLUSIVE), so `fill=`/`shadow=` work on
  component tags and duplicates collide loudly. Deliberately separate from T5.6:
  position is layout, paint is stage order.
- **T5.8 Component tag states**: `#[component(axes(hovered, pressed))]` generates
  `AxisSpec` consts + `HasAxes` + `pub const AXES`; component bits = rendered root's
  bits. Open decision: component-owned vs root-forwarded `Axes` (root-forwarded is the
  natural answer given T5.6's root contract).

## Why this is cheap relative to its size

All the contracts are already open traits operating on element values
(`GroupViewProp`, `HasAxes`, `LeafBuilder`, `__parse_*`): the reference third-party
element (`examples/fixture_video_elements/`) implements 5 traits to look like a builtin
today. Builtin privilege is only the facade re-exports plus the `is_builtin_element`
whitelist in `engine/generic.rs:33`. The unification removes machinery; it adds none.

## Risks

- Call-site churn: T5.6 turns silent acceptance into a compile error across every
  component; ship with the compile-probe discipline the interface review used.
- `EXCLUSIVE` collision surface grows with user-defined markers; the existing pairwise
  compile-time check is what keeps it honest.
- Sequencing: touches `engine/props.rs` (620 lines), the view lowering, and
  `dsl/component.rs` — land after the animation wip settles.
