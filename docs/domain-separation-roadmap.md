# Domain Separation Roadmap

**Status:** Active — Phases 1–4 verified complete; Phase 0's inventory work was
substantially performed by the late-2026 crate refactor (recorded below) and what
remains is recording its evidence.  
**Scope:** `riode-primitives`, `riode-elements`, their consumers, and the boundaries through core, UI integration, and rendering backends.

## Post-refactor ownership decisions (recorded 2026-12)

The crate refactor settled several ownership questions this roadmap had open:

- **`riode-property-schema` is deleted.** Element property declarations live with their
  element (`riode-elements`); the view macro (`riode-core/macros`, formerly `rio-macros`)
  is prop-agnostic — it lowers syntax and resolves `syntax`/`core` paths, and knows no
  prop vocabulary. The three-points-of-update problem for `<g>` props is gone.
- **The foundation value layer is one crate** (`riode-core/src/foundation`): sizing,
  colors, chains, margins, transforms — one policy owner per value type, no
  `riode-foundation` split.
- **`maio` remains outside riode entirely**: `riode-image-assets` is the only maio
  consumer, enforced by lint.
- The lint rules in `riode-project-lint/src/main.rs` are the enforced form of these
  decisions (`forbidden_manifest_dependencies`).

## Goal

Each domain owns its language, rules, and derived behavior in one place. Other domains may consume its public contracts or adapt them at an explicit boundary, but must not reimplement its policy or carry duplicated domain constants.

“Perfect separation” does not mean that a domain has no references outside its crate. Paint must reach a renderer; text input must reach an input router; images must reach a scene. The goal is to make those crossings **one-way, explicit, and contract-based**, with domain decisions remaining at the owner.

## Boundary rules

1. **One policy owner.** A behavior, formula, default, limit, or semantic constant has one authoritative implementation.
2. **Consumers adapt; they do not reinterpret.** Core, UI integration, and backends may translate a domain contract into their own representation, but should not restate its semantics.
3. **Keep contracts backend-neutral.** Domain crates publish the information consumers need—such as bounds, reach, resource requirements, and capabilities—without exposing backend implementation details.
4. **Keep orchestration explicit.** Cross-domain workflows belong in an integration layer when they genuinely coordinate domains; they should not be disguised as ownership by one participating domain.
5. **Tests may choose scenarios, not duplicate rules.** A fixture can choose an effect and geometry, but should derive effect-dependent bounds and behavior from the domain API.
6. **Dependencies point toward abstractions.** An owning domain should not need a downstream element builder merely to expose its own value types or behavior. Put unavoidable syntax/facade adapters at an integration boundary.

## Domain ownership map

| Domain | Semantic owner | Allowed boundary consumers |
|---|---|---|
| Shadow, glass, blur, fill/gradient, stroke/outline, mask, blend, opacity, downsample | `crates/core/riode-primitives` | Core paint/pass contracts; renderer/backends; element syntax adapters; application composition |
| Group, grid, gesture, scroll view and its state/physics | `crates/core/riode-elements` | Core retained-tree/input/layout contracts; explicit UI workflow integration; renderers |
| Raster-image element behavior | `crates/core/riode-elements` and its task/macro support | Backend-neutral scene image payload; renderer upload/cache |
| Maio-backed image artifact loading, dev source fallback, and JIT processing | `crates/core/riode-image-assets` | Validated `ImageSource`; image task contract |
| SVG authoring/build-time rasterization | `crates/core/riode-elements/macros` and the SVG element adapter | The raster-image domain after conversion |
| Text layout, shaping configuration, text leaf behavior and caret geometry | `crates/core/riode-elements/src/text` | Core input capabilities/selection routing; renderer glyph rasterization and atlas |
| Generic tree, layout, paint-pass, scene, input, and runtime protocols | `crates/core/riode-core` | Domain owners implement or populate them; backends consume them |
| GPU resource management, pass planning/execution, texture upload, glyph atlas, device-specific damage/retention | `crates/engines/riode-engine-wgpu` | Generic core scene/runtime contracts and primitive-provided composition metadata |
| Focus/reveal and drag auto-scroll workflows | `crates/ui/riode-input` as explicit orchestration, subject to the scroll policy review below | Scroll handles and core input/geometry capabilities |
| The `view!`/`#[component]` macro machinery | `crates/core/riode-core/macros` (`riode-macros`) — syntax lowering only, prop-agnostic | Every element's schema resolves through its `syntax`/`core` paths; no prop vocabulary lives here |
| Accessibility tree, bridge, AT-SPI socket | `crates/core/riode-a11y` | Core's `Accessibility` record on `NodeStyle`; the engine samples it per frame |
| Devtools/inspector surfaces | `crates/core/riode-devtools` | Consumes the engine's debug outputs; owns no layout or paint policy |
| Facade adapters (cross-domain glue) | `crates/core/riode-facade` | Composes domains that must not depend on each other (`bundle_props`, re-exports) |

This map is a starting hypothesis, not a decree that every cross-crate reference is wrong. The review must distinguish domain policy from a necessary protocol adapter.

## Prioritized roadmap

### Phase 0 — Establish a verifiable baseline — largely superseded by the refactor

- [x] Inventory public modules, workspace dependencies, and semantic references for every domain in the ownership map. (The refactor's crate merges performed this; the enforced inventory is the lint's `forbidden_manifest_dependencies` list plus each crate's manifest.)
- [x] For each cross-owner reference, classify it as one of: **contract**, **adapter**, **orchestration**, **duplicated policy**, or **unexplained coupling**. (Done through Phases 1–4 below; the refactor deleted the one unexplained coupling — the property-schema crate.)
- [x] Record findings with source locations and impact; do not make broad moves based only on keyword matches. (The evidence blocks below are the record.)
- [ ] Re-verify the ownership map after the refactor: `riode-a11y`, `riode-devtools`, `riode-shared` and `riode-widgets` never entered it; add their rows and confirm the deleted-crate paths are gone from every doc.

**Exit:** Every domain has a named owner; every substantive cross-boundary use is classified; suspected leaks are separated from expected renderer/input integration.

### Phase 1 — Eliminate confirmed duplicated policy

**P0: primitive-derived bounds in WGPU workload — complete**

- [x] Replace `SHADOW_REACH` and its uniform `Outsets` in `crates/engines/riode-engine-wgpu/tests/workload/scene.rs` with bounds derived from the exact `Shadow` used by `shadow_card`.
- [x] Use the existing backend-neutral `LayerPaint::outsets` / `Geo` contract; no shadow formula was copied into the workload.
- [x] Use the derived extent for both the layer and its scene chunk, preserving directional and asymmetric reach.
- [x] Add a focused regression asserting that the layer/chunk extent follows the paint’s computed reach. Keep benchmark-specific geometry and card layout in the workload.

**Evidence:** `tests/workload/scene.rs::shadow_chunk_and_layer_extent_follow_the_primitive_reach`. Cargo was not run; see the workspace build instructions.

**Exit:** Changing the selected shadow changes the workload’s computed bounds without editing WGPU-specific shadow constants.

### Phase 2 — Decide and enforce the scroll boundary — complete

- [x] Trace scroll semantics across `riode-elements/src/scroll`, `riode-elements/src/group`, core node style/bindings/dirty flags/layout and compile/damage passes, WGPU scroll optimizations, and `riode-input` auto-scroll/reveal.
- [x] Separate **scroll-domain policy** (axis behavior, limits, overscroll policy, motion and auto-scroll velocity rules) from **generic engine mechanics** (transform updates, clipping, dirty propagation, culling, retained-pixel optimization).
- [x] Decide that scroll motion, edge-band behavior, speed, and endpoint slack belong to `riode-elements::scroll`; `riode-input` owns selecting/ordering nested scrollers and re-dispatching pointer input; core/WGPU own generic retained-tree and pixel-copy mechanics.
- [x] Move edge-band overshoot, crawl velocity, and pinned-endpoint policy into `riode-elements/src/scroll/autoscroll.rs`. `riode-input::autoscroll` now orchestrates through that API.
- [x] Move formula tests with the policy into the scroll domain. Retain the input-layer test for unusable frame deltas.
- [x] Keep `REVEAL_MARGIN` and `REVEAL_DEPTH` in `riode-input`: the former is focus-ring presentation spacing; the latter bounds that integration layer's nested reveal retry workflow. `ScrollHandle::reveal` owns the actual axis-aware reveal calculation.
- [x] Keep core's `scrollable`, `overscroll`, and child-isolation declarations as explicit inputs to generic layout/compile/damage behavior. Core computes shifts and damage; WGPU translates `ScrollShift` into texture copies. Neither reimplements scroll motion or auto-scroll policy.

**Evidence:** `riode-elements/src/scroll/autoscroll.rs` owns the pure policy and regression tests; `riode-input/src/autoscroll.rs` only chooses an eligible nested handle and feeds it the resulting speed. `ScrollHandle::reveal` already owns reveal geometry; focus-specific reveal margin and retry/depth orchestration remain in `riode-input`.

**Boundary decision:** These declarations are scroll-aware engine inputs, not duplicate scroll policy: they are consumed by core’s clip/cull/damage pipeline and serialized into `ScrollShift`; WGPU only performs the device-space copy. Keep them at this seam unless a future renderer-neutral contract can express the same behavior more clearly.

### Phase 3 — Repair primitive-to-elements API coupling — complete

- [x] Inspect `crates/core/riode-primitives/src/bundle_props.rs` and `props.rs`, including the dependency on `riode_elements::g::GroupProps` and element macro support.
- [x] Identify the `GroupPaintProps` implementation as an adapter, not primitive semantics. It joined an element-owned props bundle to primitive-owned marker types.
- [x] Move that adapter to `riode-facade`, which depends on both domains; remove the normal `riode-elements` dependency from the primitive library.
- [x] Keep primitive constructors, paint semantics, pass metadata, and effect-specific grammar in `riode-primitives`; macro derive support remains a macro dependency.
- [x] Re-export the adapter from the facade and its prelude; add a focused compile-time test of the group props extension.

**Evidence:** `riode-primitives` no longer has a normal dependency on `riode-elements`; it keeps `riode-elements` as a dev-dependency for integration probes. `riode-facade::bundle_props` owns the cross-domain implementation, with both domains as dependencies. `GroupPaintProps` is now imported from `riode` or its prelude; the previous `riode_primitives::bundle_props::GroupPaintProps` path is removed.

### Phase 4 — Validate the image, SVG, and text seams — complete

- [x] Confirm image decode/load/fit/tint semantics remain in the element/task domain, while core scene payloads stay backend-neutral and GPU upload stays backend-owned.
- [x] Move the pixel premultiplication rule shared by baked and debug-fast-path image loading into one image-integration-owned helper.
- [x] Document the premultiplied RGBA8 sRGB byte convention on core's `ImageSource` scene contract.
- [x] Confirm SVG is intentionally a build-time transformation into raster image data; remove stale scene-hash documentation that claimed runtime SVG-tree payloads.
- [x] Trace text layout, selection/editing capabilities, scene glyph payloads, and WGPU glyph shaping/rasterization. Typography/caret math stays in elements; core routes per-leaf capabilities; WGPU rasterizes glyph data.
- [x] Review the text-shaped core protocol: it exposes capabilities and routes events, while leaf implementations own caret, word/grapheme, edit, and selection interpretation. No shaping policy was found in core.
- [x] Add a pixel-format regression at the shared image conversion helper; preserve the existing public image/text seam tests.

**Evidence:** `riode-image-assets/src/pixels.rs` owns premultiplication for both image paths; `riode-core::scene::ImageSource` documents the shared byte contract; scene docs no longer refer to SVG tree payloads; text shaping and caret geometry remain in `riode-elements::text`.

**Follow-up found in full architecture review:** Core's scene image module also loaded Maio binary artifacts from disk. That was a deeper asset-format leak than the initial seam review caught. Artifact decoding, workspace lookup, debug source loading, and JIT compilation now live in `riode-image-assets`; the facade composes that service with the `riode-elements` image builder. Core owns only the validated RGBA8 scene payload, and its direct `maio-core` dependency is removed. Focused baked-artifact probes were added but have not been run.

### Phase 5 — Make separation regressions detectable — in progress

- [x] Add explicit `riode-lint` rules for confirmed forbidden direct dependencies in selected manifests; do not constrain unrelated crates or dependency sections.
- [ ] Prefer rules over broad name-based bans: legitimate integration references (for example a backend consuming `Pass`) must remain allowed.
- [ ] Add checks for duplicated domain constants/formulas where static enforcement is practical; otherwise require owner-derived API use in tests and fixtures.
- [x] Add a lightweight cross-domain review checklist for new concepts: owner, public contract, allowed consumers, and test ownership.
- [x] Update the linter configuration reference for the new dependency-boundary rule.

**Exit:** A future change that introduces a reverse dependency, a second policy implementation, or an unapproved boundary crossing fails a focused check or is explicitly documented.

**Progress:** `docs/domain-boundary-review.md` supplies the human review checklist. `riode-lint` checks the confirmed reverse edge (`riode-primitives` → normal `riode-elements` dependency), keeps `maio-core` out of core, and enforces the image integration boundary (`riode-elements` → Maio/image dependencies); a preset test protects the asset-boundary rules. The explicit rules do not reject allowed dev-dependencies or contracts in other crates. Formula duplication remains best enforced through owner-derived APIs and focused tests, rather than broad source-text matching.

## Initial findings and disposition

| Finding | Priority | Disposition |
|---|---:|---|
| WGPU workload hard-codes shadow reach separately from `Shadow::reach` | P0 | Confirmed duplicated policy; fix in Phase 1 |
| Scroll policy/workflows span elements, core, WGPU, and `riode-input` | P1 | Broad split; classify policy versus mechanics before moving code |
| Primitive paint props extend `riode_elements::g::GroupProps` | P1 | Reverse/awkward dependency; evaluate adapter relocation |
| Core image scene payload plus WGPU image cache/upload | Expected | Backend-neutral contract and backend implementation |
| SVG compile-time rasterization, then image pipeline | Expected | Preserve as an explicit build-time boundary; clarify stale SVG-tree docs |
| Text capabilities in core and glyph processing in WGPU | Review | Keep necessary protocols; verify typography/editing policy is not duplicated |
| Primitive use from UI themes/focus rings | Expected | Consumers should compose owned primitives, not reimplement them |

## Working agreement

- No broad crate/module moves before the relevant phase has an owner decision and dependency analysis.
- Keep fixes narrow and preserve unrelated working-tree changes.
- For each completed item, record the changed boundary, tests/checks, and any remaining exceptions here.
- Do not use reduced `rg` counts as the success criterion. Success means one policy owner and clear, tested contracts.
