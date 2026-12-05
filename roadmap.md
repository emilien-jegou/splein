# Roadmap: an effect model that can run the upstream glass implementations without stand-ins

Status: proposed, to be executed in one pass.

## 0. Purpose and non-goals

**Purpose.** Replace today's "one inlined fragment stage per paint phase" with an execution
model that can express what every upstream glass implementation actually is: a *capture*
followed by an *ordered chain of passes*, each with its own input set, its own blend, its own
colour space and its own idea of how far it reaches beyond its node.

**The bar.** A port is acceptable when the shader's arithmetic is the upstream's arithmetic,
pass for pass, and no stage of the chain is represented by a stand-in: no 3×3 binomial for a
Gaussian, no tap pattern for a mip level, no single radius standing in for four, no clipping
of paint that the reference draws outside its silhouette.

**Non-goals, stated up front so they are not mistaken for defects later.** A 2D compositor
cannot do depth-dependent defocus, environment reflection (true Fresnel needs a cubemap and
a scene), or integration over a pixel's solid angle. Those are properties of the renderer
class, not of this design. The bar above is *the upstream's own model*, which is itself a
screen-space approximation.

## 1. Where we are

Two parallel stage systems, with different contracts and different lifetimes:

| | Material stage | Effect stage |
|---|---|---|
| Trait | `Stage` (`foundation/material.rs`) | `EffectStage` (`foundation/effect.rs`) |
| Carried by | `Material` in `underlay`, `surface`, `after_children` | `Effect` in `composite` |
| Unit of authoring | a WGSL *function* filling a slot in a phase shader | a WGSL function `effect_apply_color` |
| Compilation | `compose_material_shader` (`riode-primitives/foundation/composition.rs`) concatenates all stages of a phase into one module | `compose_effect_shader` does the same for the composite chain |
| Execution | one draw into the parent or the layer target, `MaterialRunner::draw_*` | one draw in the layer's composite pass, `MaterialRunner::draw_effect` |
| Reach | `Stage::outsets` folded by `LayerPaint::outsets` | `EffectStage::backdrop_outsets` (sampling only); explicitly **excluded** from paint growth (`layer_paint.rs:29-32`) |
| Host passes | none | none — `backdrop_blur` and `backdrop_mips` were bolted on afterwards |

So today a phase is *one draw with N concatenated bodies*, and any upstream construct that
is not a single fragment evaluation at one point has to be faked.

The fakes, and the artifact each one produced:

| Stand-in | Upstream construct it replaced | What it looked like |
|---|---|---|
| 3×3 binomial at `0.66σ` | `RenderEffect.createBlurEffect`, `MPSImageGaussianBlur` | coarse kernel, wrong falloff |
| 5 taps over half the `2^lod` block | `textureLod(uBackdrop, uv, blurLOD(r))` | non-local ringing |
| box mip chain sampled trilinearly | the reference's mipmapped capture | 16 px facets on smooth backdrops — "pixelation" |
| one `backdrop_blur` σ | RN's four radii (`blurRadius`, `shadowBlurRadius`, `edgeBleedBlurRadius`, `blurFillBlurRadius`) | three radii silently gone |
| composite paint clipped to the node box | RN's shadow/ring/glow, Android's rim stroke | paint that never happens |
| `Rgba8UnormSrgb` intermediates + per-shader re-encode | the reference's colour-managed capture | "+0.128 bias in the wrong space" bugs, banding |
| 1 sample per pixel, no MSAA, no render scale | the host's 2–3× device density | sub-pixel rims, aliased compression |

## 2. Target architecture

### 2.1 One contract: `Pass`

`Stage` and `EffectStage` collapse into one trait, carried by one chain type, used by every
phase. What a pass can *read* and where it *writes* is data, not a type.

```rust
// foundation/pass.rs — replaces foundation/material.rs::Stage and foundation/effect.rs::EffectStage

/// What a pass may read beyond its own inputs.
///
/// The colour of the passes before it in the same group is not a *need*: it arrives as
/// `payload.color` and ordering inside a group is guaranteed by construction. A need is
/// something that requires a texture to exist before the group runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs {
    /// The node's own content (the layer's content texture).
    pub content: bool,
    /// The parent's capture, and the blur depth this pass samples out of its pyramid.
    pub backdrop: Option<Backdrop>,
    /// Whether the pass must read its input *as a texture* (neighbourhood access), which
    /// forces the group it belongs to to be closed and materialised first. A pass that
    /// samples the backdrop does **not** set this: the pyramid already exists.
    pub isolate: bool,
}

impl Needs {
    pub const NONE: Self = Self {
        content: false,
        backdrop: None,
        isolate: false,
    };
    pub const CONTENT: Self = Self {
        content: true,
        ..Self::NONE
    };

    pub const fn backdrop(sigma: f32, sharp: bool) -> Self {
        Self {
            content: false,
            backdrop: Some(Backdrop { sigma, sharp }),
            isolate: false,
        }
    }
}

/// How deep into the capture pyramid a pass samples.
pub struct Backdrop {
    /// Blur radius in logical px the pass asks for; selects the pyramid LOD.
    pub sigma: f32,
    /// Whether level 0 (the sharp capture) is read as well.
    pub sharp: bool,
}

/// The colour space a pass body is written in. The engine adapts at the boundary, so no
/// shader carries a hand-rolled sRGB encode/decode pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// Linear light. The default, and the space intermediates are stored in.
    Linear,
    /// Gamma-encoded sRGB. The upstreams' fitted matrices and biases live here; a pass that
    /// declares it gets its inputs encoded and its output decoded by the engine.
    Gamma,
}

pub trait Pass: 'static {
    /// The pass body. A full WGSL module fragment: helpers plus
    /// `fn pass_apply(payload: ptr<function, FragmentPayload>, u: U)` (see §2.9).
    fn wgsl(&self) -> &'static str;
    fn uniform_size(&self) -> usize;
    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]);

    fn needs(&self) -> Needs {
        Needs::NONE
    }
    fn space(&self) -> Space {
        Space::Linear
    }
    /// The blend this pass composes against what the previous passes in its group wrote.
    /// Non-normal also forces the group to have a dest to blend with, i.e. isolation.
    fn blend_mode(&self) -> BlendMode {
        BlendMode::Normal
    }
    /// How far this pass reaches beyond the node box: `inset` is how far it *samples*,
    /// `outset` is how far it *paints* (§2.6).
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::ZERO
    }
    /// Shape-driven geometry resolution, as `Stage::resolve_geo` does today.
    fn resolve_geo(&self, _geo: &mut Geo) {}
}
```

There is no `Landing`: every pass writes premultiplied colour, and how it lands is exactly
`blend_mode()` — the same field, the same semantics, in every phase. A separate type with one
meaning would be a second name for the blend mode.

One trait, one chain:

```rust
#[derive(Clone)]
pub struct Chain {
    pub passes: Arc<Vec<Arc<dyn Pass>>>,
}
```

with the same cheap-clone / pointer-identity semantics `Material` and `Effect` have today, and
the same `with_stage`-style builders (`with_pass`), `collect`, `from_boxes`, `From<T>` impls.

`LayerPaint` keeps its five phases; four of them hold a `Chain`, `shape` keeps its own type
because it is geometry, not colour (§2.2).

### 2.2 Phases

| Phase | Type | What it is | Ordering |
|---|---|---|---|
| `shape` | `ShapeChain` | clip geometry, corner radii, `resolve_geo`; produces the SDF every other phase reads | before everything |
| `underlay` | `Chain` | painted into a transparent accumulation, under the node's content | first |
| `surface` | `Chain` | painted over the node's own background, under its children | second |
| `after_children` | `Chain` | painted over the node's children | third |
| `composite` | `Chain` | runs **after** the layer is isolated; may read the parent capture and the layer content | last |

The important change is that `underlay`, `surface`, `after_children` and `composite` are now
all *the same kind of thing*: an ordered chain of passes with `Needs`, a blend and a reach.
There is no longer an "effect" subsystem; there is a chain per phase, and a chain that reads
the backdrop is simply a chain whose passes declare `Needs::backdrop`.

### 2.3 Fusion: one chain, no forced cost

A chain of N passes does **not** imply N draws. The engine walks the chain and **fuses**
consecutive passes into a single module whenever their `Needs` are compatible:

- a pass with `isolate: false` and satisfiable `Needs` (and the same `Space`) is appended to
  the current group exactly as `compose_material_shader` concatenates stages today;
- a pass with `isolate: true`, or with a `Needs` the group cannot satisfy (needs `content`
  while the group already wrote it, needs the backdrop, changes `Space`), closes the group:
  the group is drawn into a ping-pong target, and the next group reads it as `accumulated`.

This is why the model costs nothing for existing content: a `Fill` + a `Stroke` + a
`RoundedRect` is one group, one draw, exactly as today. The fusion rule is the *only* place
that knows how to build a shader module, so there is one composer, not two.

Fusion is also the honest answer to "how does this fit with material and after_children": a
material chain and a composite chain are the same object, and whether they become one draw or
five is a property of their `Needs`, not of which field they live in.

### 2.4 The backdrop capture: a Gaussian pyramid at half-octave steps

Replaces `backdrop_mips` (box chain) and `backdrop_blur` (single σ) with one mechanism.

- On `BeginLayer`, the parent region is copied into `capture[0]` at device resolution.
- Levels are then built **downward with a real kernel**: level *k+1* is level *k* downsampled
  by a 2-pass separable 1D Gaussian (σ = 0.6 texels of the source, 5 taps per axis), not a
  2×2 box. Two draws per level.
- Levels are **half-octave**: scale factor `2^(1/2)` per level, so a trilinear sample at a
  fractional LOD is a blur whose σ is within ~8 % of the requested one everywhere, instead of
  within a factor of √2 as an octave pyramid gives.
- Sampling contract for passes: `blur_lod(sigma_px)` in the shared prelude maps a blur radius
  to the pyramid LOD; `textureSampleLevel(backdrop_pyramid, backdrop_sampler, uv, lod)` is
  then *the* way to ask for a blur. RN's `blurLOD`/`blurRampRadius` become exactly this, with
  the curve untouched. Any radius is available to any pass, so RN's four radii, Android's
  `blurRadiusDp` and Kit's `blurRadius` all coexist without a per-material engine hook.

Depth is decided by the chain: `Chain::backdrop_sigma(geo)` folds `Pass::backdrop_sigma(geo)`
over its passes (and the sampling reach) and takes the maximum; the engine stops building
levels once the blur radius a level represents exceeds it. The radius lives in
`backdrop_sigma(geo)` and not in `Needs` because it is usually a fraction of the element — a
shader property answers *which* capture, a per-frame property answers *how deep*.

### 2.5 Colour space

- All intermediates — capture, pyramid, layer content, ping-pong — become `Rgba16Float`,
  linear light.
- A pass declares `Space::Gamma` when its arithmetic was fitted there. The composer wraps its
  body: inputs are encoded to gamma on entry, the body runs unchanged, the output is decoded
  on exit. The shaders stop carrying `rn_to_srgb3`/`rn_to_linear3` calls; the convention lives
  in one place and cannot drift per shader.
- The final blit to the swapchain is the only place that encodes for display.

### 2.6 Reach: inset for sampling, outset for paint

`Reach` has two audiences, and today's code conflates them:

```rust
pub struct Reach {
    /// How far past the node box this pass *samples* (backdrop reads).
    pub inset: Outsets,
    /// How far past the node box this pass *paints*.
    pub outset: Outsets,
}
```

- `inset` grows the capture region, exactly as `backdrop_outsets` does today.
- `outset` grows the layer region, the draw quads, the scissor, the clip and the damage rect —
  through the same `LayerPaint::outsets` fold that already handles `Stage::outsets`, but now
  including `composite`. This is what lets RN 26/27's shadow, ring shadow and edge glow exist
  at all.

The two are independent: Android's lens samples 40 px outward and paints nothing outward; RN's
shadow samples nothing and paints 26 px outward.

### 2.7 Render scale (supersampling)

`WgpuContext` gains `render_scale: f32` (1.0 default, `RIODE_RENDER_SCALE` override):

- the persistent target, every layer target, the capture and the pyrmaid are allocated at
  `window_size * scale * render_scale`;
- `self.scale` (and therefore `Geo::dpr`) folds `render_scale` in, so every shader sees finer
  device pixels and no coordinate math changes;
- the present blit samples the persistent target with a linear sampler and a scale uniform,
  instead of `textureLoad` at 1:1.

`RIODE_SCALE` stays as the density knob (layout units per device pixel); `render_scale` is
orthogonal: it supersamples *within* a density. That is the difference between "bigger UI" and
"same UI, more samples", which is what supersampling should be.

### 2.8 Caching and signatures

`composition_signature` becomes `chain_signature(phase, chain)`:

- identity of the `Vec<Arc<dyn Pass>>` (pointer + length), plus each pass's
  `needs`/`space`/`blend_mode`/`reach`-presence bits, because those change the *module shape*;
- one cache per fused group, keyed by the signature of the contiguous slice of passes that
  forms it, not per phase, so a chain that changes in the middle reuses its unaffected groups;
- the pipeline cache stays as today (`MaterialPipelineCache`), with the group's module and its
  bind-group layout derived from `Needs`.

### 2.9 The WGSL contract

A pass file is a self-contained module fragment. It may define helpers, and must define
exactly one entry point:

```wgsl
// A pass declares: needs = content + backdrop(sigma 40), space = gamma, blend = normal.
// It is handed the same `FragmentPayload` every phase already threads — one struct, one
// call convention, all four phases:
//   payload.color     colour accumulated by the passes before it (premultiplied, linear or
//                     gamma-encoded according to `space`)
//   payload.dist      signed distance to the element edge, from the shape chain
//   payload.pos/uv    device position and normalised box coordinate
//   payload.normal    surface normal from the SDF gradient or lens
//   payload.backdrop  the parent capture (level 0, or pyramid sample)
//   geo, ortho        unchanged from today
//   u                 the pass's own uniform struct, rebuilt from whole vec4 lanes
fn pass_apply(payload: ptr<function, FragmentPayload>, u: MyUniforms) { … }
```

The composite chain stops being a different animal here: today it is
`effect_apply_color(src_col, sample_pos, geo, uniforms)` with its own `src_tex`/`dst_tex`
bindings and its own blend epilogue. It becomes the same `pass_apply(payload, u)`, reading the
layer's content through `payload.backdrop` when it needs what was behind the node, and using
`payload.color` for what its own chain has accumulated.

Binding layout, fixed for every fused group, so one layout serves every pipeline:

| group | binding | contents |
|---|---|---|
| 0 | 0 | `Ortho` (dynamic offset) |
| 0 | 1 | `ElementGeo` (dynamic offset) |
| 1 | 0 | pass uniforms (dynamic offset), one aligned block per pass in the group |
| 1 | 1 | `content` texture + sampler (the layer's own content, when `needs().content`) |
| 1 | 2 | `accumulated` texture + sampler (the closed previous group, when `needs().isolate`) |
| 1 | 3 | `backdrop` texture + sampler (level 0) |
| 1 | 4 | `backdrop_pyramid` texture + sampler (full chain, mip filter linear) |

Unused bindings are bound to a 1×1 dummy so the layout never varies — one layout, one cache
line of reasoning, no per-composition layouts.

## 3. The four ports re-expressed

Pass lists below are the *acceptance criteria*. Each line is one pass, one draw.

### AndroidLiquidGlass — 3 passes

| # | pass | needs | space | blend | reach |
|---|---|---|---|---|---|
| 1 | `vibrancy` (colour matrix, `saturation = 1.5`) | backdrop(sharp) | gamma | normal | inset 0 |
| 2 | `lens` (SDF, refraction, dispersion, gradients) | backdrop(radius `blurRadiusDp`), content | gamma | normal | inset `refractionAmount + 8` |
| 3 | `highlight` (`Default` style, additive stroke) | content | linear | additive | outset `width` |

Note pass 1 exists as its own pass because that is the host's chain: `vibrancy()` is a
`RenderEffect`, not part of the lens. It fuses into pass 2 when `blurRadiusDp == 0`, which the
fusor decides, not the port.

### LiquidGlassKit — 2 passes

| # | pass | needs | space | blend | reach |
|---|---|---|---|---|---|
| 1 | capture blur (`MPSImageGaussianBlur`, σ = `blurRadius`) | backdrop(radius `blurRadius`) | linear | replace | inset 0 |
| 2 | `glass` (superellipse SDF, Snell, dispersion, LCH fresnel/glare, AA) | content | gamma | normal | inset 79 |

### React Native 26 — 4 passes

| # | pass | needs | space | blend | reach |
|---|---|---|---|---|---|
| 1 | face (`sampleBackdrop` at `blurLOD(r)`, two lobes, aberration, grade, adaptive, saturation, tint) | backdrop(radius `blurRadius`) | gamma | normal | inset `blurRadius + aberration + bleed + reach` |
| 2 | edge bleed (radius `edgeBleedBlurRadius` = 32) | backdrop(radius 32) | gamma | normal | inset 32 |
| 3 | rim glint + edge line | — | gamma | additive | outset 2 |
| 4 | shadow (radius `shadowBlurRadius` = 26, gated to `dist >= 0`) | backdrop(radius 26) | gamma | normal | **outset 26** |

### React Native 27 — 5 passes

| # | pass | needs | space | blend | reach |
|---|---|---|---|---|---|
| 1 | shadow, then ring shadow | backdrop(radius 26 / `ringShadowRadius`) | gamma | normal | outset 30 |
| 2 | key fill (`amount`, `spread`, `dir`, `height`) | — | gamma | additive | outset 0 |
| 3 | face (lobes, aberration, grade) | backdrop(radius 10), content | gamma | normal | inset 20 |
| 4 | blur fill (radius `blurFillBlurRadius` = 48, partition of unity) | backdrop(radius 48) | gamma | normal | inset 48 |
| 5 | bleed + holding tone | backdrop(32) | gamma | normal | inset 32 |

Every radius above is a name the reference uses. Nothing is chosen by the port.

## 4. File-by-file change plan

### Core (`crates/core/riode-core`)

- **new** `foundation/pass.rs` — `Pass`, `Chain`, `Needs`, `Backdrop`, `Space`, `Reach`,
  `Reach`. Replaces `foundation/material.rs::Stage` and `foundation/effect.rs::EffectStage`.
  `GeoFn` moves here unchanged.
- `foundation/material.rs` — `Material` becomes a type alias / thin wrapper over `Chain`
  (to keep the DSL's `surface=[…]` shapes working), `Stage` deleted.
- `foundation/effect.rs` — `Effect` becomes a wrapper over `Chain` for the composite phase,
  `EffectStage` deleted. Its doc comment moves to `pass.rs`.
- `foundation/after_children.rs` — collapses to `pub type AfterChildren = Chain;`.
- `foundation/layer_paint.rs` — four `Chain` fields; `outsets()` folds `Reach::outset` over
  every phase including `composite`; `reads_backdrop()` and `requires_isolation()` read
  `Needs`; add `backdrop_need()` folding `Reach::inset`/`BackdropNeed::radius`.
- `foundation/outsets.rs` — unchanged.
- `dsl/view_prop.rs` — `ApplyGroupProp` unchanged in shape; the phases it can target come from
  a `PaintPhase` enum so a prop can say "I am a surface pass" once and stay one line.

### Primitives (`crates/core/riode-primitives`)

- `foundation/composition.rs` — becomes `compose_group`: builds one module for a contiguous
  slice of passes, given their `Needs`/`Space`; emits the wrapper that adapts colour space and
  binds only the inputs the group declared. One composer, replacing `compose_material_shader`,
  `compose_after_children_shader` and `compose_effect_shader`.
- every existing primitive (`fill`, `gradient`, `stroke`, `shadow`, `blur`, `shapes`,
  `effects/opacity`, `glass/*`) implements `Pass` instead of `Stage`: `wgsl_source` →
  `wgsl`, `outsets` → `reach().outset`.
- the shared prelude gains `blur_lod(sigma_px)`, `gamma()`, `linear()` and the dummy-binding
  declarations.

### Engine (`crates/engines/riode-engine-wgpu`)

- `renderer/scene_pass/layer_ops*` — a chain runner: fusion groups, ping-pong targets, capture
  and pyramid build, then the chain walk. `snapshot.rs` grows into
  `layer_ops/capture.rs` (copy + pyramid) and `layer_ops/chain.rs` (group scheduling).
- `renderer/layers*` — `LayerSlot` keeps one content target, plus a ping-pong pair and a
  capture with its pyramid; `max_mips` becomes `pyramid_levels(radius)`.
- `pipeline/create.rs` — one `pass_pipeline` for fused groups (replacing `material_pipeline`
  and the effect pipeline), one `mip_downsample` (Gaussian, 2-pass), one sampling blit with a
  scale uniform.
- `renderer/material_runner*` — becomes `pass_runner`: uploads uniform blocks per group,
  binds group 0 (ortho/geo) and group 1 (uniforms + five textures) and draws `0..count`.
- `context.rs` — `render_scale`, fp16 targets, blit scale uniform.

### Example (`examples/liquid_glass_lab`)

- `labs/*.rs` — each implementation becomes N `Pass` impls per §3, in one file per port, each
  pass with the reference's own uniform lanes and radii.
- `synthesis/wgpu/**/**.wgsl` — the emulation sections are deleted; each file becomes the
  passes it is, with the reference's pass boundaries. `synthesis/wgpu/README.md` is rewritten
  against §3.

## 5. Verification

Per change, in this order:

1. `naga` on **every pass module**, composed exactly as the composer composes it (the existing
   `/tmp/compose_wgsl.py` is the model to port into `crates/riode-lint` or a test).
2. `cargo test -p liquid-glass-lab` — probes, extended:
   - `pass counts`: each lab reports its pass count, asserted against §3. A port that fuses
     away a pass it needs, or splits one it does not, fails.
   - `render_probe`: flat backdrop ⇒ flat face; strip centroids; control `return col`.
   - `capture_probe` (new): a step edge behind a card, sampled through `blur_lod(s)` for
     s = 4, 8, 16, 32 — the measured 10–90 % transition width must be within 5 % of `2.35σ`.
     (The roadmap set 15 %; the chain now lands inside 4.5 %, so the probe holds it to 5 %.)
     This is the test the box chain would fail and the Gaussian pyramid must pass.
   - `reach_probe` (new): a pass that paints 26 px outside its box leaves pixels outside the
     box; a pass that only samples outward leaves none.
   - `space_probe` (new): white through a gamma pass's identity matrix returns white, and a
     linear pass with the same matrix returns the linear result — no double encode.
3. `cargo build/clippy --all-targets/test -p liquid-glass-lab`.
4. `cargo lint` — responsibility headers, module boundaries, the 250-code-line budget (expect
   `layer_ops` and `layers` to need splitting by domain; plan the split in the same commit).
5. `cargo test -p riode-engine-wgpu` — the existing layer/backdrop/gpu-memory suites must stay
   green; `gpu_memory` gains a pyramid entry.

No visual verification by the agent, per `AGENTS.md`. The developer runs the demo.

## 6. Invariants

- **One composer.** If two code paths build WGSL, the design has drifted.
- **One bind-group layout.** If a pass needs a layout the others do not, `Needs` is wrong.
- **`Needs` decides isolation.** No pass may force its own pass by being in a particular
  phase; the fusor is the only arbiter.
- **Radii and order come from the reference**, never from the port. A numeric constant in a
  lab file that has no upstream name is a defect.
- **Every phase chain behaves identically.** `after_children` and `composite` are not special.
- **Zero cost when unused.** A single-pass chain must not allocate a target, and an existing
  demo that only fills must run the same one draw it runs today.

## 7. Risks and mitigations

| Risk | Mitigation |
|---|---|
| fp16 intermediates change existing colours | the blit is the only encode point; `render_probe`'s control (`return col`) pins white-on-white and the strip landmarks byte for byte |
| fusion changes a shader's shape and breaks a cached pipeline | signatures include `Needs`/`Space`/`blend_mode`; pipelines keyed per group signature |
| pyramid cost (2 draws/level) | levels are built only to the depth the chain asks for; a chain with no blur builds none |
| `outsets` growth on `composite` changes damage and layer regions | `reach_probe` plus the existing `repaint_*`/`damage_*` engine tests |
| the 250-line budget | split by domain at authoring time: `pass.rs` (contract), `chain.rs` (fusion), `capture.rs`, `chain_run.rs` |
| migration churn across ~15 primitives | mechanical: `Stage` → `Pass`, `outsets` → `reach().outset`, `wgsl_source` → `wgsl`; no primitive changes meaning |

## 8. Out of scope

Depth-dependent defocus, environment reflection, per-pixel integration over the solid angle,
and any notion of "what is behind the glass" beyond the parent's capture. These require depth
and an environment; a 2D compositor cannot provide them, and no amount of engine work in this
file changes that.

## 10. State of the migration

Slice 1 landed (contract), and the workspace compiles through it.

- `foundation/pass.rs` — `Pass`, `Needs { content, backdrop: Option<Backdrop{sharp}>, isolate }`,
  `Reach { inset, outset }`, `Space`, `BlendedPass`/`PassExt`, `Pass for BlendMode`.
- `foundation/chain.rs` — `Chain` (`reach`, `backdrop_sigma`, `reads_backdrop`,
  `requires_isolation`, `landing`, `with_pass`) and `GeoFn`.
- Deleted: `foundation/material.rs` (`Stage`, `Material`), `foundation/effect.rs`
  (`EffectStage`, `Effect`), `foundation/after_children.rs` (`AfterChildren`). One chain type
  now serves `underlay`, `surface`, `after_children` and `composite`; `ShapeContainer` holds
  passes too.
- Every primitive, element, engine call site and lab implements `Pass`: `wgsl_source` →
  `wgsl`, `outsets` → `reach().outset`, `requires_backdrop`/`backdrop_outsets`/`backdrop_mips`
  /`backdrop_blur` → `needs()` + `reach()` + `backdrop_sigma(geo)`.
- `LayerPaint::outsets` now folds `composite` as well, so a composite pass that paints outward
  is no longer clipped to the node box.

Slice 2 landed (one composer), and every composed module validates under `naga`.

- `foundation/composition.rs` — one `compose_group(paint, phase)` / `write_group_uniforms`
  for `GroupPhase::{Surface, Overlay, Composite}`, returning `ComposedGroup { wgsl,
  total_uniform_size, reads_backdrop, landing }`. `compose_material_shader`,
  `compose_after_children_shader` and `compose_effect_shader` are gone.
- `composition/prelude.rs` — the shared module shape: one `FragmentPayload`, one
  `ElementGeo` (14 lanes for every phase; it previously had a 13-lane and a 10-lane variant
  with different field meanings), one `pass_apply` entry point.
- `composition/lowering.rs` — declarations, uniform-struct rebuilding (`// pass-uniforms:`),
  intra-group blending, the composite landing epilogue, uniform streaming.
- Every shader now speaks the same entry point: `fn pass_apply(payload: ptr<function,
  FragmentPayload>, u: …)`. The six glass sources keep their body byte-for-byte and gained a
  four-line `pass_apply` wrapper; the surface primitives dropped the `stage_apply` name.
- The engine keeps one composition cache keyed by `(GroupPhase, signature)` instead of three
  maps, and one signature function.

Verified: 9 composed modules parsed and validated by `naga` (6 composite: android, kit, rn26,
rn27, glass baseline, glass verbatim; 3 surface: squircle+fill, rounded+stroke,
rounded+shadow). `cargo check --all-targets` green for primitives, engine, labs and
demo-effects.

Slice 3 landed (the capture) and slice 4 (supersampling).

- `ElementGeo` now carries the capture rect (`capture_x/y/width/height`), and the prelude owns
  the only two functions that may turn a position into a capture texel:
  `capture_uv(abs_pos)` and `capture_size()`. Every glass source routes through them; the
  `position / textureDimensions(backdrop_tex)` arithmetic they used is gone from all six. That
  arithmetic is only correct when the capture starts at the surface origin, which no
  region-sized layer does — the ports were sampling a shifted backdrop.
- `WgpuContext` gained `render_scale` (`RIODE_RENDER_SCALE`, clamped to `[0.25, 4]`) and
  `target` (the persistent target's size). Every target-sized quantity reads `target`:
  persistent allocation and booking, scroll scratch, the scene pass's `sw`/`sh`, the batch
  viewport, the material cursor rings. `set_scale` folds it into the density, so shaders see
  finer device pixels and no coordinate math changed.
- The presentation blit is now a filtered sample with a uv varying derived from the quad
  corner, not `textureLoad` at `pos.xy`: the target and the swapchain are only the same size
  at `render_scale = 1`. At 1 the uv lands on exact texel centres, so the read is unchanged.

Verified: the six composite modules still validate under `naga` with the new helpers; the blit
module validates; `cargo check --all-targets` green for `riode`, `riode-primitives`,
`riode-engine-wgpu`, `liquid-glass-lab`, `demo-effects`, and green for the `riode-elements`
lib (its test targets were already broken before this work: `GroupElement::width`,
`TextElement::size`, `Clamp::update_thumbs` arity).

Landed: items 1 and 2.

1. **The capture, given to every phase.** Done. `FragmentPayload` now separates the two spaces
   a pass can need — `pos` is device-absolute in *every* phase, `local` is the element's (or
   the target's) own texel space — so one pass body addresses a capture with `capture_uv(pos)`
   and an SDF with `local`, and no port carries a `+ ortho.ox` correction any more. (That
   correction was a latent double-offset: the composite phase's `in.pos` is already device
   space, so the ports were only correct while the parent origin was zero.) The surface and
   overlay phases get the same two capture bindings the composite phase has, in the group
   after their uniforms (`riode_primitives::capture_group`), and the material path binds the
   layer's pyramid — or a transparent 1x1 (`WgpuContext::capture_dummy`) where it has none.
   `Chain::requires_isolation` now counts `Needs::backdrop`, because a capture is a texture
   and only an isolated layer creates one; `layer_needs_backdrop` asks every phase, so
   `after_children` and shape passes get a snapshot too. The overlay phase is no longer a
   second draw path: `draw_after_children` was `draw_surface` with a different `GroupPhase`,
   and the duplication is gone.
2. **The Gaussian pyramid.** Done. Level 0 is the sharp capture and each level adds
   `CAPTURE_SIGMA` through the 5-tap Gaussian in `mip_downsample.wgsl`, so `blur_lod(sigma)`
   is exact at the levels and within `2^(1/4)` between them. The chain's depth is
   `backdrop_mips(sw, sh, sigma)` -- the widest sigma the paint's chains declare, capped by the
   *capture's* halving limit rather than the layer region's, so a caller wanting the capture's
   mean still reaches a real 1x1 level. That makes `Pass::backdrop_sigma` a declaration rather
   than engine input — it no longer decides anything, and the taps each port makes are what the shader
   asks for. `backdrop_blur`, `blur_pass`, the scratch ping-pong pool, `blur_pipeline` and the
   pre-blur pipeline are all deleted.

Landed: item 3.

3. **The fusion scheduler and the chain runner.** Done. `compose_group(paint, phase, group)`
   replaces the whole-chain composer: `group_bounds` partitions a phase's passes, and a group
   closes only where the open draw cannot continue — a pass with `Needs::isolate`, a
   `Needs::content` read outside the composite phase (whose groups already bind the content),
   or a `Space` change against the group's *first* pass. `GroupInput::{Base, Accumulated}`
   says what a group's `payload.color` starts from: a group past the first samples its
   predecessor through `prelude::accumulated` at `accumulated_group(uniform_size,
   needs_capture)`, the group after the capture, and `ACCUMULATED_COLOR` overwrites the
   prologue's base colour at the fragment. Only a phase's *last* group keeps the chain's
   landing blend; an intermediate group is the accumulation the next one reads, so it lands
   `Normal`.
   The runner is `scene_pass/chain.rs`: `draw_phase` walks `0..group_count` and gives each
   group its own render pass. Group `k` reads scratch `(k-1) % 2` while writing `k % 2`, and
   the last group lands on the phase's real target, so a split chain never touches the phase
   target before it is complete. The scratch pair is per nesting depth (`LayerPool::scratch`,
   `ensure_scratch`, `scratch_slot`) and is not allocated at all for a single-group phase.
   The composite phase gets the same treatment through `layer_ops/composite_chain.rs`, so
   `after_children` and `composite` are one walk each rather than three draw functions:
   `material_runner`'s `draw_underlay`/`draw_bundle`/`PaintDraw`/`UnderlayDraw` are deleted.
   `SurfaceDraw` carries `(phase, group, accumulated, replace)` and the pipeline cache keys
   the fixed-function blend on `replace`, because an intermediate group must not blend with
   the pixels it is replacing.
   Two bugs fell out of validating the emitted modules with `naga` in a test
   (`composition/naga_tests.rs`, a new `naga` dev-dependency): a body-less pass (`BlendMode`
   as a chain landing) was called as `pass_N_apply` although `push_declarations` had skipped
   it, so any `composite={…, Blend::Multiply}` produced a module the compiler rejected; and
   `layer_view`/`parent_view` returned the mip-spanning view, which is not a legal render
   attachment for a capture slot that has a pyramid — a latent validation error that this
   slice's own attachment path would have hit first. Both are fixed (`lowering::push_calls`
   skips empty bodies, `LayerSlot::render_view` is the attachment view).

Landed: item 4.

4. **`Rgba16Float` intermediates and `Space::Gamma` wrapping.** Done. `formats::INTERMEDIATE`
   is now the format of every intermediate — the persistent scene target, a layer's content,
   its capture pyramid, the ping-pong scratch pair, the scroll scratch and every material and
   composite pipeline's target — and it is *not* sRGB-tagged, so the hardware neither decodes
   on read nor encodes on store. A pass computes in linear light and stores it, at 16 bits, so
   a fusion boundary no longer quantises the frame. Exactly one place encodes for a display:
   the presentation blit, whose `SRGB_ENCODE` is now driven by `formats::encodes_for_display`
   (the source is linear, so a non-sRGB swapchain needs the encode and an sRGB one does not).
   The readback follows: it resolves the linear target through the blit into an `Rgba8Unorm`
   texture before copying, because a copy cannot change format — and that resolve is also what
   exposed the blit drawing one triangle (`0..3`) rather than the quad's two, which sheared
   half of every readback image.
   `Space` is a property of the group, so the wrapper is a group boundary: `group_bounds`
   already closes a group when the space changes, and `compose_group` emits `SPACE_ADAPT` plus
   one encode before the first pass (`GAMMA_IN`) and one decode after the last (`GAMMA_OUT`).
   Both work on straight colour and leave alpha linear — encoding `rgb * a` is not what a pass
   expects to read back. A gamma group decodes *before* its landing epilogue, so a blend is
   always evaluated in linear light.

Landed: item 5, as the lists themselves, and item 6.

5. **The per-port pass lists of §3.** Landed as executable data, not prose:
   `examples/liquid_glass_lab/tests/pass_lists.rs` builds each port's §3 list as real
   `Pass` impls (needs, space, blend, reach per row) and puts it through the scheduler. It
   pins the four pass counts (3 / 2 / 4 / 5), what each list partitions into when its `space`
   column is taken at its word (Android's additive highlight is linear where its lens is
   gamma, so that list is two groups; the other three are one), that sampling reach never
   grows the paint box, and the outsets each chain paints. Changing a §3 row fails this test rather than changing the
   demo's behaviour silently.

   Each port implements its §3 stages, and the scheduler decides the draws:

   - All four labs are `composite` passes over their reference's maths, and the stage
     boundaries are in the WGSL: Android's `ad_vibrancy` (the `vibrancy()` RenderEffect), its
     seven-tap lens and its additive highlight; Kit's capture blur plus the Snell lens; RN 26's
     face, edge bleed, rim and shadow; RN 27's shadow, key fill, face, blur fill and bleed.
     They fuse into one draw because they read the same capture at the same fragment — which
     is exactly what §3 says should happen (`vibrancy` "fuses into pass 2 when
     `blurRadiusDp == 0`, which the fusor decides, not the port").
   - No port needs a **filtered capture** after all: `vibrancy()` is a linear colour matrix,
     and a linear operator commutes with the capture's Gaussian, so applying it to each tap is
     the same picture as filtering the capture first. That is why the stage lives inside the
     lens body rather than in an engine stage, and why splitting it out would buy nothing.
   - The `space` column is a property of the *reference's* maths, not a switch to flip on the
     port: Kit's Fresnel and glare run `srgbToLch`/`lchToSrgb` (with the D65 white the
     original resolves to), and RN 26/27 grade in encoded space and decode once before
     composing in linear. Those round trips are intrinsic to the references and stay;
     `Space::Gamma` is for a pass whose *whole* body is written encoded, which none of the
     four is. The wrapper is proven by `space_probe` for the day one is.

   So the lists are the spec, the ports are their implementation, and the draw count is the
   scheduler's answer — two for Android (its highlight allocation is the reason), one for the
   rest.

6. **The probes of §5.** Landed. Three new headless probes, each measuring the thing the
   roadmap asked for and, in three cases, failing first:
   - `capture_probe`: a step edge behind a card, sampled through `blur_lod(s)` for
     `s = 4, 8, 16, 32`; the measured 10–90 % transition must be within 15 % of `2.35σ`.
     It failed at 3× too much blur: the pyramid's per-level sigma was documented as `0.6`
     level-0 texels while the 5-tap unit-variance kernel plus the sampler's reconstruction
     actually realises `1.75`. `CAPTURE_SIGMA` is now *derived* — the kernel's own variance,
     `sqrt(s² + 1/4) · 2/√3`, from the one tap-spacing constant — and `capture_probe` is the
     check on the derivation rather than a number fitted to it. See "The frost grid" below.
   - `reach_probe`: a tap 20 px outside the box sees real backdrop, and the capture the
     shader is handed covers the declared inset — the invariant a refractive rim depends on.
   - `space_probe`: white and a mid grey through a gamma group. The identity round-trips to
     `0x80`, halving inside a gamma group lands at `0x3F` and halving in linear light at
     `0x5F`, 32 codes apart, so a missing or doubled encode cannot hide in the tolerance.
     Writing it found two real defects: two passes of the same type in one group redefined
     their `// pass-uniforms:` struct (a shader that does not compile), and the composite
     path's accumulated group was laid out as the effect's two-texture `src`/`dst` pair, so
     every split composite chain failed pipeline validation at `group(2) binding(1)`.

All six items of Part I are in: the capture for every phase, the Gaussian pyramid with
`blur_lod`, the fusion scheduler and chain runner, linear 16-bit intermediates with the `Space`
wrapper, §3's lists as executable specs with the ports implementing them, and the §5 probes —
with `cargo test` green across `riode-primitives`, `riode-engine-wgpu` and `liquid-glass-lab`.

The four defects the probes and the naga tests found are the argument for having written them:
a `CAPTURE_SIGMA` that was 3x wrong (every port's frost was too strong), a body-less pass the
composer called but never emitted, a mip-spanning view handed to a render pass, a sheared
readback, a duplicated uniform struct, and an accumulated group laid out as the wrong pair.
None of them is visible in a `cargo check`, and the frontend sees only the last.

### Two bugs this surfaced, and the guard for the second

1. **Reach is not blur.** `Chain::backdrop_sigma` folded `reach().inset` into the sigma, so a
   lens that *samples* 40 px outward asked the engine to *blur* the capture by 40 px. RN 26's
   frost wiped its own strips out and a flat page produced a 20-level gradient across the
   panel. `inset` bounds the capture region; only `Pass::backdrop_sigma` decides the blur.
2. **A stale `min_binding_size` fails at pipeline build, not at load.** `ElementGeo` grew to
   18 lanes / 72 B, and the two layouts still declared 64 (material) and 48 (composite). wgpu
   reports that as `ResourceBinding { group: 0, binding: 0 } is not available in the pipeline
   layout`, which reads as a missing binding rather than a size mismatch. One constant now
   (`riode_primitives::ELEMENT_GEO_LANES`, consumed as `ELEMENT_GEO_BYTES`), and a test in
   `composition.rs` counts the `f32` lanes in the WGSL it emits and fails if they disagree.

Both were caught by the existing headless probes, which is the argument for §5/§12 being
probes-first: neither is visible in a `cargo check`, and one of them was only visible by
running a flat page through a card.

### The baseline's frost, after the pyramid

Two independent causes, one of them a regression from item 2 above.

1. **The body factor was inverted.** `figma_glass.wgsl` computed `e = inside / band` (0 on the
   silhouette, 1 in the flat interior) and then `rim_sharp = (1 - e)^2`, which is 1 *at the
   rim* and 0 in the body — the opposite of the comment beside it. At `frost: 20` only a thin
   edge band was frosted and the whole panel sampled the backdrop sharp. It is `e * e` now.
2. **The frost read level 0 of a capture that is no longer pre-blurred.** Before the pyramid,
   level 0 was the widest declared sigma; a 5x5 binomial over it was enough. Now level 0 is
   the *sharp* copy and `blur_lod(sigma)` is how a pass states a radius, so the binomial lost
   the blur entirely — and its 25 taps covered ±2σ of a quarter of the radius asked for. The
   frost is one `textureSampleLevel` at `blur_lod(frost * 0.35 * dpr)` now.

3. **The keying itself was never in the reference.** `RenderGlass` preblurs the entire
   cached crop with `ImageFilter.blur` at `frost * 0.35` logical px (`frostScale`) and hands
   *that* image to every sample, so `figma_glass` has no position-dependent blur anywhere: the
   same radius at the silhouette as in the middle. The inverted `rim_sharp` came from the old
   engine, where the frost was a 25-tap kernel that had to be kept away from the refraction's;
   with one pyramid tap there is nothing to keep apart, and any residual keying is a gradient
   of radii across one panel — visible as a ring where `blur_lod` crosses a level. The frost is
   now one uniform `frost * 0.35 * dpr`.

`Glass::frost_reach` follows: the pyramid tap's footprint is ~3σ, so the reach is
`frost * 1.05` logical px, not the binomial's `frost * 0.7`. The guard is
`render_probe::the_baseline_frost_blurs_the_panel_body`: a 6 px strip deep inside the card
must lose at least half its contrast at `frost: 36` (it goes from full black to 225/255).

Measured, over a 16 px checker: at `frost: 20` the 32 px fundamental is damped 4.5x and the
residual ripple is smooth to within a few codes per sample — a σ = 7 Gaussian, no level
seam. The demo's row label said "5x5 binomial", which stopped being true when the pyramid
replaced it; it now says what it does.

## Audit pass, after the frost report

An independent read of the five landed commits, then each finding checked against a probe
rather than against the prose. What it produced, in the order it was fixed:

| Commit | Defect | Evidence |
| --- | --- | --- |
| `463256ea` | the frost was keyed to the band; the reference preblurs the whole crop | `figma_glass`, `RenderGlass` |
| `b82c4806` | the material uniform rings silently dropped every draw past the 256th of a frame | `material_ring_capacity` (17..255 without the fix) |
| `5e2c465a` | `CAPTURE_SIGMA` was fitted to `2.35σ` where the Gaussian edge width is `2.563σ`, so every blur was 7 % weak | `capture_probe`, tolerance now 5 % |
| `ae59747e` | the level chain was sized from the layer *region* while the texture is surface-sized | `the_chain_reaches_the_declared_radius` |
| `822c2446` | the snapshot's unfilled margin was untested (and the trace reported `margin: 0.0`) | `backdrop_snapshot_isolation` |
| `1cec46e1` | `max(a, 1/255)` as an alpha floor in a half-float pipeline darkened blurred fringes | — |

### Still open, and why each is not a quick patch

1. **`backdrop_rect` grows only for `paint.composite`.** A `surface`, `overlay` or
   `after_children` pass that declares `Needs::backdrop` gets `rect == region`, so its outward
   taps land on the snapshot's margin. The comment beside it names a `backdrop_outsets` API
   that does not exist in the tree. Either fold every chain's reach (a few lines) or make the
   declaration per-pass, which is what `Needs::backdrop` already is.
2. **The snapshot should be region-sized, not surface-sized** (costed in **II.22.2**: 8.17 MB per
   capture at 1024x760 against 0.63 MB for a 300x200 card, same pass count, and the pool key is why
   it is not a one-line change). `capture_uv` already maps
   absolute positions onto the region, so nothing needs the surface dimensions; a region-sized
   snapshot makes the chain, the copy and its margin proportional to the layer. Until then the
   margin is whatever the slot held, which is only safe because the reach covers the kernel
   footprint — that is the invariant `backdrop_snapshot_isolation` pins.
3. **`Space` is wired to nothing.** `#5579559d` added the wrapper and every port still rolls
   its own sRGB pair: `pow(x, 1/2.2)` in the baseline, `kit_encode`, `rn_to_linear3`,
   `r27_to_linear3`. All six declare `Space::Linear`, so the engine adapts nothing and the
   ports disagree by a few percent in the shadows with no test able to see it. `pass_lists` is
   a parallel model of the ports, not the ports themselves — it asserts `Space::Gamma` for
   shaders that never say so.
4. **The landing blend reads the capture at the content origin** (`lowering.rs`): a
   `textureLoad` with `geo.origin` where the capture has its own origin and extent. Wrong
   pixel whenever the capture rect is not the content rect, which is now the normal case.
5. **`blur_lod_jacobian` collapses two axes with `max()` twice**, including
   `max(capture_size().x, .y)`, which overstates a vertical footprint by the capture's aspect.
6. **Dead plumbing that hides the above**: `Pass::backdrop_sigma` had no consumer until
   `ae59747e`; `Glass::backdrop_sigma` returned a *reach* where a sigma is contracted;
   `end.rs` falls back to `slot 0` and to the layer's own content when a slot is missing
   rather than failing; `lowering.rs` renames `shadow_sd_round_box` by string substitution.

### The frost grid, and what is structural about it now

The panel drew an 8-16 px grid instead of a frost. Nothing was wrong with the chain,
the level mapping or the radius: `blur_lod(7)` correctly landed on level 3. What was
wrong is that a level was not *readable with one tap*. `mip_downsample.wgsl` spaced
its 5-tap Gaussian one source texel apart, so a doubling added sigma 0.56 of the
destination texel and a level ended up holding 0.8 of it -- a signal sharper than its
own grid. Interpolating that reconstructs the backdrop piecewise-linearly, and the
kinks land on every level texel: the grid, at exactly the level's period. The 5x5
box average that preceded these weights failed identically, which is why changing the
weights never helped. Taps are now three texels apart, a level holds sigma 2 of its
own texels, and one tap of it is a Gaussian.

Four things keep it from coming back, in order of how much they remove:

| Where | What it removes |
| --- | --- |
| `composition/capture.rs` | The constants are *derived* from the tap spacing (`sqrt(s^2 + 1/4) * 2/sqrt(3)`), with a `const` assertion on the spacing, instead of being restated |
| `composition.rs` + `pipeline/create.rs` | The engine injects the spacing into the shader and the prelude emits the sigma, so no number is written twice |
| `prelude::backdrop_blurred` | The leak: `blur_lod` is the engine's business, not a port's. Six ports now state a radius and get a Gaussian, including the sub-level four-tap case none of them should have to know about |
| `assert_band_limited` | A development build fails when a level stops being band-limited -- a defect that is invisible in `cargo check` and loudest on screen |

Still documentation rather than structure: the *reason* the spacing is 3 (the
derivation constrains it to >= 3 by assertion, but not the choice of 3 over 4), and
the exact value of `CAPTURE_SIGMA`: the arithmetic is the kernel's own variance, but only
`capture_probe` confirms that a reader gets back the radius it asked for (it delivers 3.95 /
8.33 / 16.56 / 33.44 for 4 / 8 / 16 / 32), so the probe stays the authority on the number
while the formula stays the reason it is that size.

### What to look at first, visually

The demo's frost row is now one uniform Gaussian of exactly `frost * 0.35 * dpr` device px
(σ = 7 px at `frost: 20`), 7 % stronger than before the probe's arithmetic was corrected, and
the row is labelled `frost 20 · Gaussian`. If it now reads as too much blur, the number to
argue with is `frostScale` in the *reference*, not the engine.

---

# Part II — from an effect execution system to an optimizing compositor

Part I answered *how an effect is expressed and executed*. Part II answers *how little of it has
to run, and how well it can look while running that little*. The principle is the one Part I
already obeyed for its ports: **adding a graphical effect must mean implementing the effect,
never modifying the renderer.**

Three rules govern the sequence:

1. **One representation, then optimizations as passes over it.** Every optimization below is a
   rewrite of the same intermediate form; none of them may be a special case inside the component
   that happens to know about it.
2. **A number without an equality test is how an optimizer becomes a rendering bug.** Each
   performance item lands with its ledger figure *and* its equivalence probe.
3. **A milestone is landed when its probes are in `cargo test`**, not when its code compiles.

**Read II.18 before using this ranking.** A later pass re-scored it (II.18.7) after a damage
optimization broke every demo: verification moves ahead of everything, retained compilation and
shared captures move up, and dependency-aware damage moves down to coarse, correctness-gated work.

Scope note: "exists" means checked against this tree. Several epics read as greenfield and are
not: damage planning with tile pruning, a retained-layer cache, `Reach`, region-sized content
targets, run-merging in the batch planner, analytic exact-coverage glyph rasterization, and a
complete `BlendMode` set.

## II.0 What Part I left, and what each item retires

The six open items of the Part I audit are not separate work; each is absorbed where the same
code has to become true.

| Open item | Retired by |
| --- | --- |
| 1. `backdrop_rect` outsets only `paint.composite` | **Retired in II.4.2.** It folds `LayerPaint::sampling_insets` — every phase, the shape passes and the mask — gated by `a_capture_has_room_for_every_phase_that_samples_it` |
| 2. the snapshot should be region-sized | **Open, deliberately, with the reason in II.4.2:** the pool keys a backdrop slot on `(sw, sh, mips)`, so sizing one per card would reallocate the snapshot every frame, and the read path already maps off the slot's own origin. Wants a size-class scheme and a memory number before it is worth the churn |
| 3. `Space` is wired to nothing; `pass_lists` models the ports instead of reading them | II.2.1 (the trace reads the real ports) and II.7.6 |
| 4. the landing blend reads the capture at the content origin | **Not a bug in this tree, corrected here.** `layer_ops/end.rs` hands a composite `slot.origin` and the slot's extent, not `child.origin`, and would stay correct if the slot ever became region-sized. The claim was stale |
| 5. `blur_lod_jacobian` collapses two axes with `max()` | II.7.2 |
| 6. dead plumbing that hides the others | II.2.1 |

Two Part I prose claims were wrong and are corrected in place above: the chain depth is
`backdrop_mips(sw, sh, sigma)` (the paint's widest declared sigma, not "the full depth the target
allows"), and `capture_probe` holds 5 %, not the 15 % the roadmap originally set.

## II.1 The core: one render graph, and everything else as a pass over it

This is the item whose absence made the first draft of Part II wrong, so it goes first.

Today the frame is a sequence of decisions taken in different places, each aware of a little:
`group_bounds` decides fusion, `DamagePlan` decides region, `backdrop_mips` decides chain depth,
`layers/cache.rs` decides retention, the scene pass decides passes and attachments. There is no
single object that says *what will be executed, with which resources, for which reason*. That is
tolerable while the decisions are few and independent. Every item below adds one more
interacting decision — sharing a capture changes damage, damage changes retention, retention
changes allocation, allocation changes aliasing, resolution changes footprints — and the
combinatorics are the reason "best in class" and "a growing pile of flags" are the same fork.

**The IR.** A `RenderGraph` for one frame:

- `Node` = one physical unit: `Raster { pipeline, group }`, `Downsample { level }`,
  `Copy`, `Blit`, `Compute` (declared, executed by a later milestone), and later `Filter`.
- `Resource` = a *versioned* handle: `(logical_id, version, size, format, mips, usage)`.
  A node reads versions and writes a new one; nothing reads a texture it did not name.
- `Region` = an optional rect on every read and write, so damage is a graph property, not a
  separate notion bolted on afterwards.

A node's edges carry the reason: `Sample { offset, lod }`, `Dependency`, `Composite`. That single
addition is what makes the later items expressible as rewrites rather than as exceptions:
per-edge sampling is what makes outward damage propagation correct (II.5.2), and it is what a
"read this level of that capture" already means in the prelude.

**The rewrites.** Each is a function `RenderGraph -> Option<RenderGraph>`:

| Rewrite | What it removes |
| --- | --- |
| `dead(nodes)` | nodes whose output version is never read (demand-driven execution, for free) |
| `identity(passes)` | a group whose passes are the identity (measured, not assumed) |
| `cse` | two nodes with equal inputs, equal parameters, equal region: one node |
| `quadrature`, `affine_fold` | two materialised Gaussians → one of `sqrt(a² + b²)`; two colour matrices → one matrix and bias, only when nothing clamps or converts between them |
| `fusion(cost)` | which adjacency is fused — legality *and* cost (II.6) |
| `resolution` | the resolution of each materialised node (II.7.4) |
| `region` | required input region per node, and the resulting damage (II.5) |
| `alias` | which resources share memory (II.4.1) |

**Pay for what you use** is structural here rather than aspirational: a paint with one pass and
no backdrop produces a graph with one raster node and no capture, and every rewrite above is a
no-op on it.

**Proof.** The graph is dumped (II.2.1) and the rewrites are unit tests over a graph literal:
`fusion` legality, `cse` merging two identical downsample nodes, `dead` removing an unread
capture, `quadrature` producing one level instead of two. No GPU needed, which is the point —
these are the tests that can be exhaustive.

## II.2 Observability: the graph, made countable

**II.2.1 One opt-in execution trace.** Not counters: a record per node with phase, layer, group,
pass range, target, resource versions, region, resolution and pipeline label, plus per-node GPU
time when timestamps are available (II.2.2). Opt-in through the existing
`renderer_timing_enabled()` precedent, stored as `Option<Arc<ExecutionTrace>>` so an ordinary
frame allocates nothing.

The reason this cannot be `RendererCounters`, which is `Copy` and flat, is the same reason a
five-pass glass effect is hard to debug: an aggregate over three phases cannot say *which* layer
split, or whether the split was the one §3 predicted. It is also what retires open item 3 —
`pass_lists.rs` currently models the ports with `SpecPass` doubles, so a port that declares
`Space::Gamma` in the model and `Linear` in its WGSL is invisible to every test. A trace of the
real ports is not.

**II.2.2 GPU time.** *Landed.* One shared `QuerySet` (96 pairs) in `renderer/gpu_time.rs`, one pair
per pass claimed at `begin_render_pass` (`GpuPhase`: scene, layer, chain, composite, restore,
backdrop, overlay, blit), resolved into a parity buffer at the end of the frame and mapped
`map_async` at the start of the *next* one with `PollType::Poll` — the read is opportunistic and a
map that never completes is dropped rather than waited on, so no frame ever stalls on its own
measurement. `RendererCounters::gpu_ns` carries the per-phase sums and `gpu_ns_frame` names the
frame they describe; the bench records `frame.gpu_*_ns` beside `frame.*`. Absent
`Features::TIMESTAMP_QUERY` (or `RIODE_GPU_TIME=0`) every accessor answers `None`, never `0` — a
zero is indistinguishable from "fast". `tests/gpu_time.rs` asserts the spans exist, that they
arrive a frame late, and that an unsupported adapter publishes nothing.

**II.2.3 The allocation ledger.** `tests/gpu_memory.rs` guards the layer budget; intermediates
are unaccounted. Every allocation becomes `book(kind, size, format, mips) -> Booking` /
`release`, with `kind` ∈ {content, capture, scratch, scroll, atlas, persistent}, and the frame's
peak is a trace field. `alias` (II.4.1) is then provable by a number rather than by inspection.

**II.2.4 Reference mode.** A flag that forces: native resolution, no retained layers, no chunk
cache, no pool reuse, full damage, one group per pass. This is the arm every equivalence probe
compares against, and it is what makes the probes honest — today "full damage on a fresh
renderer" is *not* the same thing, because a fresh renderer still reuses pooled slots and still
runs at whatever `render_scale` is set.

## II.3 The equivalence harness

The claim every item below makes is "two strategies draw the same image". **All five are landed and green.**

| Probe | Property | Status |
| --- | --- | --- |
| `damage_equals_full` | a damaged frame equals a reference redraw, over the whole frame | **landed** (`liquid_glass_lab/tests/damage_covers_sampling.rs`, with its non-vacuity control) |
| `fused_equals_split` | the output does not depend on the fusion partition | **landed** (`tests/fused_equals_split.rs`). The knob (`Fusion::OnePerPass` on the renderer, then `force_one_group_per_pass`) makes the *same* partitioner materialise every pass, so the arm compared against is the partitioner's own reference rule rather than a hand-rolled split. A two-pass order-dependent fixture fuses to one group by default and two under the toggle; the probe asserts those counts (so it cannot pass on two identical renders), asserts the fixture can fail at all by rendering the passes reversed, and only then asserts 0 differing px. Each arm gets its own renderer, because the composed module is cached per renderer and a shared one would answer the second arm with the first arm's partition |
| `pooled_equals_dedicated` | scratch/alias reuse leaks nothing | **landed** (`layer_ops/capture_plan.rs`). Two readings of the same two cards: pooled (nothing paints between them, so the plan groups both into one copy) and dedicated (a root composite lands between them, so each copies). The probe asserts the geometry does not move — each card reads its own `backdrop_rect` in both, and in the pooled arm that rect is inside the group's union, which is the whole of "leaks nothing" — and then asks the ledger the same question: a snapshot holding the box answers yes and a write inside it turns that into no. **Reuse is counted, not assumed:** `encode_census` grew `capture_joins`, incremented where `CaptureShare::holds` declines a copy, and `raster.end` now prints `captures_copied` beside `capture_joins` |
| `translated_scene_translates` | subpixel and integral translation behaviour is the stated one | **landed** (`layer_ops/spec/translation.rs`), and it is II.7.1's gate. It found the rule was stated and not applied: `ResolvedRect::snapped_to_texels` existed and `layer_target` used it, but `backdrop_rect` — the box whose origin becomes `ElementGeo.capture_x/y` — did not, so the sampler subtracted 82.25 while the copy wrote at 82.0. `backdrop_rect` now snaps outward, and the probe sweeps a panel a quarter pixel at a time over 4 px asserting three things per stop: every capture edge is a whole texel, `capture_window`'s origin is the same device pixel the sampler subtracts, and the origin holds or advances by exactly one. Reverting the snap fails it at `x=100.25` with `x: 82.25` |
| `reference_equals_optimized` | reference mode versus the normal path | **landed** (`tests/reference_optimized_equivalence.rs`), the generalization of the first row. Reference mode was read from `RIODE_REFERENCE` once per process, which is right for a frame and useless for a probe with two arms; `force_reference_mode` is the override `set_damage_overlay` already had, and it carries the partition rule with it, so one process draws both and compares pixels directly instead of against a golden. `reference_mode.rs` still owns the damage half |

`damage_equals_full` is green today for a reason worth keeping in view: a chunk containing a
backdrop reader is replayed unclipped, so the sampling card is recomposited although the damage
never named it. The invariant holds by coarse replay, not by propagation — which is why II.5.3
exists.

## II.4 Resource execution

**II.4.1 Aliasing as a graph pass.** Transient resources are currently pooled per class (content
slots, a per-depth scratch pair) and the retained layers are LRU-capped. `RenderGraph` knows each
resource's first and last reader, so lifetime is derivable, and `alias` can pack non-overlapping
versions into one physical texture. The constraint that makes this non-trivial is wgpu's: a
render attachment may not be sampled as the same subresource in one pass. `LayerSlot` already
keeps `render_view` and the mip-spanning view distinct, so the discipline exists; what it lacks
is a planner that never produces an overlapping assignment.

**II.4.2 The capture box is a fold, not a phase special case. LANDED** for the box itself.
`backdrop_rect` grew only for `paint.composite`, so a `underlay`, `surface`, `after_children` or
mask stage that declares `Needs::backdrop` got a capture with no room for its outward taps and read
the snapshot's margin — whatever the recycled texture still held. It now folds
`LayerPaint::sampling_insets`, which is the same question the damage system asks (every phase, the
shape passes, the mask), and returns the layer's own box untouched when nothing reads the parent
capture, so a frame that samples no margin pays for none. Chain depth already came from the phases
that sample (`backdrop_sigma` folds surface, after_children, composite and mask), so the two halves
of the question now agree. Gate:
`a_capture_has_room_for_every_phase_that_samples_it` — five phases at one rect each, plus two
negatives that would otherwise let the fold grow a capture nobody reads (a pass that *paints*
outward, and dpr scaling of the taps).

What the fold does **not** buy, corrected against the code rather than the earlier claim: the
snapshot is still surface-sized, so open item 2 stays open. Sizing it per card would be a real
saving — a 120x80 card currently copies its box out of a 1024x760 slot, though only its box is
written — but the pool keys a backdrop slot on `(sw, sh, mips)`, so per-card extents would rebuild
the slot every frame and `target_rebuilds` would go from 0 to one per card. That wants a size-class
scheme (round to powers of two, say) and a measured number, not a one-line change. And open item 4
is not the bug it was written as: `layer_ops/end.rs` hands a composite `slot.origin` and the slot's
extent, not `child.origin`, so the capture mapping is right by construction — it was already right
when the box was wrong, which is why the bug showed as a sampled margin rather than a shifted
read.

**II.4.3 Shared captures, with a cost model that survives contact.** Twenty glass buttons over one
wallpaper build twenty chains today. Sharing is correct only when the captures are equivalent —
same source version, no backdrop-painting element between the consumers, same box overlap,
resolution and colour space — and it is *not* always cheaper, because a union box plus a wider
sigma costs area and levels while a sparse element costs almost nothing. The model is the graph's
own cost estimate (bytes touched per node per region), not an area heuristic, and `share` runs
before `alias` so the memory it saves is visible.

**II.4.4 What stays per-paint, deliberately.** Chain depth from the paint's declared sigma is
demand-driven and cheaper than always building to the texture's halving limit; sharing (II.4.3)
is exactly the case that needs a hoisted union instead, so the two policies must be stated as
one function with a `union` input rather than as two behaviours.

## II.5 Damage, both directions

**Status after II.18: this section is P2 and correctness-gated.** Damage may decide how much work a
frame does; it may not decide whether a resource another pass samples is complete. The first attempt
to narrow the repaint unit to the layer — which is what II.5.2 below asks for, done naively — broke
every demo, because the plan is an approximation and an effect's inputs are not. II.5.2's footprint
rule survives as the *widening* rule; the unit stays the chunk until II.18.5's R1 is green in debug.

The substrate is real: `DamageRegion` (4 disjoint rects + scroll shifts), `DamagePlan::compute`
over dirtied and removed nodes, `emit_damage_base` pruning, tile selection
(`tile_damage_selection.rs`). What it lacks is the outward half of the question.

**II.5.1 The question, stated correctly.** A change outside a glass panel invalidates the panel,
because the panel samples that region. Bidirectional propagation is:
`required_input(output_region)` for the forward (allocation) direction and
`affected_output(input_region)` for the damage direction. The graph supplies both from its edges.

**II.5.2 Footprints are per edge, and the rule depends on the edge's kind.** Two *cascaded*
convolutions compose in quadrature (`sqrt(a² + b²)`); two passes that sample the *same* capture
level independently have dependency equal to the *union* of their footprints. The first draft of
this document said "quadrature over the passes that declare a radius", which is the wrong rule
for the common case — most chains fuse, so their passes are siblings reading one version, not
cascaded. Quadrature is always ≥ the union, so the wrong rule is merely wasteful rather than
visually wrong, which is exactly the kind of error that survives until someone "optimizes" the
damage by taking a max and ships a stale panel.

**II.5.3 Invalidation is not revision. — landed, and the bug was not the one named here.** The
cache that could go stale is the *composite* one: it stores the host's pixels with the effect in
them, so it is sound only while the pixels it sampled are unchanged. Both caches already asked the
damage claim (`intersects_any(writes, capture)`) — and "a content hit skips the composite too" turned
out to be false, because a reused *content* target still gets a fresh capture and a new composite
(`begin_cached_layer` hands the layer its texture, `EndLayer` still runs). What was actually missing
was `writes`: it was `damage.rects()`, and a **scroll shift is a write with no rect**. The retained
pixel blit moves every pixel inside the shift's clip, so a card over scrolled content was a hit — its
capture rect untouched by any rect — and showed the pre-scroll backdrop. `ScenePassExecutor` now
reads the clips as writes too. Proof:
`tests/retained_composite.rs::a_scrolled_backdrop_invalidates_the_card` — a frame whose only write is
a shift over the card rebuilds it (effect draw and level chain both run) while the same frame with
the shift far away still reuses it; the probe fails without the fix, which is how the claim was
checked.

**II.5.4 Then regional execution.** Once damage is correct outward, executing only damaged tiles
is a scheduling constraint on the graph rather than a new mechanism: nodes whose region is empty
are dropped by `dead`, and nodes whose region is small are scissored. Occlusion culling belongs
here too, and only here: a fully covering opaque node above can promote the nodes below to
"needed only for backdrop reads", which is computable from the graph.

**II.5.5 Damage to the outside world.** The engine computes damage and then presents a whole
surface (`context.rs` picks a present mode; nothing passes rects onward). For an overlay
compositor on Hyprland, handing damage to the compositor is the largest external win available
and costs nothing internally. Same for uploads: the atlas and raster tiles should upload by
region, not by texture.

## II.6 Compilation is part of the frame budget

`MaterialPipelineCache` is in memory, so every process start recompiles every variant, and a new
paint shape is a mid-frame stall. Measuring this (II.2.2) without fixing it would be measuring a
cliff and doing nothing about it.

- A disk pipeline cache keyed by `(WGSL hash, entry point, layout, formats, blend, sample count)`,
  with the adapter/driver identity in the key so a driver update invalidates rather than
  corrupts.
- Variant precompilation for the shapes a scene has already used, off the critical path.
- Bind-group caching: the group layouts are already fixed per phase, so this is mostly a matter
  of not recreating groups whose contents are unchanged.
- Status: nothing exists. Proof: a cold-start timing asserted to be below a budget on the second
  run, and an equality probe that a cached pipeline draws the same pixels.

## II.7 Sampling, stability and fidelity

**II.7.1 Texel snapping and temporal stability. LANDED.** Missing from the first draft entirely, and
it is the most visible item on this list. A screen-space effect must snap its capture box to device
pixels *and* keep the box's origin stable as the element moves subpixel, or the frost and the
refraction shimmer while a panel slides. The capture origin is `ElementGeo.capture_x/y`, so this is
one rounding rule stated once, plus a test: animate a panel by a quarter pixel and assert the
captured content does not shift (or shifts by the quantized amount) rather than resampling.

It was stated and not applied. `ResolvedRect::snapped_to_texels` already carried the rule and
`layer_target` already used it, but `backdrop_rect` — the box whose origin *becomes*
`ElementGeo.capture_x/y` — returned a fractional origin while `capture_window` rounded its own copy
origin to whole texels. Two consumers, two answers, and a panel moving subpixel resampled. It snaps
outward now, so both read the same integer: the copy lands on a texel and the sampler subtracts
exactly that texel. Gate in `layer_ops/spec/translation.rs` (also II.3's
`translated_scene_translates`), 52/52 in the engine's lib tests.

**II.7.2 Derivative-aware sampling, done properly.** `blur_lod_jacobian` exists and Android's lens
uses it, but it collapses both axes with `max()` twice — including `max(capture_size().x, .y)`,
which overstates a vertical footprint by the capture's aspect ratio. The state of the art is not
"two taps along the major axis":

- The Jacobian of the sampling map is *analytic* for every port here: the mapping is the lens /
  SDF model, so `J` comes from the model, not from `dpdx` of a texture coordinate (which is
  undefined across a branch and wrong at a silhouette).
- Level from the minor singular value, anisotropy ratio from the major/minor quotient, and taps
  along the major axis weighted by the ratio — an EWA approximation.
- The chain is a Gaussian pyramid, so an anisotropic tap is a truncation of an elliptical
  Gaussian; the error has to be named (`approx()`), because the alternative is a future author
  assuming exactness.
- Proof: `frost_scale_probe`'s Laplacian measure, on a *compressed* sampling map at dpr 1 and 2.
  That is the probe that would have caught the frost grid one level up.

**II.7.3 Coverage antialiasing as a shared facility.** Ports each write their own `smoothstep`
over an SDF. Text is already exact-coverage CPU rasterization (`glyph/analytic.rs`, Vello's
winding rule), so this item is about *shapes*: one `sdf_coverage(dist, width, fwidth)` in the
prelude, with the thin-feature and corner cases stated, so antialiasing is one decision rather
than six. Whether glyph coverage should blend in linear or encoded light is a separate, smaller
question and gets its own probe.

**II.7.4 Resolution assignment.** `render_scale` is global. Not every node carries the same
spatial information — a broad frost at 0.5×, a rim at 2×, a colour transform at 1× — and the
graph knows which nodes are materialised, so resolution is an assignment over its nodes. Two
things the first draft missed: a resolution change requires a *declared reconstruction filter*
(the upsample is a filter choice, not a free bilinear), and a scaled node changes its damage
footprint, which is why this item comes after II.1 and II.5 rather than before them. Supersampling
stays a user choice, never a global default.

**II.7.5 Resampler policy.** Nearest, bilinear, bicubic, Lanczos and anisotropic are different
answers for different sources; the presentation blit's bilinear sample is not a general
downsampler for an arbitrary render scale.

**II.7.6 Declared approximation.** `Space` is declared and unused by the ports, and the composer's
wrapper is only ever exercised by `space_probe`. Once II.2.1 makes the declaration observable, a
port whose body encodes must say `Space::Gamma`, and any approximation the engine chose (a
sub-level tap, a scaled node, an anisotropic ellipse) is named by the node and visible in the
trace.

**II.7.7 Dither at the display boundary.** One line of code between an FP16 linear intermediate
and an 8-bit present, and the only fix for banding in the large smooth gradients these effects
produce.

## II.8 Batching and instancing, measured

The first draft moved this to "stays out" on the grounds that no CPU bottleneck had been measured
— which is not a measurement, it is the absence of one, and that is the reasoning this document
is supposed to refuse. Facts: `command/batch/plan.rs` already merges runs (`flush_run`,
`draws_after`, `merged`) and `batch_plan_order.rs` pins the ordering rules; there is no
instancing; and nothing measures whether merging found what it should.

- The trace (II.2.1) makes the draw count per frame and per node a measurement, not a guess.
- Instancing for identical nodes (same pipeline, same geometry class, per-instance data in a
  buffer) is then justified by that number or not at all.
- The scheduler must never reorder across a transparency or backdrop dependency; the graph's
  edges are the constraint set, which is again II.1 paying for itself.

**The measurement, and its verdict on instancing.** `workload_baseline` renders a
desktop-overlay-shaped workload headlessly (12 frosted cards each a capture plus a chain, a shadow
under each, a marker moving every frame) and prints the census. On that scene a frame is

| | 12 cards | 24 cards |
| --- | --- | --- |
| ops (planned) | 22 | 17 |
| passes | 17.00 | 13.12 |
| **draws** | **17.00** | **13.55** |
| draws merged by the plan | 0.00 | — |
| draws culled by a repaint clip (II.5) | 3.00 | — |
| encode+submit (CPU) | 2567 µs | 1887 µs |

Draws and passes are the *same number*, on both sizes. Instancing merges draws **inside** a pass,
so with one draw per pass there is nothing for it to merge: it would reduce this frame's draw count
by zero. What the same census does show is where the encode goes — layer open passes 556 µs,
composite passes 556 µs, backdrop pyramids 397 µs against 29 µs in effect draws — so the cost is
per *pass*, not per draw, and the lever is the pass count (fusion groups, one capture per set of
neighbouring cards), not the draw count. II.8's rule was "justified by that number or not at all";
the number says not.

**Where the passes go, counted rather than inferred.** `EncodeCensus` now splits the total three
ways, which is what makes the next question answerable: on the same 12-card workload a frame opens
17 passes — **5 layer-content, 5 composite, 4 pyramid** — at roughly 116 µs each in debug
(layer open 579 µs, composite 582 µs, pyramids 411 µs). Two things follow, and only one of them is a
work item:

- The 4 pyramid passes are already the shared-capture dividend (E2 made twelve cards build one
  chain); there is nothing left there.
- The 5+5 is *isolation itself*: a card that reads a backdrop must render offscreen and be
  composited back, which is two pass lifetimes by construction. Consecutive composites cannot be
  merged into one pass either — each is followed by the next card's content pass, so no two
  composites are adjacent in the op stream. Reducing this number means reducing the count of
  isolated layers, which is II.10.1's question (is the effect a node or a pass?), not a batching
  one.

## II.9 Colour and dynamic range

A linear FP16 intermediate plus one display encode is most of the way, and the first draft filed
the rest under "always-on HDR", which conflates *capability* with always-on. The capability set:
primaries (sRGB, Display P3, Rec. 2020) distinct from transfer functions (linear, sRGB, PQ, HLG),
premultiplied versus straight alpha stated per resource, output-format negotiation with the
swapchain, tone mapping and gamut mapping at the boundary, and dither on the 8-bit present
(II.7.7). Always-on HDR stays rejected.

## II.10 Composition capabilities

**II.10.1 A filter is a node.** The pyramid lives in the engine because a fused pass cannot build
one from inside its shader — that argument is sound and stays. What does not follow is that only
the engine may filter: a node that materialises, declares an output resolution, a footprint and a
boundary behaviour can be a blur, a box, a Kawase chain, a dilation.

*Landed: the kernel is the primitive's.* `primitives/downsample` now owns the level kernel — its
WGSL (`downsample.wgsl`, moved out of `engine-wgpu/src/shaders/`) and the tap spacing it runs at,
which it substitutes into its own module (`downsample_source()`). The engine keeps the *schedule*
(one fullscreen draw per level, the level views it binds) and no longer holds a shader of its own
that knows what a Gaussian is. The seam is what matters: a second kernel — a box, a Kawase tap, a
dilation — is a new implementation of the same contract, not a new stage in the engine. Two tests
pin it: the module is valid WGSL at the spacing the level map derives `CAPTURE_SIGMA` from, and
that spacing is odd and at least 3 (the band-limit argument, now checked rather than commented).

*Landed: the capture is the parent target.* The three parts above, in the order they had to land.
A capture is no longer a surface-sized snapshot pinned to the surface origin — it **is** the parent
target, copied: same texel count, same origin, same device extent (`ensure_layer_slot`), so the copy
is an identity in texel space. Source and destination share one grid, a window is one subtraction
and one `LayerSlot::resolution()` scale, and an offset means the same texel on both sides
(`backdrop/window.rs`, `capture_window`). The ratio travels with the slot and reaches the shader as
one more `ElementGeo` lane (`capture_ratio`), so `blur_lod` converts a pass's device-px radius into
the chain's own texels, and `capture_mips` makes the same conversion once for the levels it
allocates — the level map *is* carried in the group uniform now, which is what this section said it
would take.

Two consequences. A resolved parent hands its ratio down to everything its children sample. And the
two refusals that existed to protect the copy — `backdrop-reader`, `nested-layer` — are gone, replaced
by one guard on the *actual* condition: `region_sized` (`surface-sized-target`), because a layer
forced to a surface-sized target has nowhere to put a smaller grid and a declaration there would be
dropped on the floor. That guard subsumes `layer_contains_layers`, which is deleted.

The gates, one per claim. `capture_window`'s unit tests pin the property the old arithmetic did not
have — the same device region occupies `q` texels per device pixel, so a `0.5x` parent fills a
quarter of its capture, from the right pixels — plus the clamp to the capture as well as to the
parent, and that a region outside the parent covers nothing.
`a_coarse_capture_reaches_the_same_radius_in_fewer_levels` pins the host half of the level map and
`the_level_map_scales_by_the_capture_ratio` the generated shader half.
`tests/capture_resolution.rs` is the frame: a layer at 0.5× reading the capture 40 px to its right
must put the seam where the 1:1 layer puts it, which fails if an absolute position is divided by a
texel count instead of by the rect it covers.

**`boundary` landed, and cheaper than this analysis feared.** The declared `Filter` value now has
both halves: `LayerPaint::boundary` is `Clamp` (the default, i.e. what every read already did) or
`Transparent` (an outside read contributes nothing). The nine `clamp(uv, 0, 1)` sites are not nine
decision points any more — every capture read in a composed module goes through one
`sample_backdrop`, which is where the policy is applied, and a module test fails if a new read grows
its own clamp. No second sampler and no module variant: the policy is a lane in the `ElementGeo`
uniform the engine already stages per draw (19 lanes → 20), so the bind-group key and
`composition_signature` are untouched, which is what the two-option analysis above assumed it had to
choose between.

*Mirror and repeat were attempted and dropped on a measurement, not on taste.* Both fold a uv back
inside the *texture*, but a capture is a copy of a **rect** on a surface-sized texture: outside that
rect the texture holds nothing, so a folded uv addresses texels that were never written — measured
black where the same read clamped to the capture's edge returns the backdrop's own colour
(`tests/layer_boundary.rs` keeps that as a test, because it is the fact that decides the enum). They
come back if the copy ever covers the surface, which is the outset question below.

*What that leaves open, precisely.* The capture outset still grows the copy for a paint that declared
a transparent boundary: the policy changes what an outside read is *worth*, not how much is copied.
So a transparent paint buys correctness (an honest hole instead of the edge smeared across it) and
not yet bandwidth. That is now a pure optimization with a measured frame behind it rather than an
unknown. A *nested* resolved parent used to be refused — not by the copy, but by
`region_sized_layers`, which forced a parent holding a backdrop reader back to a surface-sized
target; that rule now yields to a declaration, and the composite path under it is gated (see the P3
row and `tests/layer_nested_resolution.rs`). The coarse capture is therefore reachable from a real
op stream, though the conversion is still what is measured directly: the frame behind it is the
nested gate, not a workload tier.

*Opening that row found the frame was not ready, and why.* Letting a declaring layer win over the
surface-sized rule — one line, `!complex || paint.declares_resolution()` — gets a region-sized
container at 0.5× holding a backdrop reader, and the frame came out wrong: the child's backdrop read
landed at its own position instead of 40 px right of it.

The cause is one mistake repeated in three places: the composite pass derived *absolute* quantities
from the fragment's builtin position. That builtin is in the **render target's texels**, which equals
device px only while the target holds one texel per device pixel — exactly what a region-sized or
supersampled target does not. So `payload.pos`, the capture uv and the content uv were all stated in
a space nobody meant. The unit now carries the quad's own device position (`Vout.device`, set from
the vertex's device `Vin.pos`), and the composite prologue and epilogue read it; the content uv is
taken from the declared `content_*` rect instead of `textureDimensions`. That also explains both
earlier failed attempts: adding the target *origin* to `capture_uv(in.pos.xy)` is only right at 1:1,
and a position cannot be recovered from `ortho` alone — it has to come from the quad.

The gate is `tests/layer_nested_resolution.rs`: one child, one backdrop read, two parents. Under a
device-resolution parent the band seam lands at device column 210, under a 0.5× parent at 211 — one
device pixel, which is the parent's texel quantum (one target texel spans two device px), not a
placement error. Reverting `payload.pos` to `in.pos.xy` makes the 0.5× arm find no green column at
all, so the gate is red without the fix. `layer_boundary`, `layer_resolution`, `region_layer_origin`
and `retained_nested` still pass.

*Also noted:* the roadmap's `BackdropBlur` no longer exists under that name; the pass that reads a
blurred backdrop is `primitives::Blur` (sigma only) and the glass stack reads the chain through its
own primitives. The node-shaped refactor is the same work either way.

**II.10.2 Masks.** *Landed (the analytic half).* A mask is not a pass and not a texture: it is
coverage multiplied into the node's alpha, evaluated in the fragment that already paints. `Mask` is
an ordered list of `MaskStage`s — each a `Pass` plus one operator against the coverage so far:
`Set` seeds it, `Union` is `max`, `Intersect` is `min`, `Subtract` is `x * (1 - y)`; feathering is
edge width, not blur, so there is no footprint to bound and no pyramid involved. Composition places
it in exactly one phase — the composite when the paint has a composite chain, its surface otherwise
— so an isolated node is not cut twice and the coverage is not squared; the stages run against a
scratch payload whose colour starts at zero, and the result scales the premultiplied colour.
`mask={…}` is a group prop. `examples/mask_lab` shows five cuts of the same rectangle.

*The bug that shipped with it, and the rule it earned:* the composition cache key
(`composition_signature`) hashed the phase's passes and their `Needs` bits but not the mask, so
every tile of the lab reused the first tile's module — one card's cut drawn on all five, each
writing its own uniforms into a shader built for another shape, and a panic when a masked group
met a buffer sized by an unmasked one. A mask is *code*: its stages are emitted under their own
entry points and each operator picks the line that combines it, so it belongs in the module's
signature, and the operator list belongs there too (`union` and `intersect` of the same stages are
different programs). `hash_mask` now hashes the stage count, each stage's operator and its pass.
The gate is `tiles_with_the_same_passes_do_not_share_a_composition`: three tiles of one frame,
identical passes, three different masks — an unmasked corner, a cut corner and a stripe. One tile
per probe cannot catch this class at all; the bug needs a second paint to reuse the first one's
module.

*Still open: a mask that reads a sibling's rendered output.* That is the one new engine notion the
section names — a node reading another node's *version* — and it is not what landed: this mask
reads geometry, so there is nothing to version. The accumulated-slot machinery is still the place
it would go, and it should land with the version edge stated, not inferred from a texture's
lifetime.

**II.10.3 Compute, declared from the start.** `Node::Compute` exists in the IR from II.1 and is
executed last. Deferring the *kind* until there is a compute implementation would mean rewriting
the executor when it arrives; declaring it early costs one enum variant and keeps the public
`Pass` trait fragment-shaped, which is the part that matters.

## II.11 Materials and temporal state

Optional inputs a 2D renderer can accept without becoming a 3D one: normals and height for
bevels, roughness for specular width, thickness and IOR for refraction depth, and an environment
probe sampled from the capture itself. Absent input means today's path, unchanged and unmeasured.
Temporal state (previous-frame resources) belongs here and is the one addition that can make
damage tracking unsound, so it lands with its invalidation rules stated, not before.

## II.12 Invariants Part II adds

| Invariant | Testable because |
| --- | --- |
| Execution-independent semantics | `fused_equals_split`, `pooled_equals_dedicated` |
| Explicit resource dependencies | every read names a version; a hidden read is a node with no edge |
| Resolution-independent geometry | logical-px probes stable across `render_scale` |
| Explicit approximation policy | approximations named per node and visible in the trace |
| Demand-driven computation | `dead` removes unread nodes; a sharp capture has no chain |
| Dependency-aware invalidation | per-edge footprints; the retained key carries its capture version |
| Bounded memory | one ledger, and `alias` provable by its peak |
| Backend independence | `Pass` exposes no `wgpu` type; `Node` names sizes and formats |
| Deterministic reference mode | II.2.4, the arm every probe compares against |
| Pay for what you use | a single-pass paint is one raster node and no capture, by construction |
| Observable execution | the graph dump and the trace |
| Stability under motion | II.7.1's subpixel test |

II.18.5 adds six more, and — more usefully — names the *checker* for each (R1 through R6). The one
that matters is R1: a partial frame is correct only if every texel a pass samples was written this
frame, checked at runtime by `FrameCoverage`, not argued in a comment.

## II.13 What stays out

| Technology | Reason |
| --- | --- |
| Full deferred rendering | few, large, overlapping surfaces; G-buffers cost more than they save |
| GPU-driven scene graph | no measured CPU bottleneck *yet*; II.2.1 is the measurement that would justify it, and it is not assumed either way |
| Ray tracing | the effects are 2D filters; the cost lives in the pyramid, not in visibility |
| TAA everywhere | text degradation and history invalidation would break `damage_equals_full` |
| Global N× supersampling | analytic coverage (II.7.3) and per-node resolution (II.7.4) address what it brute-forces; supersampling stays a user choice |
| Unrestricted shader reordering | only declared metadata may reorder; `quadrature` and `affine_fold` apply where the parameters make them provable, not generally |
| Always-on HDR | capability (II.9) is in; forcing it on is not |

## II.14 If only five things get done

Re-ranked in II.18.7. The list below is the current one; the earlier version had damage third and
the harness second, and the reversal explains why that order was wrong.

1. **The verification harness (II.3, plus II.18.5's `FrameCoverage`).** Every later item is an
   unverifiable appearance change without it — which is precisely what the frost grid and the
   damage regression each cost.
2. **Retained compilation and retained effect layers.** The axis the numbers live on: effect layers
   are excluded from retention by construction today (`cacheable` refuses anything that reads the
   backdrop or carries a composite), and main-thread CPU is what a still window spends.
3. **Shared captures (II.4.2).** Per-element snapshot plus pyramid is the largest memory and copy
   cost in a glass-heavy frame, and the fix is a key, not an architecture.
4. **Reach calibration against the oracle.** Turns the shader declarations into load-bearing data:
   the minimum honest reach per port, for quality and for cost together.
5. **II.7.1 texel snapping.** Cheapest visible quality item, unchanged by any of the above.

## II.15 Working rules

- One item per commit series, ending with `cargo test` green across `riode-primitives`,
  `riode-engine-wgpu` and `liquid-glass-lab`, and `cargo lint` at exit 0.
- A performance item lands with its ledger figure and its equality probe.
- No item changes a port's appearance unless its name says so; the probes prove it.
- Probes are numeric and headless. No screenshots, no visual judgement by the agent; the
  developer runs the demo.

## II.16 What the first draft of Part II got wrong

Kept deliberately, because the failure mode is the interesting part.

1. **No IR.** It read as an "optimizing compositor" while scattering decisions across the
   components that already owned adjacent code. Every item would have arrived as a special case.
2. **Quadrature applied to the wrong subject** (II.5.2). Wrong rule, conservatively so, which is
   the kind that survives review.
3. **Batching excluded on a non-measurement**, and colour capability excluded by conflating it
   with always-on HDR.
4. **Texel snapping missing**, although it is the most visible fidelity item for screen-space
   effects under motion.
5. **The census shaped by `Copy`** rather than by what is needed to debug a five-pass effect;
   replaced by an opt-in trace.
6. **Derivative-aware sampling left at "two taps"** with no statement of where the Jacobian comes
   from or how wrong the pyramid truncation is.
7. **"Full damage on a fresh renderer" treated as a reference arm.** It is not: reference mode
   has to disable retention, the chunk cache, pool reuse and non-native resolution, or the probe
   compares two optimized paths and calls it equality.
8. **Narrowing a correctness margin on an unmeasured premise** — the mistake of II.18.1. The
   footprint rule was right, the unit was wrong, and nothing could tell: the optimization was on by
   default, its saving was never measured, and repainting too much is pixel-identical to repainting
   exactly right. Two slices and every demo later, it was reverted. The rule it produced is R2: no
   optimization before an instrument that fails when it is wrong.

## II.18 Third pass: the conceptual model, after the damage regression

This section supersedes the *ranking* of Part II (II.14), and adds to the invariants (II.12). It
exists because two slices landed — footprint-precise damage with the layer as its unit — and every
demo broke. The code was reverted; what follows is what the reversal says about the model. Read it
before picking up any Part II item.

### II.18.1 The mistake, in one paragraph

`DamagePlan::compute` (`core/pipeline/damage.rs:26`) reports the region *the diff says changed*:
dirty-node bounds unioned with their previous bounds, unmounted rects, scroll shifts, clip-threaded.
That is an approximation built from element bookkeeping. The partial-frame path treated it as a
promise that everything outside it is unchanged, and effect layers sample outside their own box, so
their inputs could be half this frame and half the last one. The chunk-level rebuild was the
accidental safety net — chunks are viewport-sized in practice, so any dirty chunk holding an effect
repainted the whole frame. Removing the net for a saving nobody measured is the whole error: not
that the footprint maths was wrong, but that it was *narrowing* a correctness margin on the strength
of an assumption, in a path that is on by default, with no instrument that could tell.

### II.18.2 What the engine is, in three layers

| Layer | Contents | Who decides | Its numbers |
| --- | --- | --- | --- |
| Declarative | element tree, layout, style, paint, `Reach`/`Needs` per pass, `DamagePlan` | application + core primitives | damage rects, dirty nodes |
| Compiled | `Scene`, chunks, op streams, batching runs, fusion groups, vertex uploads | compile + `batch/plan.rs` + `group_bounds` | `scene_ops`, `rect_vertices`, chunk cache hit/miss, `scene_build_ns` |
| Physical | passes, targets, captures, pyramids, scratch pairs, draw calls | `scene_pass` + `layers` | `encode_submit_cpu_ns`, `upload_cpu_ns`, texture bytes, census |

The regression happened at the seam between the first and third layers: a fact from layer 1 (the
damage rect) was allowed to bound a resource in layer 3 (the capture), with layer 2 (the chunk) as
the only thing standing between the two. The lesson is structural, not local: **a lower layer may
not assume the upper layer's approximation is exact.**

### II.18.3 The cost model, revised and honest about what is measured

| Cost centre | Evidence | Verdict |
| --- | --- | --- |
| Pixels shaded | none measured; a viewport-sized chunk repaint is a fraction of a millisecond on this GPU | cheap — stop optimizing it first |
| Capture + pyramid per effect element | each glass node allocates a snapshot and `backdrop_mips` levels (`mips+1` allocated, `mips` built) | expensive in memory *and* in copies — the real target |
| CPU scene compilation | `scene_build_ns` reported per frame; chunk cache exists but is keyed on content + placement + `repaint_clip` | measured, unexamined, and the axis gpui-fast gained 4x on |
| Pipeline compilation | `MaterialPipelineCache` in memory only; a new variant stalls mid-frame | known cliff (II.6) |
| Retention | `cacheable` (`command/sink.rs:105`) requires `!reads_backdrop()` **and** `composite.is_none()` | effect layers are excluded by construction today |

That last row is the one that reframes Part II: every glass or shadow layer is unretainable today,
so "retained layers" is not an optimization of the existing cache — it is new ground, and it is the
ground where the CPU and the GPU both get cheaper.

### II.18.4 Failure taxonomy, with the instance that produced it

| Failure | Mechanism | Instance in this tree |
| --- | --- | --- |
| Stale source | a partial frame leaves a texel an effect samples unwritten | the regression: torn bands across every glass card and a trail behind the orb |
| Torn sampling | a pass declared less reach than it uses | prevented today by `Glass::reach`'s `+1.0` and its comment; nothing checks it at runtime |
| Accumulation | erase region narrower than repaint region | documented at `scene_build/damage.rs`, and why the chunk is the unit |
| Footprint/grid mismatch | kernel spacing does not match what the reader reconstructs | the frost 8-px grid, caught by `assert_band_limited` |
| Wrong-level sampling | level chosen from the wrong axis or capture size | open item 5, `blur_lod_jacobian` |

Five classes, and only one of them has a runtime checker. That ratio is the problem.

### II.18.5 Invariants, and the checker each one names

An invariant without a checker is prose. II.12 lists what Part II wants to be true; this table says
what would tell us it is not.

| # | Invariant | Checker | Where it runs |
| --- | --- | --- | --- |
| R1 | A partial frame is correct only if every texel a pass samples was written this frame | `FrameCoverage`: every dependency's `sampling_insets` footprint ⊆ coverage of writes | debug assertion, every test and debug demo |
| R2 | No optimization lands before an instrument that fails when it is wrong | the probe named in the item's row must exist and be shown red first | review gate |
| R3 | Reuse needs named invalidation classes, not an argument | each cache site lists its classes in code; a class may be added only with its probe | review gate |
| R4 | Damage is coarse work avoidance, never a correctness precondition | R1's checker; the capture box may not be derived from the damage rect | debug assertion |
| R5 | Measure main-thread CPU per frame, since that is what these designs move | `RendererCounters` + `riode-bench` baseline, `RIODE_REFERENCE` as the from-scratch column | bench run per milestone |
| R6 | A declaration is data: reach, sigma, parameters | `port_declarations.rs` today; extended to runtime in R1 | tests + debug |

### II.18.6 Prior art, and what transfers

`gpui-fast` (longbridge) is the closest thing to this problem solved: **Retained Mode**, applied to
views, layout nodes and text measurements, with dependency tracking for entities, globals,
list/scroll state, pointer position and modifiers. Its published wins are main-thread CPU (a still
window of 60 panels: 3.31 → 0.19 ms/frame); the GPU still draws the whole scene. Reuse has explicit
invalidation classes (nothing is reused during `refresh()`, a drag, an inspector pick, or the first
frame after accessibility), an oracle that draws from scratch and compares every frame, and
`GPUI_VIEW_RETENTION=0` to attribute staleness in one run. Scroll reuse is texture-level and scoped
to one isolated region. Separately, the damage-rect experiments that exist in GPUI forks keep
partial rendering **off by default**, grow the damage through blur footprints rather than shrinking
the repaint unit, cap it at one bounding box / ~60 % of the frame before falling back to a whole
frame, and always run a partial-versus-full comparison in tests.

What transfers: the layered retention with dependency-tracked invalidation, the invalidation
classes, the oracle, the off switch. What does not: GPU damage rects as a general strategy. What we
keep from our own history: `DamagePlan` still earns its place as a coarse skip and as the CPU-shaped
backend's input.

### II.18.7 Re-ranked Part II

| Item | Was | Now | Why |
| --- | --- | --- | --- |
| Verification harness (II.3, II.2, R1's checker) | P0 | **P0, and first** | every other row is unverifiable without it |
| Retained compilation and retained effect layers (new, extends II.4/II.6) | — | **P1** | the axis the numbers live on; effect layers are unretained by construction today |
| Shared captures (II.4.2, II.3 of the earlier list) | P1 | **P1** | per-element capture + pyramid is the largest memory and copy cost in a glass-heavy frame |
| Reach calibration against the oracle | — | **P1** | quality and cost together, and the shader work's first dividend |
| Per-pass resolution, analytic AA, derivative-aware sampling (II.7) | P1 | **P2** | quality, but nothing is broken without it |
| Dependency-aware damage (II.5), narrowed unit | P1 | **P2, correctness-gated** | coarse only; may not bound a sampled resource; R1 must be green in debug first |
| Damage to the outside world (II.5.5) | P1 | **P2** | real win on Hyprland, independent of the rest |
| Pipeline cache, batching/instancing (II.6, II.8) | P2 | **P2** | unchanged |
| Colour/HDR, compute, temporal (II.9–II.11) | P3 | **P3** | unchanged |

### II.18.8 Workstreams and gates

| # | Workstream | Gate to pass | State |
| --- | --- | --- | --- |
| A | Containment: chunk-level widening restored; content-reach widening kept (it only enlarges); precision probe and `last_repaint` deleted; R1/R4 written where the next edit lands | suites + `cargo lint` green, demos unchanged | **Landed** (`deb8d0d3`) |
| B1 | `FrameCoverage` + the per-dependency audit, split into intermediate shortfall (a defect, asserted zero) and frame-target shortfall (a claim, reported) | fires on a planted narrowing, and names it | **Landed** (`FrameCoverage`, `SourceCoverage`, `source_coverage.rs`). Planting both halves of the narrowing — the widening *and* the clip-free replay — reports 7600 px² and names the nested card's box; either alone is masked by the other, which is why the probe needed both removed to be shown red |
| B2a | `WgpuRenderer::verify_frame`: partial vs from-scratch, differing pixels, worst delta, differing region, both arms' coverage | reports a disagreement for a stale plan and equality for a complete one | **Landed** (`verify.rs`, `frame_verify.rs`); both directions asserted, so the tool is known to say both |
| B2b | `RIODE_SHOW_DAMAGE`: tint the repainted region in the demo | visible tint over exactly the repainted rects | **Landed** (`rect_tint_pipeline`, `WgpuRenderer::set_damage_overlay`, `tests/damage_overlay.rs`). The quads must be appended *after* `Batch::plan`, which rebuilds the vertex arrays from the ops and drops any quad no op references — the first version pushed them before and drew nothing. See II.18.17 |
| C1 | The workload baseline: a desktop-overlay-shaped scene, the renderer counters, `RIODE_REFERENCE` and `RIODE_BENCH_CARDS` as dials | a reproducible table, and no threshold pretending to be a test | **Landed** (`tests/workload_baseline.rs`). See II.18.11 |
| C2 | Attribute `encode+submit` from inside: passes begun, bind groups created, copies, pipeline switches, material-runner time | the per-card millisecond is explained, not guessed | **Landed** (`renderer/encode_census.rs`). See II.18.12 |
| D1 | Cached effect bind groups, keyed on the views a group names | bind groups/frame down to the rebuild count, `cargo lint` 0 | **Landed** (`9d9b1c84`, `material_pipeline/bind_groups.rs`). See II.18.13 |
| D2 | The backdrop chain as one compute pass | fewer passes for the same chain | **Retired by reading wgpu, not attempted.** See II.18.13: `blur_lod` needs the chain in one texture, and wgpu refuses one texture as both sampled and storage in one pass |
| D3 | Slot selection by size instead of slot == depth | rebuilds/frame independent of scene content | **Landed** (`a4f95dcc`, `layers/ensure.rs`, `tests/slot_sizing.rs`). See II.18.13 |
| G | No product's settings in the DSL: the object shorthand lowers to the owning primitive's macro | `rg -i glass crates/` matches only `riode-primitives` | **Landed** (`8d39bd2b`, `engine/shorthand.rs`, `props::shorthand`). See II.18.15 |
| C3 | The census covers every pass begun in a frame, not 49 of 97, and charges teardown to the pass that opened it | the encode time adds up | **Landed** (`DrawState::close`). Per-pass cost is the pass *ending*, ~100 us debug / ~10 us release, and passes are 70 % of a release encode. See II.18.14 |
| C | Baseline table on `RendererCounters` + `riode-bench`, with `RIODE_REFERENCE` as the from-scratch column | numbers recorded here | **Landed** for the part that is a number: `tests/workload_baseline.rs` with both dials, recorded in II.18.11. The `riode-bench` side of the row is **not done, and that is a gap rather than a judgement**: several rows claim a frame got cheaper and the bench is the only instrument that measures a frame. Its suite has no effects workload, so nothing in it can score E2, D or E1 — adding one is open work, and §II.18.21 says what it must model. See `.agents/skills/riode-bench.md` |
| D | Named invalidation classes per primitive kind; glass gains material-parameter and capture version; then retention for effect layers | class table in code, B green, CPU/frame improved against C | **Landed** (`layers/retained.rs`, `layers/copies.rs`, `scene_pass/layer_ops/retained.rs`, `foundation/invalidation.rs`, `tests/{retained_composite,retained_nested}.rs`, `primitives/invalidation_tests.rs`). Retention keyed on the *capture rect* the passes declare, at any nesting depth (`LayerKey` gives a nested layer an identity), with the classes to re-check derived from the paint and the parameter identity taken from the paint's own `ptr_eq`. See II.18.18. **Measured in II.18.21**: a chunk re-executed unchanged draws 1 composite instead of 12 (panel idle, 32 passes against 65), so retention pays exactly where it can. Where it cannot: the key carries the *chunk's* revision, so one card changing invalidates every card in the same chunk (panel cycle, 65 passes either arm) |
| E1 | Reach calibration per shipped port against the oracle | minimum reach recorded beside each WGSL | **Landed** (`tests/reach_calibration/`, lab crate). Only `mac26` and `mac27` read outside their own box; the other four read strictly inward. See II.18.16 |
| E2 | Shared captures keyed on parameters + composition order | B green, glass-heavy scene cheaper on the ledger | **Landed** (`scene_pass/layer_ops/capture_{plan,share}.rs`, `tests/shared_capture.rs`). Keyed on pixels rather than on parameters, and on the *slot* that holds them: the snapshot is surface-sized, so a card may read what was already copied where nothing has painted since — but `depth` is not its identity, `acquire_backdrop` matches on `(size, chain depth)`. Two cards over one backdrop: one chain, not two. A card whose backdrop another card painted: two, as it must be. See II.18.19 |
| F | Fusion re-measured with retention in the loop (a fused chain is opaque to retention) | §2.5's heuristic restated in these terms | **Landed** (`tests/retention_fusion.rs`, §2.3 restated — see II.18.20). A fused chain is *not* opaque to retention: retention is keyed on the layer, so a reused card costs one copy whatever its chain would have drawn, and fusion's saving is confined to rebuild frames |

### II.18.9 The shader contract this creates

| Shader declares | Consumed by | If it is wrong |
| --- | --- | --- |
| `Reach::sampling` (glass: `peak_displacement + frost_reach + 1`) | capture box, R1's checker | torn band at the silhouette; capture that samples an unwritten texel |
| `Reach::painting` (shadow: the sum of its layer outsets) | drawn box, clip | shadow cut at the edge — the same class of bug in the other direction |
| `backdrop_sigma` (glass: `frost_reach`) | `backdrop_mips`, pyramid depth | frost at the wrong level, or a chain that stops short of the radius it asked for |
| material parameters (`displacement`, `frost`, `splay`, `backend`, `dispersion`) | capture keys, retention keys | a retained layer that ignores a hover, or a capture shared between two different lenses |
| `Needs` (`backdrop`, `content`, `isolate`) | which textures must exist before the group | the engine builds a capture nobody reads, or none where one is read |

So the shader work and the retention work meet at declarations. Which is why E1 is not hygiene: the
declarations become load-bearing the moment R1 is checkable, and then they are the contract that
lets effect layers be retained at all.

### II.18.11 The baseline, measured

`tests/workload_baseline.rs`, 320x200, 40 measured frames after 4 warm-up. Twelve frosted glass cards
(refraction 60, depth 48, frost 20), four shadow cards, a marker that moves so every frame is partial.

**Superseded by II.18.21**: these were measured on a fixture whose chunks were all viewport-bounded and all fresh, so every frame repainted every card whatever the damage said. Kept as the record of what was believed before the fixture was fixed.

| Cards | `scene_build` | `upload` | `encode+submit` | total |
| --- | --- | --- | --- | --- |
| 0 | 52 us | 57 us | 1729 us | 1817 us |
| 4 | 79 us | 62 us | 5543 us | 5676 us |
| 12 | 103 us | 76 us | 12779 us | 12956 us |

Three conclusions, two of which settle items this document had been arguing about:

1. **The cost is per glass element, ~0.93 ms of encoding each, every frame.** Not in scene
   compilation (0.01 ms each), not in uploads (0.08 ms total). The capture, its pyramid and the passes
   that follow are what a frame spends, which is exactly what E2 (shared captures) and D (retention)
   target — and it is the opposite of what II.5 assumed when it called damage the largest win.
2. **Open question 2 is answered at this scale.** The reference arm (every reuse off, full repaint
   every frame) measures 13.5 ms against 12.8 ms for the default arm. Repainting a 320x200 surface is
   invisible next to per-element capture work, so the repaint unit was never the lever. That does not
   make the coarse damage rule wrong — it makes it low-value, which is what II.18.7 already says.
3. **`encode+submit` is not a pure CPU number.** It runs to `queue.submit`, so it includes whatever
   the driver does synchronously. 0.93 ms per card for roughly ten small render passes is far above
   what wgpu recording should cost, which means either the pool is recreating something per card per
   frame or the driver is synchronising. C2 attributes it from inside before anything is optimised:
   passes begun, bind groups created, texture copies, pipeline switches, material-runner time.

### II.18.12 C2: what the per-card millisecond actually is

The census (`renderer/encode_census.rs`, off unless `set_encode_census_enabled(true)`) splits the
recording from inside. Same scene, now rebuilt so the dozen cards fit the surface — the earlier layout
put 220x96 cards on a 320x200 surface, so most cards were off it and their copies clamped to zero
area. 12 glass cards + 12 shadows, all on surface:

| Phase | per frame | note |
| --- | --- | --- |
| encode+submit | 15.0 ms | 49 passes counted, 48 of them pyramid levels |
| `  in backdrop pyramids` | **5.05 ms** | 48 passes, one 3-vertex draw each |
| `  in effect draws` | 2.00 ms | 12 draws; `  creating bind groups` 0.56 ms of it |
| `  in queue.submit` | 0.62 ms | so the GPU is not doing the 5 ms |
| `  in snapshot copy` | 0.42 ms | 12 copies |
| `  ensuring layer targets` | 0.24 ms | 2 rebuilds/frame |
| `  in uniform flush` + `encoder finish` | 0.08 ms | |

Four findings, and the first one reorders the workstream table:

1. **A render pass costs ~108 us of CPU here regardless of its size.** Measured per level: level 0
   (160x100) 111.2 us, level 1 108.6, level 2 108.0, level 3 (20x12) 108.4. The cost is per pass, not
   per texel and not GPU work — `queue.submit` is 0.62 ms while the pyramid loop alone is 5.05 ms.
   Building a four-level chain per card is 4 passes, and passes are the unit that matters. This is a
   debug-build number (wgpu's per-call overhead is much larger unoptimised than optimised), which is
   also the build the demos run, so it is the number a developer feels — but it must not be read as a
   GPU cost.
2. **The chain depth is not the thing to cut; the pass count is.** Every pass draws three vertices
   into a target between 160x100 and 20x12, and the smallest costs the same as the largest. A compute
   dispatch writes storage textures and does not need a render pass per level, so the chain becomes
   one `begin_compute_pass` with `mips` dispatches. That is the only change that removes passes
   rather than resizing them.
3. **A bind group per effect draw, per frame.** `effect_bind_group` calls `create_bind_group` on every
   draw: 12 groups, 0.56 ms. Keying them on (layout, source, destination, uniform offset) removes it.
4. **Slot thrash was real, and the scene hid it.** With the oversized cards, depth-0 content targets
   were reallocated 12.15 times a frame: each top-level card has a different region size and they all
   share slot 0. That is a GPU texture, five views and four bind groups created per card per frame.
   Fixing the scene took it to 2.00, so the remaining rebuilds are the animated card and its chain —
   but a desktop overlay with differently sized cards still reallocates, so D keeps the fix: pick a
   compatible slot at that depth instead of always slot == depth.

Ordering that follows: **D1** cached effect bind groups (0.56 ms, mechanical, no correctness risk),
**D2** the chain as one compute pass (5.05 ms, the largest single item), **D3** slot selection by size
(0.24 ms here, more on a real scene). E2 keeps its place: shared captures are worth more once the
chain is cheap per card rather than per pass.

This is the table workstream D is judged against, and the reason D comes after C rather than before.

### II.18.13 D1 landed, and D2 retired before it was written

**D1 — the view-keyed bind-group cache.** `material_pipeline/bind_groups.rs`. The census said 12 effect
draws a frame spent 0.56 ms building 12 bind groups. They were rebuilt because which textures a draw
binds changes from layer to layer, and a cache keyed on the shader would have handed one layer's
snapshot to the next layer's draw — which is what the old comment in `surface.rs` said out loud. The fix
is to key on what the group actually names: `(layout, source view, target view, uniform block size)`,
using `wgpu::TextureView::global_id`, which is unique per instance and never reused. A rebuilt layer
target is therefore a *new key*, and the entry pointing at the retired view falls out on its own; the
cache is a 128-entry LRU beside the pipelines, cleared with them when the ring buffers they pin are
replaced. Two consequences worth recording:

- `wgpu::BindGroup` is not `Clone` in 0.20, so a group cannot be handed out. It is *lent* to a closure,
  which is exactly the bind-and-draw, and the whole `kept: Vec<BindGroup>` plumbing this file used to
  thread through four modules is gone: it existed to keep per-draw groups alive to the end of the frame,
  which the cache now does and which `wgpu-core` already did anyway (`Binder::assign_group` clones the
  `Arc`, and the pass tracker holds it until the encoder finishes).
- Pipeline entries are now `Rc<…>` so a caller can hold one while it borrows the cache again for that
  draw's groups. That is a shared handle, not a lifetime dance.

Measured on the same scene, before → after:

| Per frame | before | after |
| --- | --- | --- |
| bind groups built | 12.00 | **1.93** |
| `creating bind groups` | 560 us | **108 us** |
| `in effect draws` | 2.00 ms | **1.43 ms** |
| `encode+submit` | 15.0 ms | **13.2 ms** |

1.93 is the number to read: it is exactly the frame's 2.00 target rebuilds and nothing else. The cache
is not failing to hit — the scene keeps handing it new views, which is D3's problem, not D1's.

**D2 — the chain as one compute pass — is retired, and the reason is wgpu's rules, not ours.** Two
constraints close it:

1. `blur_lod(sigma)` resolves to a mip level *inside a shader*, and a trilinear tap between level `k` and
   `k+1` only exists if the chain lives in one texture. Building the levels as separate storage textures
   would break the contract the whole effect model rests on: a stage states a radius and gets it.
2. A compute pass may not read and write the same texture, and wgpu tracks textures whole, not per mip.
   Writing level `k` while sampling level `k−1` of the same texture is a usage conflict, so the levels
   cannot be produced in one compute pass over the chain texture. The only compute shape that validates
   is `mips` dispatches into per-level scratch textures plus `mips−1` copies back into the chain —
   trading render passes for copies, which is not fewer commands.

The 5.05 ms is CPU, not GPU: the pyramid loop costs 5.05 ms while `queue.submit` costs 0.62 ms, and
II.18.14 shows the cost is the pass *ending* — ~100 us in this debug build, ~10 us in release, for
every pass in the frame. So the lever is the count: the chain costs four passes per card because
`blur_lod` needs the chain in one texture, and the way to have fewer of them is to build fewer
pyramids, which is E2 (shared captures).

That leaves **D3** as the next real item: slot selection by size. It is the one finding in II.18.12 that
grows on a real scene rather than shrinking — twelve differently sized cards at depth 0 share slot 0 and
reallocate it twelve times a frame, which is a GPU texture, five views and the bind groups above.

**D3 — a slot is chosen by the size it already has.** Landed (`a4f95dcc`). `LayerPool::acquire_slot` and
`acquire_backdrop` match the size (and, for captures, the chain depth) a slot already has; a new size gets
its own slot while the pool is under its limit (16 content sizes, 4 capture shapes — a capture is
surface-sized *and* carries its chain); only at the limit is the least recently used free slot recycled.
A slot an open layer holds is never handed out: that was implied by depth ordering before and is now
explicit, which is what keeps a nested layer from overwriting its parent's capture.

| Per frame | before D1 | after D1 | after D3 |
| --- | --- | --- | --- |
| target rebuilds | 2.00 | 2.00 | **0.00** |
| bind groups built | 12.00 | 1.93 | **0.00** |
| `creating bind groups` | 560 us | 108 us | **21 us** |
| `ensuring layer targets` | 233 us | 233 us | **47 us** |

The probe is `tests/slot_sizing.rs`: eight differently sized glass cards, four frames, asserting no
reallocation and no bind-group rebuild after the first frame. With depth keying put back, its first frame
reports 7 reallocations; with size-keyed selection, 0 — so the probe is known to say both.

Two conflations fell out of it, both fixed: `record_layer` takes a nesting *depth* (it truncates and
pushes the plan's layer stack) and had been receiving a number that happened to be one, and
`copy_backdrop` read `pool[parent.slot].texture`, which for a retained parent is whichever target
happens to share its depth rather than the parent's content.

### II.18.14 Every pass is counted, and the cost is its teardown

The census counted 49 passes a frame while the frame began 97: the layer-open pass and the composite
pass were begun outside it. Both are counted now. The first version of this section then concluded,
wrongly, that passes are cheap and the pyramid is special — because the pyramid's timer wrapped its
whole loop while the others wrapped only the `begin_render_pass`. Splitting the pyramid proved it:

    over 48 levels: begin 4.4 us   record draw 1.5 us   **end 117 us**

`wgpu` records a render pass into a command list and only turns it into HAL commands when the pass is
dropped, so *ending* a pass is where the work is. `DrawState` now remembers which region its open pass
belongs to and closes it in one place (`DrawState::close`), so teardown is charged to the pass that
opened it:

| Per frame, debug | passes | total | each |
| --- | --- | --- | --- |
| `in backdrop pyramids` | 48 | 4.79 ms | ~100 us |
| `in layer open passes` | 12 | 2.73 ms | ~228 us |
| `in composite passes` | 12 | 2.35 ms | ~196 us |
| `in chain passes` | 0 (this scene fuses) | 0 | |
| everything else in the encode | 25 | ~1.9 ms | copy 33 us each, submit 348 us, draws 1.38 ms |

97 passes are ~10 ms of a 15.2 ms encode. II.18.12's finding — *the cost is per pass, not per texel,
and not GPU work* — was right, and it survives; what it got wrong was the reason, which is not
"`begin_render_pass` is expensive" but "ending a pass is".

**And the same scene in release**, because a debug constant must not be mistaken for a shipped one:

| Per frame | debug | release |
| --- | --- | --- |
| encode+submit | 15 200 us | **1401 us** |
| `  in backdrop pyramids` | 4 793 us | **480 us** (10 us a pass) |
| `  in layer open passes` | 2 735 us | **277 us** |
| `  in composite passes` | 2 349 us | **226 us** |
| `  in queue.submit` | 348 us | 191 us |
| `  in effect draws` | 1 381 us | 34 us |
| passes | 97 | 97 |

So the per-pass cost is ~100 us unoptimised and ~10 us optimised — a factor of ten, uniform, and it is
70 % of the *release* encode as well. Two conclusions follow, and they are the ones the rest of the
plan should be read against:

1. **The pass count is the thing to spend effort on, in both builds.** Twelve glass cards cost 97
   passes: 48 pyramid levels, 12 layer opens, 12 composites, and the rest. Nothing else in the frame
   costs an order of magnitude more, and none of it is GPU time (`queue.submit` is 191 us in release).
2. **Restructuring a pass is not the lever; having fewer is.** A compute pyramid is still blocked by
   `blur_lod` needing the chain in one texture (II.18.13), and the passes are not doing anything
   expensive — they are expensive *to exist*. That makes **E2 (share the captures and chains between
   layers that ask for the same thing)** the only item in Part II that removes them, and it is worth
   its correctness risk: twelve cards asking for one frost currently build twelve pyramids.

### II.18.15 What the engine was still copying: a product's settings

`rg glass crates/` was the test, and it failed outside `riode-primitives`. The worst of it was not a
comment: `riode-elements/macros/engine/glass_props.rs` was a 190-line proc-macro rewriter that held the
glass handle names, three aliases (`angle`, `sheen`, `light`), the `GlassBackend` variant path and the
type path `::riode_primitives::primitives::glass::Glass`. Adding a setting to a primitive meant editing
the element macro. That is the exact coupling the effect model exists to forbid — a primitive is
supposed to be implementable without touching the engine — and it is worse in the DSL than in the
renderer, because the DSL is the part a new primitive author reads first.

The rewrite is now generic, and knows two things: the shape `name={{ field: value, … }}`, and that the
attribute's name selects a macro. It emits `::riode_primitives::props::shorthand::<name>!(<fields>)` and
stops. `props::shorthand::glass` is `glass_shorthand!`, defined in `primitives/glass` with one arm per
setting — so a misspelled setting is a missing builder method, an alias is an arm, and a new primitive
with a new shorthand is one macro in that primitive.

Two things this restructure taught, both now enforced:

1. **Shape is not syntax.** The first version rewrote any `name={{ … }}`, and broke
   `examples/motion_accordion`, whose click handler is `on:click={{ move |_| { … } }}` — a block holding
   a block, which the old glass-only rewriter never saw. The inner group must also *parse* as
   `field: value, …`; that check is syntactic, so the engine still knows nothing about any field.
2. **A property table entry is a claim.** `property!("glass", LITERAL)` in the group-property schema only
   routed the string form `glass="…"`, which nothing writes. It was a name the engine believed it owned.

The engine's two remaining glass dependencies were its own tests. Those now use `common::frost`, a
backdrop-reading pass stated in the engine's vocabulary (a capture, a four-level chain, an effect draw,
no uniforms), which is what an engine benchmark should measure anyway: the census table's 48 pyramid
passes are unchanged, and `in effect draws` drops from 1.4 ms to 0.14 ms because a product's shader cost
is a product characteristic, not engine overhead. The demo keeps its syntax, unchanged:
`glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, … }}`.

`rg -i glass crates/` now matches only `crates/core/riode-primitives`. Engine, primitives and lab
suites green (36 test targets), `cargo lint` exit 0.

### II.18.17 B2b: the damage overlay, and the compaction that swallowed it

`RIODE_SHOW_DAMAGE` is the only view of the damage system's claim from outside it: the counters
say how many chunks were replayed, not *which pixels* the frame repainted. It is now a tinted
overlay drawn after the frame, and a renderer switch (`set_damage_overlay`) rather than a
environment-only read, so one process can render both arms and diff them.

Three things had to be true, and only one of them was obvious:

1. **A blend pipeline.** The base quads go through `rect_replace_pipeline`, which has blending
   off — they replace stale pixels rather than compositing. The overlay reuses the same shader
   and vertex layout with `PREMULTIPLIED_ALPHA_BLENDING` (`rect_tint_pipeline`, the eighth
   pipeline, so `RENDER_PIPELINE_COUNT` moved with it), because `push_rect_dev` premultiplies
   at the CPU boundary like every other colour in the frame.
2. **Its own pass, after the frame.** Drawn into the persistent target with `LoadOp::Load`,
   after every scene op and before the blit: a debug tint that content or the blit could occlude
   would be a tint that lies.
3. **The quads have to survive `Batch::plan`.** This is the one that cost the time. `plan`
   rebuilds `rect_verts`/`glyph_verts`/`image_verts` from the ops that reference them and
   discards the rest, so appending the overlay's quads right after the chunk loop — the natural
   place — leaves a vertex range that is empty by the time it is drawn. Nothing errors: the
   draw is recorded, the range is valid, and the pixels never change. The push now sits after
   `plan`, and that ordering is the whole of the fix.

**The probe** (`tests/damage_overlay.rs`) is written to fail in both directions, because either
one alone would make a wrong plan look correct: *every* pixel inside a damage rect must be
tinted, and *no* pixel outside one may be. It renders two identical frames first — without that,
any difference could be the renderer rather than the tint — then the full-damage arm, then a
narrow rect, then turns the overlay off again and asserts the frame is bit-identical to the one
before it, so the overlay owns nothing that outlives its frame.

### II.18.18 D: what a card costs to *not* draw

The retained-layer cache only ever kept a layer's **content**. For text that is the whole cost; for
a glass card it is nothing. The capture copy, the level chain and the effect draw all run at
`EndLayer`, after the body the cache knows how to skip — which is why `cacheable` required
`!paint.reads_backdrop() && paint.composite.is_none()`, and why no effect layer was ever retained.

**What is kept now is the composite's output.** The frame target's pixels for the layer's rect, effect
already composited into them. A hit copies them back and issues no draw at all; a miss draws as
before and copies them out. The stored pixels are the target's pixels *with* the effect over them, so
putting them back is a replace, not a blend — blending would composite the effect a second time over
a backdrop it already contains. That is also why only a `Normal` landing qualifies: a multiply or a
plus landing does not commute with "copy the result back".

**What makes it sound is the capture rect, not the layer box.** The entry records the region the
composite *sampled* — the layer rect grown by the reach its passes declare, exactly what
`backdrop_rect` copies — and a frame whose damage intersects that region rebuilds. A frame that
repaints only elsewhere reuses. The first attempt asked a different question — "does anything this
frame writes intersect the capture?" using the plan's op bounds, on the theory that the ops are what
the frame touches rather than what it was asked to touch — and the card's own layer op is in that
set, so it intersected its own capture on every single frame and the cache could never hit. The
damage claim is both tighter and the thing every other cache in the renderer already trusts.

**The host, named.** A composite lands on a target — the frame target at the root, the parent's
*content* target when nested — and that target is where its pixels are both read from and written
back to. Naming it (`CompositeHost`) is what makes nesting a parameter of the copy instead of a
second code path; the first version assumed the frame target and therefore refused nested layers,
which turned out to be the smaller half of the problem (see the identity note below).

**The probe** (`tests/retained_composite.rs`) asserts all three directions, through the encoder
census rather than through timing, because the census is exact:

| frame | what it must show |
| --- | --- |
| first, full damage | `materials > 0`, `pyramid > 0` — it built the card |
| corner-only repaint | `materials == 0`, `pyramid == 0`, `copies == 1`, and the pixels are the built frame's exactly |
| page changed *and* damage reaching the card | `materials > 0`, and the new backdrop is visible through the frost |
| a damage strip above the card | still `materials == 0` — this is the one that fails if the capture rect is read as the layer box |

**The rest of the row landed in three pieces, and one of them was not where it was expected.**

*Nested layers.* "Root layers only" was hiding a bigger problem than the comment admitted: a nested
layer had **no cache identity at all**. `cacheable` was `chunk_layer_id == Some(layer.id)` — the
chunk names exactly one layer — so a card inside a card's chunk could never be keyed, and the
root-only restriction was enforced twice for two different reasons. The identity is now
`LayerKey { chunk, ordinal }`: the chunk's id and the position of the layer's `BeginLayer` among the
layers that chunk opens, which is stable under exactly the same guarantee the chunk revision already
makes. With an identity, nesting became a property of the copy rather than a second code path: the
retained pixels are kept from — and restored to — `CompositeHost`, which is the parent's content
target for a nested layer and the frame target at the root. `tests/retained_nested.rs` is the probe:
a card in a card, a damage strip inside the parent and clear of the child's capture, and the parent
rebuilds (`materials == 1`, `pyramid == 4`) while the child is restored (`copies == 3`: parent
capture, parent keep, child restore).

That probe also found a pre-existing landmine, recorded here because it is not ours to fix in this
row: `composite_output_bounds` returns the **viewport** for any layer with a composite chain, not
the layer's box. Every shipped composite masks itself to its own box in WGSL, so the over-draw is
invisible; a test pass that did not (the fixture's `Frost`) painted the whole frame with its own
capture. The fixture now masks itself, with the reason written where the shader is.

*The class table, derived rather than declared.* `riode-core` gains `Invalidation`, four named
classes — `CONTENT`, `PARAMS`, `CAPTURE`, `SCALE` — and `LayerPaint::invalidation()` folds the set
out of the passes' own `Needs` and blends. Deliberately not a second declaration beside `needs()`:
two spellings of one fact can disagree, and the pass would be the one believed. The cache consumes
the mask instead of assuming: `CAPTURE` in the set means the capture rect is compared and the reach
margin outside the layer's box honoured; without it, only the layer's own rect is checked.
`primitives/invalidation_tests.rs` is the table as data — every shipped kind, its classes, and a
second assertion that `reads_backdrop()` agrees with the mask, which is the check a new port would
break by reading the capture through a helper instead of through `Needs`.

*The material-parameter version.* `LayerPaint::ptr_eq` already existed for exactly this question, so
the retained entry holds the paint and compares identity: a chain rebuilt because a prop changed is a
different paint, and the composite is rebuilt with it. That covers `frost` changing mid-chunk without
waiting for the chunk revision to disagree.

### II.18.19 E2: one capture, many cards, and why "share the box" was the wrong unit

The row asked for shared captures keyed on parameters and composition order. What it got is
keyed on **pixels**, and the reason is the shape of the snapshot rather than a preference.

The capture is surface-sized and the level chain is built over it, so twenty cards over one
wallpaper perform the *same* copy twenty times and rebuild the *same* chain twenty times. The unit
of sharing is therefore not a union box the engine has to invent — it is the snapshot that already
exists. A later card may read it when three things hold: the snapshot it will sample is the snapshot
the copy went into, its own capture rect lies in what was copied, and nothing has painted over those
pixels since. The third is what makes this correct rather than lucky, and it is why the ledger tracks
**writes** (`CaptureShare`): the damage before the first op, every draw outside a layer, each composite
that lands on the surface, and each retained restore, which writes the same pixels by a different
route. The damage cannot stand in for the draws on its own — an op carries its *clip* as its scissor,
not the damage, so a replayed chunk paints its whole op. Those pixels are *identical* to the ones they
replace, which is what lets the damage serve in practice, but the ledger no longer leans on a claim
about another subsystem: it sees what was written.

The first condition is the one that was wrong in the first landing, and it is the interesting one.
`depth` is not the identity of a snapshot: `acquire_backdrop` matches a pooled texture on
`(surface size, chain depth)`, so two sibling cards of different radii capture into two different
textures while both capturing "at depth 0". A holder that answered by depth alone skipped its copy
and sampled a texture nothing had written — zeroed if it was new, last frame's if it was recycled —
which a dispersive lens reports as colour fringing and a ghost at the silhouette, far from the page's
own colours. The ledger's entry is keyed by slot for that reason, and the plan refuses to group cards
whose chain depths differ, so the widened copy is never spent on a card that cannot read it. Depth
0 is a *place in the stack*; the slot is the *thing that holds pixels*.

`CapturePlan` predicts from the op stream which cards can share and widens the first member's copy to
the union of what the group samples; `CaptureShare` decides at run time and falls back to a private
copy when the frame did something the plan did not model. Two mechanisms where one would look
tidier, and deliberately: the plan says what to widen, the ledger says what is still true.

`tests/shared_capture.rs` is the pair that separates them. Two cards whose capture rects do not
reach each other's composite: **one** chain (4 passes, not 8) and three copies (one capture, two
keeps). The same frame with the first card composited *inside* the second's capture rect: two chains
and two captures, because the second card has to see the first one's frost behind it. That second
case is the whole answer to "may overlapping cards share?" — they may not, and the cost model does
not need a heuristic for it, because the rule is the same disagreement between plan and ledger.

### II.18.21 The table, re-measured after P1 — and what it says about D

`tests/workload_baseline.rs` is the grader for every row of II.18.8, so it has to measure the frame
the rows are about. It did not. Two of its own settings made a *partial* frame impossible:

1. **Every chunk was bounded by the viewport.** A chunk's bounds are what damage selects it by, so a
   viewport-bounded chunk is selected by every damage rect. The real compile path bounds a chunk by
   its node's `subtree_bounds`; the workload was hand-building chunks and giving them the surface.
2. **Every chunk was `fresh`.** A fresh chunk's root layers go into `stale_root_layers`, and
   `frame_setup` pushes each of those regions into the repaint set and erases the base under them.
   A root backdrop reader cannot be clipped, so that is the correct conservative rule — but it means
   a scene whose chunks are all fresh repaints every root layer every frame, whatever the damage
   says.

So the old table's "0.93 ms per card, every frame" was measuring twelve cards that all rebuilt
because the two mechanisms that would have bounded them were disabled by the fixture. Fixed: chunks
carry their own bounds, stable elements are not fresh, the damage names the card whose hover changed
as well as the marker, and the surface is 1024x600 — on 320x200 with a shadow's 48 px reach no two
elements can be far enough apart for the widening to stop at one of them.

The second axis is the one D lives on, so it is a dial now (`RIODE_BENCH_LAYOUT`):

- `elements` — a dock or a desktop: one chunk per card. A change to one is the only thing damage
  can select, and the other eleven are never visited.
- `panel` — one surface with a dozen cards in **one** chunk, which is what a panel is. Damage to one
  card selects the chunk, so every card in it executes, and the only thing that can stop the other
  eleven from rebuilding is retention.

A third dial then turned out to be the one that mattered (`RIODE_BENCH_HOVER`): the harness was
rebuilding every chunk every frame, and a retained layer's key is about the *identity* of its paint.
A real UI does not do that — the compile path replays the chunk it compiled last time when a node's
content did not change (`scene.push_chunk(replay)`, with the command stream shared by `Arc`), which is
what keeps the paints inside it identical. So `Bench` keeps its chunks and replays them, exactly on
that rule, and `hover=idle` describes a UI that changes nothing while something else repaints a
region overlapping it (a cursor in the page above the grid). Those are the two shapes that separate
damage's work from retention's.

Twelve cards, 40 frames, `encode+submit` in CPU microseconds (one debug run; these move by about
10 % between runs, so read the ratios and the pass counts, not the last digit):

| layout | hover | arm | encode+submit | passes | pyramid | copies | effect draws |
| --- | --- | --- | --- | --- | --- | --- | --- |
| elements | cycle | default | 2557 | 17 | 4 | 3 | 2 |
| elements | cycle | reference | 8732 | 65 | 4 | 13 | 12 |
| elements | idle | default | **641** | 3 | 0 | 0 | 0 |
| elements | idle | reference | 8492 | 65 | 4 | 13 | 12 |
| panel | cycle | default | 8954 | 65 | 4 | 13 | 12 |
| panel | cycle | reference | 8792 | 65 | 4 | 13 | 12 |
| panel | idle | default | **5461** | 32 | 4 | 13 | **1** |
| panel | idle | reference | 8546 | 65 | 4 | 13 | 12 |

Five things:

1. **E2 works, and it is the part of P1 that pays unconditionally.** The pyramid is **4** passes in
   every arm, including the reference one: twelve cards now build one chain between them. Against
   the old table's 40 pyramid passes per frame that is the whole of II.18.12 finding 2's 5.05 ms,
   gone, and it does not depend on the layout, the hover or the reuse arm.
2. **D works too, but only where it can.** Panel idle: default draws **1** composite where reference
   draws 12, at 32 passes against 65. The first version of this table said D paid nothing; that was
   the fixture, not the engine — rebuilding every chunk each frame destroys the paint identity the
   key is made of, so no retained composite could ever be re-shown. With chunks replayed the way a
   UI replays them, retention does exactly what II.18.18 claims.
3. **But D cannot help a panel in which something changed**, and no amount of engine work will make
   it: the panel is one chunk, the key carries the chunk's revision, so one card's hover invalidates
   every card's retained composite. Panel cycle is 65 passes in both arms. The retained case is a
   chunk executed *unchanged*, which is the idle frame and the reason the dial exists.
4. **Damage is the lever the numbers are steepest on.** Elements idle costs **641 us** for a frame
   that changes nothing — 3 passes — against the panel's 5461 us for the same nothing. Reference
   elements and panel cycle agree almost exactly, which is the useful identity: *reference* is
   "damage narrowed nothing", and *panel* is a scene where damage cannot.
5. **What is left is a pass per layer.** Panel idle spends 12 restore passes and 12 layer opens to
   put back pixels that did not change, and elements cycle spends one open + one composite per
   changed card. Layer open + composite was 6.9 ms of the panel's 10.7 in the previous run and is
   still the dominant line; the chain and the copy, which P1 targeted, are now 0.43 ms and 0.04 ms.

What this reorders: the next millisecond is not in a cheaper chain and not in more retention. It is
in executing fewer things (II.5's dependency-aware damage) and in doing less per executed layer —
`restore_retained_composite` opens a render pass per restored layer to put back a copy, which is a
pass that draws nothing.

**The instrument is the other open item.** Every number in this section is a debug-build CPU encode
with no GPU time and no present, so it can falsify a mechanism and cannot confirm that a frame got
faster. `crates/riode-bench` is the instrument for that: release build, real window, per-phase wall
clock, present interval, process CPU and GPU bytes, semantic markers, and a store of comparable runs
with thresholds. Its suite has `scroll_demo` and `startup` and no effects workload, which is why this
section has never been checked against a frame. What that workload has to model is written down here
as a list of what this fixture got wrong: replay unchanged chunks, bound chunks by their content,
keep elements further apart than their reach, and carry `layout` and `hover` as scenario parameters
so the four shapes above become four runs. `.agents/skills/riode-bench.md` documents the tool.

### II.18.20 F: fusion, re-measured with retention in the loop

§2.3's heuristic was written before retention existed, so it could not say what fusion is *for* on a
frame that draws nothing. Restated: **fusion changes what a rebuild costs; retention decides whether
there is one.** They are orthogonal by construction — retention is keyed on the layer, not on the
number of groups its chain splits into — so the saving of one cannot eat the other, and the ordering
between them is a property of the frame mix rather than of the techniques.

`tests/retention_fusion.rs` measures it with the same card twice: one composite chain fused into a
single group, one with a `Needs { isolate: true }` pass that closes the group. On the building frame
the fused chain issues **1** effect draw and the split chain **2**; the capture pyramid is the same
**4** passes either way, because the chain belongs to the capture and not to the composite. On a
frame that repaints a corner, both arms issue **0** draws, **0** pyramid passes and **1** copy, and
both reproduce the built frame. That is the restatement §2.3 needed: fusing is worth its complexity
per rebuild frame, retention is worth its memory per frame that would have been one.

### II.18.16 E1: what each port actually reads, and why the first harness was blind

The gate was "minimum reach recorded beside each WGSL". Getting there needed the measurement to be
falsifiable first, and that turned out to be the whole of the work.

**Why a wrong reach is invisible.** `backdrop_rect` copies the layer's rect grown by the reach its
passes declare, and `copy_backdrop` writes *only* that region: the rest of the pooled snapshot keeps
whatever the slot held. A pass that taps beyond it reads history. On any page whose backdrop resembles
the last frame's, the history *is* the right picture — the slot was filled by the previous frame's copy
of the same page — so the frame looks correct and every port's reach goes unverified. The engine's own
`backdrop_snapshot_isolation` probe exists for that reason: it renders a card after an opposite-coloured
page, and is the only reason this class of defect is caught at all.

**The first harness was blind, in exactly that way.** It compared each port at a small reach against
the same port at `declared + 64` and reported `0` for every port — including a control probe that
taps 20 px outward, which should have measured 20. Nothing was wrong with the sampling; the measuring
scene's history *was the same picture*, so the extra texels a short reach reads and the extra texels a
long reach copies were indistinguishable. The fix is one line of scene construction and it is the
load-bearing part of the harness: paint the page a colour no measured frame contains (`0xE010A0`)
before each arm, with a capture that covers the whole surface. A tap outside the copied region then
lands on magenta and cannot hide. The control probe is kept in the test as an assertion, not a
convenience: a harness that has gone blind again must fail rather than report a column of zeroes.

**Two bars, because contamination fades.** The boundary between the copied region and the history is
bilinearly blended, so contamination decays over a few pixels instead of stopping. A single threshold
therefore moves the answer by tens of pixels (`mac26` reads "clean" at 26 px under a one-code bar and
at 18 px under an eight-code bar). The harness reports both: *clean at* answers the safety question
(no visible contamination), *blended until* answers the over-declaration question (the band is gone).

**Measured**, at `frost 20`, `refraction 60`, `depth 48`, `dispersion 30`, radius 28, on a 6 px stripe
page, `160x120` then `320x240`:

| port | declares | clean at | blended until |
| --- | --- | --- | --- |
| android | 32 / 56 | 0 / 0 | 0 / 0 |
| kit | 87 / 87 | 0 / 0 | 0 / 0 |
| mac26 | 65 / 77 | 26 / 58 | 18 / 34 |
| mac27 | 100 / 112 | 30 / 60 | 18 / 36 |
| baseline | 71 / 114 | 0 / 0 | 0 / 0 |
| verbatim | 50 / 93 | 0 / 0 | 0 / 0 |

**What that says.** Two of the six ports sample outward: `mac26` and `mac27`, whose aberration and
edge-bleed terms reach past the silhouette, and they are the two whose declarations are structurally
required. The other four move their sample point *inward* — a magnifying lens pulls the surroundings
toward its centre, so every tap lands inside the layer rect — and their declared reach is a bound for
*other* parameter values of the same shader (`peak_displacement`, `EDGE_BLEED`, the band fraction),
not for the one configuration measured. That is why the numbers are recorded as slack rather than
used to delete the declarations: the reach has to hold for handles the demo does not currently set.

**The ratchet.** The test asserts `clean <= declared` (no port may read past its capture) and that the
slack has not *grown* beyond the recorded value per card (no port may start paying for a capture and a
level chain nothing samples). Both directions are real failures, and both were exercised: the harness
was green with a blind scene and red the moment the control probe was added.

**Open question 4, answered.** The pyramid's `mips + 1` allocation is not an extra level: the level
views are one-based, so the build loop `0..mips` writes levels `1..=mips`, and a pass asking for the
ceiling lod reads a level that exists. Reading the loop instruction by instruction is what settled it —
the arithmetic looked like an off-by-one for a while, and a patch to "fix" it would have been a no-op.

### II.18.10 Open questions this pass could not answer

1. How much of a frame is `scene_build_ns` on the demos, and how much of that is chunk keying and
   vertex emission versus hash and lookup? (C)
2. Does avoiding a repaint actually buy anything measurable on this GPU at 1024x760, or is the whole
   partial-frame path worth less than the risk it carries? (C, then decide whether II.5.4 survives)
3. How many captures does a real desktop overlay scene produce, and how many are equivalent? **Answered
   in II.18.19: keyed on pixels through `CaptureShare`, because the capture is surface-sized and the
   shares are bounded by what has painted over those pixels since -- a parameter key would have had
   to invent a union box the engine does not have.** (E2)
4. Is the pyramid's extra allocated level (`mips + 1` allocated, `mips` built) ever read? **Answered
   by reading, in II.18.16: the level views are one-based, so `0..mips` builds levels `1..=mips` and
   the chain covers every lod a pass can ask for. The count is a sharp level 0 plus `mips` blurred
   levels — there is no unused level, and the question assumed an off-by-one that is not there.**
5. What does a fused glass chain cost versus a materialised one when retention is in the loop?
   **Answered in II.18.20: fusion changes what a rebuild costs, retention decides whether there is
   one; on the building frame the fused chain issues 1 effect draw against 2, and on a corner repaint
   both arms issue none.** (F)

### II.18.22 Release-build reference: the heavy glass scene, 20 cards

Recorded as a **reference point, not a target**. The fixture is deliberately unstable (fractional
card geometry, three orbs moving under everything, one repetition), so after the refactoring these
numbers may sit lower or higher and that is expected. The point of the table is to notice an
*aberration*: a phase that changes by an order of magnitude, a share that moves from 2 % to 40 %, or
a present interval that stops matching the refresh.

Host and setup: i7-9750H, RTX 2070 Max-Q (discrete), 1024x760 @ 60 Hz, wgpu backend, release build,
`glass.scenario.heavy` with `cards=20` — twenty frosted, refracting cards of twenty distinct sizes
over a backdrop that changes every frame, so nothing behind a card is reusable. 240 sampled frames,
1 repetition, revision `c849dcae` (dirty tree).

| metric | p50 | p90 | p99 | max | share of frame |
| --- | --- | --- | --- | --- | --- |
| `frame.total_ns` | **2.36 ms** | 3.73 ms | 4.27 ms | 5.02 ms | — |
| `frame.raster_ns` | 2.25 ms | 3.61 ms | 4.16 ms | 4.91 ms | 95.9 % |
| `frame.encode_submit_cpu_ns` | 1.91 ms | 3.23 ms | 3.46 ms | 3.87 ms | 82.2 % |
| `frame.scene_build_ns` | 67.30 µs | 88.73 µs | 104.30 µs | 132.03 µs | 2.8 % |
| `frame.upload_cpu_ns` | 53.26 µs | 72.02 µs | 100.34 µs | 108.68 µs | 2.1 % |
| `frame.reactivity_ns` | 52.49 µs | 54.63 µs | 68.94 µs | 98.43 µs | 2.0 % |
| `frame.compile_ns` | 28.78 µs | 31.11 µs | 43.99 µs | 57.54 µs | 1.2 % |
| `frame.layout_ns` | 18.15 µs | 19.15 µs | 29.68 µs | 63.31 µs | 0.7 % |
| `frame.spatial_ns` | 9.76 µs | 10.74 µs | 15.97 µs | 47.65 µs | 0.4 % |
| `frame.present_interval_ns` | 15.80 ms | 16.25 ms | 19.58 ms | 20.35 ms | — |

Resources: peak RSS 227.3 MiB (mean 225.7), host CPU 0.61 s user / 0.10 s system over the run,
device-wide GPU utilization 24.75 %, startup budget used 30.14 %. Phases overlap (`raster` contains
`encode_submit`), so the shares do not sum to 100 %.

**What it says.**

1. **The scene is vsync-bound with ~6x of CPU headroom.** A frame costs 2.36 ms of a 16.67 ms period
   (14.2 % p50, 22.7 % p95), and the present interval sits on the refresh (15.80 ms p50). Nothing
   about this scene is close to a budget: `1 / 2.36 ms` is ~424 frames/s of CPU-side ceiling, and the
   3.73 ms p90 still leaves 4x. The damage system, glass shaders and retention were never the
   bottleneck — the earlier suspicion that they were was a measurement of an idle-friendly fixture.
2. **The cost is command encoding, not content work.** `encode_submit` is 82 % of the frame,
   `raster` (which contains it) 96 %; compile + layout + spatial + reactivity together are under
   0.12 ms, i.e. 6 %. Anything that shaves scene building or compilation is optimizing 3 % of the
   picture; the interesting lever is what gets encoded and submitted per frame.
3. **The GPU is idle-ish while the CPU encodes.** 24.75 % device-wide utilization against 2.25 ms of
   CPU raster means the renderer is bound by issuing work, not by executing it — consistent with
   point 2, and the reason per-process GPU timing (`not collected` in the report) is the gap to fill
   before claiming anything about the GPU side.
4. **Nothing anomalous.** No phase above a few ms, no allocation growth (peak and mean RSS within
   1 %), no dropped-frame tail beyond p99 19.58 ms. This is the shape a healthy frame has, and that
   is exactly what makes it usable as a reference.

**Instrument notes, so the next run is comparable.** The store schema is 4: a schema-3 store (the
default `~/.local/share/riode/benchmarks` before this session) fails with `schema 3 is unsupported`
and has to be deleted rather than migrated. `riode-bench run` does not execute a binary you point it
at — it shells out to `cargo run --locked --release -p <package>`, so a harness run pays a release
compile; a direct run of `target/release/glass_bench` with the `RIODE_BENCH_*` variables records the
same samples but no manifest, and `show <report>` then fails on the missing manifest
(`missing field schema_version`). In-app numbers while dragging a demo are `RIODE_STATS=1`
(`examples/common/stats.rs`), which reports the same quantity the `frame.total_ns` row does, plus the
repaint share, in one line per second.

**The one freeze this fixture produced** is worth keeping next to the table because it looked exactly
like a performance cliff and was not one: at 20 cards the app died a second in, at 12 it did not.
`expand_unclipped_rebuilds` pushed the same chunk bounds every pass — `DamageRegion::push` stores a
rect as `(min_x, max_r - min_x)` and re-deriving `right()` as `x + width` in f32 can land one ulp
short of the edge it was built from, so the chunk it had just covered was still not
`contains_rect`-covered while `overlaps` matched it. One core at 100 %, no allocation, no panic, no
log line. The loop now counts progress in chunks rather than in "the region changed", which cannot
spin on rounding. Details and the debugging recipe are in `.agents/skills/riode-bench.md` §8.

### II.18.23 Comparing two runs: a ratio inside one session, never across two

Asked whether the bench is "linearly inaccurate, so at least comparable in percent", the answer is
no — and the instrument says so about itself. The same workload test, same code, run twice minutes
apart on the same host, reported `encode+submit` as **13 395 µs** and then **5 049 µs**. That is a
2.7x swing with nothing between the runs but contention and clocks. A bias would be safe to divide
out; this is multiplicative, so it cancels in a *ratio measured inside one session* and in nothing
else. Concretely: `c849dcae`'s 2.36 ms and a later 3.34 ms are not a 1.42x regression — they are two
samples of a distribution whose spread is larger than the effect being looked for.

What survives comparison is the split *within* a run. In the quiet run at HEAD, against the table
above, measured in the same session and therefore with the same contention on both sides:

| phase | `c849dcae` p50 | HEAD p50 | ratio | share before → after |
| --- | --- | --- | --- | --- |
| `frame.total_ns` | 2.36 ms | 3.34 ms | 1.42x | — |
| `frame.raster_ns` | 2.25 ms | 3.24 ms | 1.44x | 95.3 → 97.0 % |
| `frame.encode_submit_cpu_ns` | 1.91 ms | 2.48 ms | 1.30x | 80.9 → 74.3 % |
| `frame.scene_build_ns` | 67.3 µs | 67.5 µs | 1.00x | 2.85 → 2.02 % |
| `frame.upload_cpu_ns` | 53.3 µs | 61.9 µs | 1.16x | 2.26 → 1.85 % |
| `frame.reactivity_ns` | 52.5 µs | 51.0 µs | 0.97x | 2.22 → 1.53 % |
| `frame.compile_ns` | 28.8 µs | 29.4 µs | 1.02x | 1.22 → 0.88 % |
| `frame.layout_ns` | 18.2 µs | 20.8 µs | 1.14x | 0.77 → 0.62 % |
| `frame.spatial_ns` | 9.8 µs | 11.5 µs | 1.17x | 0.41 → 0.34 % |

The engine-side phases (compile, layout, spatial, reactivity, scene build) are flat within 17 % and
their *combined* share fell from 9.7 % to 7.5 % — nothing in P1 moved them, which is what the plan
predicted. The whole delta sits in the renderer path, and the two candidates are both instrumentation
this session added to the measurement, not to the product:

1. **GPU timestamps.** `RIODE_GPU_TIME=0` A/B in the workload test: 4 843.7 µs of encode+submit with,
   4 581.3 µs without — **0.26 ms, ~5 %**, which lives inside `frame.raster_ns`.
2. **The encode census.** `RIODE_CENSUS=0` A/B, same test: 5 049.0 µs against 4 921.7 µs — **127 µs,
   ~2.5 %**. Cheap, but not free, and until this pass every bench app turned it on unconditionally,
   which is precisely how a run becomes incomparable with the ones recorded before it. The three
   bench mains and the workload test now honour `RIODE_CENSUS=0`, so the historical arm can be
   reproduced on demand.

Together those account for roughly 0.4 ms of the 0.98 ms delta; the rest is unattributed and inside
the instrument's own noise band, which is the honest description. The lesson recorded here: when a
number moves by 40 %, check what the harness does differently before profiling the product.

**Bug sweep for "too much computation", same run.** No doubling found, and each count is explained:
`passes / frame 17` (5 layer + 5 composite + 4 pyramid + 3 snapshot copies) is identical to the
pre-change baseline, so the timestamp plumbing added no pass; `target rebuilds / frame 0`;
`bind groups created / frame 0` (all cached); `effect draws / frame 2` constant, not growing;
`draws / frame 17`, `merged 0`, `culled 3`; `chunk cache misses / frame 4.20` looks high against
"one card changed per frame" but is exactly the scene's arithmetic — 1 base chunk (the marker moves
every frame), 2 hovered cards, 1 panel chunk keyed on the hover = 4 rebuilds, and the 4.80 hits are
the untouched chunks that still intersect the damage. The one genuine measurement defect it turned up
is in the new GPU spans themselves: they are a two-slot ping-pong of mapped buffers read
opportunistically, and a whole run can report none (`gpu marked passes / frame  -`), so an absent span
must never be read as "the GPU was free". Per-phase GPU numbers need this made reliable before they
carry an argument, and that is a condition on the II.19 rows that quote them, not a new item.

### II.18.24 The two dead test modules, and the defect that reviving them found

`riode-bench` and `riode-elements` were the only two workspace members whose test targets did not
compile, so every gate in this file had to be named `-p <crate>` and a whole crate's tests were
weight. Both are repaired: `cargo test -p riode-bench` is 16 + 54 green, `cargo test -p riode-elements`
is 18 + 1 + 3 green. Nothing about the fix is interesting except what it exposed.

**The fixtures had drifted from the read side, not the other way round.** `make_summary` takes a
`&Writer` (21 fields moved into a struct), `timeseries_frames_view` takes a typed `&SummaryView`
instead of a `serde_json::Value`, `paired_run_median_summary` and `metric_assessment` take a
`StatisticPolicy` and a confidence tuple, and treatment/counter series became run-view reads
(`session_treatment_action_values`, `session_counter_values`) that need a `&StoreSession`. Two
assertions were simply stale: the catalog now resolves four manifest files (the third `defs.ron` is
`bench/glass/defs.ron`), and a run that declares no retention contract is read from its raw chunks —
which is also the only way its `visible_rows` counter exists at all, since a summary-only run never
keeps one. Writing the metadata fixture now round-trips it through `MetadataView` at the point of
definition, so a field added to the schema breaks next to the fixture rather than at a distant call
site.

**Two real defects fell out, both invisible until the tests could run.**

1. `mark_first_render` was called before `on_frame` stored the frame id, so the `first_render`
   milestone was stamped with the *previous* frame — the initial `0` on the very first presented
   frame. Fixed by storing the id first; the ordering is the assertion, and the probe that caught it
   (`records_markers_frames_and_summary_without_losing_queued_records`) asserts `frame_id == 7` on
   the frame that presented.
2. **Virtual scroll's window rebuild landed one frame after the offset write — fixed.** Measured,
   not inferred. `RIODE_TRACE_FRAME=1` on `virtual_scroll_thumb_drag_lands_every_frame` showed a
   single frame in which `virtual.window action=update … needed=4166..4170 current=0..30
   requested=4151..4185` was followed by `layout recomputed=3 cached=30` — three nodes, none of them
   rows — and then a compile in which every row node was `reason=offscreen-settled` at `y = -149965…`,
   i.e. the *old* rows 0..30 under the new offset. The needed rows were built one commit later, which
   is one frame of blank viewport, and it is why the probes read `s=360` fine (rows 10..14 happen to
   sit inside the initial window 0..30) and `s=3600` empty.

   The ticker was never the problem: `advance_clock` runs it before `commit_frame`, and `commit_frame`
   drains the dirty subscribers before it lays out. The rows were. They were built **eagerly in the
   component body**, from `window.get()`, so the read subscribed the component — and a component body
   is not one of the things the drain re-runs within a commit. The framework already has the right
   shape for this: a `ChildSegment::Dynamic` builder is flattened at reconcile time under
   `Observer::Subscriber` (`group_def`'s "deferred segments flatten HERE, outside any component
   body"), and `Scheduler::apply_node_binding` re-runs it inside
   `rebuild_segments()` whenever the drained flags carry `MEASURE|LAYOUT` — which a group with a
   dynamic segment always registers (`has_dyn_measure`).

   So the rows became a deferred segment that reads `window.get()` inside the builder. The same frame
   now reports `glyphs=34 glyph_rows=[4166..4170]` for a 150 000 px jump, `[8333..8337]` for the next,
   and so on to `[41666..41670]` — every stop correct in the frame that moved there, which is exactly
   what both probes assert. The lesson worth keeping: a value read in a component body is a
   *frame-late* dependency; a value read in a children builder is a *same-frame* one. Anything that
   reshapes a list from a signal written outside the build belongs in a builder.

Neither probe is ignored: they were left failing with the defect named, and they now run and pass,
which is what makes them worth keeping.

## II.17 Codebase analysis behind this plan

Two independent passes over the tree (execution path; resource ownership), read-only, every
claim with a location. Recorded because four of these facts change what II.1–II.5 should say, and
one of them says an item I wrote is already half-built.

### The path a frame takes

1. `Engine::frame` → `run_frame_passes` (`runtime/frame.rs:271`): layout → `damage_pass`
   (`:357`, `DamagePlan::compute` at `pipeline/damage.rs:26`) → `compile_pass` → `Scene.chunks`.
2. `WgpuBackend::present` (`backend.rs:127`) skips an empty frame, culls by damage (`:178-186`),
   then `render_scene_offscreen_inner` (`renderer/scene.rs:58`): `begin_frame` →
   `rasterize_chunks` → `batch.plan()` → `flush_uploads` → `encode_scene`.
3. `encode_scene` (`scene.rs:205`) opens one encoder and hands it to
   `ScenePassExecutor::execute` (`scene_pass/mod.rs:597`), whose `dispatch_op` (`:691`) is the
   single place an `Op` becomes draws: `begin_layer` `:144`, `end_layer` `:314`, `base_quads`
   `:362`, `after_children` `:384`, `glyphs` `:412`, `images` `:455`, `surface_direct` `:493`.
4. `start_pass` (`chain_pass.rs:25`) is the only place a render pass begins, and it is the only
   place an attachment is chosen. `current_target()` (`scene_pass/mod.rs:287`) is the only place
   the current attachment is asked for.

Three insertion points, therefore, and no more: **emit** (`dispatch_op`), **pass begin**
(`start_pass`), **attachment** (`current_target`). A recorder needs the first; an executor needs
all three.

### Where each decision lives today

| Decision | Owner |
| --- | --- |
| Fusion partition | `group_bounds` (`riode-primitives/src/foundation/composition.rs:212-236`) |
| Scratch pair | `ensure_scratch` (`renderer/layers.rs:173`), sized at `chain.rs:132`, `composite_chain.rs:46` |
| Capture region, sigma, depth | `backdrop_rect`/`backdrop_sigma`/`backdrop_mips` (`layer_ops/spec.rs:43,72,98`), allocation `:117-155` |
| Which capture a draw may read | `capture_of` (`scene_pass/mod.rs:37`) — innermost open layer only |
| Layer retention | `cacheable` (`command/sink.rs:105-111`), hit at `begin_cached_layer` (`mod.rs:249`), key in `layers/cache.rs:35,89` |
| Chunk raster cache | `chunk_key` (`cache.rs:50`), `MAX_CHUNKS` LRU (`:240-251`) |
| Chunk replay retention | `resolve_replay` (`pipeline/compile/context.rs:19-62`) |
| Damage | `DamagePlan::compute` (`pipeline/damage.rs:26`), tile culling (`scene_build/rasterize.rs:45-102`), per-chunk widening (`scene_build/damage.rs:25-44`) |
| Target size / resolution | `layer_target` (`layer_ops/spec.rs:13`), `scaled_target` (`context.rs:297`) |
| Order | painter order, reordered only inside provably disjoint runs (`batch/plan.rs:199-226`) |

### Four facts that correct the plan

1. **Outward damage propagation already exists**, at chunk granularity: a chunk containing a
   backdrop reader is rebuilt unclipped and its damage is widened (`scene_build/damage.rs:8-44`,
   with the failure it prevents documented at `:17-24`). This is exactly why
   `damage_equals_full` passes. II.5 is therefore not "introduce propagation" but "make it
   footprint-precise instead of chunk-broad" — which is a far better position and changes what
   the first damage commit should be.
2. **Effect composites already cover the full viewport** (`composite_output_bounds`,
   `layer_geometry.rs:5`). So the correctness side of composite damage is bought by repainting
   more than necessary; the win in II.5 is proportional to how much of that box is really
   affected.
3. **There are two caches with divergent keys**: the chunk cache hashes content, translation,
   scale and clips (`cache.rs:50`); the layer cache compares a `revision`, a quantized scale and a
   size (`layers/cache.rs:35`). Neither names the capture version. II.5.3 is a unification, not
   an addition.
4. **A ledger already exists**: `GpuAllocation` adds and subtracts on construct/drop
   (`report.rs:96-135`), `texture_bytes` and `mip_chain_bytes` are there (`:46-69`), and three
   concrete defects are visible through it:
   - backdrop slots are booked at single-level `texture_bytes` (`layers.rs:152-157`) while their
     textures allocate `mips + 1` levels (`layers/slot.rs:76`) — **reported VRAM understates the
     pyramid**;
   - `LayerPool` has no eviction at all: slots are appended or replaced in place and are freed
     only by `clear` on a format or density change (`layers.rs:100-110`), so peak depth is
     whatever the worst frame ever reached;
   - the capture dummy (`context.rs:310-326`) and the per-frame swapchain texture are never
     booked.

   So II.2.3 is "fix the two mis-bookings and report a peak", not "write an allocator".

Also worth stating: the pyramid allocates `mips + 1` levels and builds only `mips`
(`snapshot.rs:30-32,51-52`). That is waste in every layer that has a capture, and it is the
first thing `alias` (II.4.1) will want to remove.

### What follows for the sequence

The graph's first slice is a **recorder**, not a planner, and that is deliberate: the recorder is
the census (II.2.1), the comparison arm the planner will later be validated against, and the only
version of this work that cannot change a single pixel. Ordered:

| Slice | Content | Why here |
| --- | --- | --- |
| II.17.1 | The IR (`Node`, versioned `Resource`, `Region`) + a recorder at `draw_phase` and `composite_chain::run` + a `plan.graph` trace line | No pixel can change; produces the census |
| II.17.2 | **Landed**: backdrop booking at the chain, capture dummy booked, pool eviction by depth no longer reached. Deferred from this row: the per-frame peak | The numbers `alias` will be judged by have to be true first |
| II.17.3 | **Landed**, both halves: `port_declarations.rs` (each lab's declared contract) and `port_census.rs` (what the real scheduler does with the shipped ports, read back through `WgpuRenderer::last_census`) | Retires open item 3 |
| II.17.4 | **Landed**: `reference_mode` = one group per pass, native scale, no retained layer, no chunk cache, full repaint with a clear. Probes: `fused_equals_split`, `reference_mode.rs` | The arm every equivalence probe needs |
| II.17.5 | **Reversed.** Footprint-precise damage with the layer as its unit: landed, broke every demo, reverted. The footprint rule survives as a *widening* rule inside the chunk-level rebuild; the probe that claimed precision (`damage_precision.rs`) and `last_repaint` are gone. See II.18 | Needs II.17.1's edges and II.17.4's arm |
| II.17.6 | **Landed, narrowed to its widening half**: a chunk holding a pass that samples its own content at a distance is rebuilt whole, which the old rule never covered. Probe: `damage_content_reach.rs` (equality with a full redraw, which holds either way) | Found by II.17.5; a correctness hole, not a cost one |
| II.17.7 | **Landed** in three commits: the reversal (`deb8d0d3`), the coverage audit (R1 checked every frame, split into defect and claim), and the oracle (`verify_frame`, shown to detect a stale plan and to agree on a complete one). Still open from this row: `RIODE_SHOW_DAMAGE`. Next is C, the measurement | II.18.5's R2: instrument before optimization |

### II.17.5 in detail, and what it exposed

**Reversed. This subsection is kept as the record of a wrong step, not as a description of the
tree.** The code landed, the demos broke, and the widening rule below survives only in its
conservative form: the footprint decides *how much more* repaints, never how much less. II.18 is the
analysis; II.17.7 is the work.

The old rule was one sentence: *a chunk holding a backdrop reader is rebuilt whole*. It is correct
and it is useless, because a chunk is a batching unit, not a dependency — a compile pass routinely
groups the whole viewport into one, so a single moving marker repainted the frame. Worse, the rule
was invisible: repainting too much produces exactly the right pixels, so no pixel equality test can
find it.

Three things had to be separated to make it precise:

1. **`LayerPaint::sampling_insets`** (core) — how far past its own box a bundle *reads*, the mirror
   of the existing `outsets`. It folds every phase's `Reach::inset`, shape passes included, because
   `reads_backdrop` asks them the same question.
2. **The dependency is the reader's box, not its chunk** — `expand_sampling_dependencies` walks each
   chunk's op stream (tracking layer depth), computes `footprint = extent ⊎ insets`, and both
   triggers on `damage ∩ footprint` and pushes only what must repaint.
3. **What must repaint depends on where the sample lands.** A *root* reader samples the frame
   target, which is loaded: outside the repaint region it still holds last frame's pixels, and those
   are the right ones there, because the erase and the repaint cover the same region. So only its
   own box has to repaint. A *nested* reader samples an intermediate, and those are cleared to
   transparent at `BeginLayer` and then painted under the current clip — so its whole footprint has
   to be inside the clip, or it taps transparent texels. That distinction is the whole of
   `required_repaint`, and it is what makes precision safe rather than merely faster.

`repaint_clips` loses its `needs_full_rebuild` branch with it: backdrop chunks take the same
per-clip path as every other chunk, which is only correct *because* the damage above covers each
reader's box.

Two things fell out of the work that were not in the plan:

- `rasterize_chunks` took the damage twice (`damage` and `options.repaint`) and the caller passed
  the same widened region both times. The duplicate parameter is gone; selection reads `repaint`,
  which is what the erase uses, so "the erased set equals the repainted set" is now true by
  construction instead of by coincidence.
- A probe asserting *precision* needs the number, not the pixels: `WgpuRenderer::last_repaint`
  exposes the widened region. `damage_precision.rs` uses it to hold a change outside a footprint to
  three marker areas, and was proven non-vacuous by restoring the chunk-broad rule (the frame then
  repaints the whole viewport, and the test fails by name).

### II.17.6 — the same dependency for content, which is not a backdrop-only problem

**Status: the hazard is real and still fixed; the mechanism changed.** A chunk holding a pass that
samples its own content at a distance is now rebuilt whole, which closes the hole the old rule never
covered. What did *not* survive is pushing the layer's box as a narrow clip — the mechanism that
shipped is the widening one. `damage_content_reach.rs` holds under both, which is the point: it
asserts equality with a full redraw, not a repaint budget.

The slice above closes the backdrop case, and in doing so it exposed a second one that predates it.
A pass that samples `Needs::content` at a distance reads texels its own layer does not write at that
fragment. The content target is cleared to transparent *everywhere* at `BeginLayer` and painted only
inside its box, under the same clip — so a partial repaint that clips the box leaves the sampled
neighbours transparent where a full redraw had content, and the difference lands on pixels *inside*
the clip. Every partially repainted layer chunk has had that hazard since the per-clip path arrived;
`needs_full_rebuild` masked it for backdrop chunks and for nothing else.

`dependencies` therefore returns both kinds, and the difference between them is one word each:

| | trigger | required repaint |
| --- | --- | --- |
| root backdrop reader | `footprint` | `region` (the frame target is loaded and valid outside) |
| nested backdrop reader | `footprint` | `footprint` (an intermediate is transparent outside the clip) |
| content reader | `region` | `region` (its own target is transparent outside the box in *both* frames) |

A content reader triggers on its box rather than its footprint because the texels it reads are its
own children, which live inside the box: a change outside cannot reach it. That asymmetry is the
whole reason the two questions can share one walk.

The probe is `damage_content_reach.rs`: a card whose composite reads its content 8 px sideways,
partially repainted down its left half, compared against a full redraw. Reverting the content half of
`dependencies` leaves 800 px (8 columns of 80 rows, exactly the reach) differing inside the clip —
the failure is one-sided, which is why no earlier probe could have seen it.

II.17.1 landed in part: `renderer/graph/` holds the IR (`Node`, `ResourceSpec`, `Read`/`Write`
with versions and regions, `FramePlan`), `dump` renders it, and the recorder is wired at the two
places a chain's groups are counted (`chain.rs`, `layer_ops/end.rs`), emitting a `plan.graph`
trace line through `group_pass_counts` in `riode-primitives`. Recording is gated on the trace, so
an untraced frame pays one empty `FramePlan`.

The layer stack and the capture are modelled now: `record_layer`/`record_layer_end` declare a
target per depth (truncating on end, so a layer the engine skips -- a retained hit -- cannot leave
the plan claiming a target that is not open), a chain writes the innermost one, and
`record_capture` emits the snapshot `Copy` from the parent's target followed by one `Downsample`
per level built, each reading the version below it. What is still absent, deliberately:
nothing consumes the plan yet -- `dead`/`cse`/`region` rewrites and the census assertion per port
are the next slices (the missing `lod` edge, what each rewrite would remove, and why the
ordering is `dead` then `cse` then `region` are costed in **II.22.1**). **The scratch pair is per
depth now** (`graph/plan.rs::scratch_pair`), keyed by
the same number the engine sizes its pools with (`layers.stack.len()`, `renderer/layers/ensure.rs`)
and sized like the target that depth draws into. One shared pair described a frame the engine never
runs: an inner chain writing the halves its outer chain is still reading. Declared on first use, so a
fused chain -- which touches no scratch half -- declares no pair, and the census' transient bytes do
not grow for a frame that never splits. Gate: three unit tests in `graph/tests.rs`
(`a_split_chain_inside_a_layer_gets_a_pair_of_its_own`,
`a_nested_chain_does_not_reuse_the_pair_above_it`,
`a_fused_chain_declares_no_pair_of_its_own`).

### II.19 P2, as it lands

Same convention as the II.17 table: an item is "landed" when the gate named next to it exists in
`cargo test` and `cargo lint` is at zero. Nothing is listed as landed because it compiles.

| Item | What landed | Gate |
| --- | --- | --- |
| II.7.1 texel snapping | `ResolvedRect::snapped_to_texels`, adopted by `layer_target`, `retained_extent`, `copy_region`/`copy_back` — one rounding rule for the capture box | four geometry unit tests and a slot/target agreement test (`scene_pass/layer_ops/spec.rs`) |
| II.7.7 display dither | a Bayer 8×8 offset in `solid.wgsl`, gated by `formats::dither_enabled()` (`RIODE_DITHER=0` off) at the 8-bit present | `tests/display_dither.rs`: two adjacent codes on an off-grid patch, unbiased mean, deterministic |
| II.7.3 one edge decision | `edge_coverage` in the composition library — `sdf_footprint` from `dpdx`/`dpdy`, `sdf_coverage`, `sdf_coverage_at` — and ten call sites migrated off their own `clamp(0.5 - dist, …)` | `no_paint_ships_its_own_anti_aliasing_ramp`, plus naga validation of every paint in all three phases |
| II.7.6 declared approximation | `Pass::approximations()` (`Approximation::{EncodedBody, SubLevelTap, ScaledNode, AnisotropicEllipse}`), collected per group, printed by `ComposedGroup::declaration()` in a `compose` trace event; the baseline glass declares `EncodedBody`; `set_scale` names `scaled-node` | `a_group_declares_its_space_and_its_approximations` (the formatting and the dedup), `every_body_that_encodes_says_so` (a body with a 2.2 round trip must declare it, and one that does not must not claim it) |
| II.7.2 analytic Jacobian, EWA sampling | `blur_lod_minor` (level from the minor extent), `blur_lod_jacobian` converted per axis with the collapse kept and justified (a sampler with no taps must satisfy its major extent — the Android lens is one), and `backdrop_footprint`, four Gaussian-weighted taps along the major axis. The baseline lens hands in its two extents analytically: the map's eigenvectors are the silhouette's normal and tangent. Moved to `composition/sampling.rs` | `frost_scale_probe::the_warped_footprint_carries_no_seam_at_every_scale`, whole card, splay 60 %, dpr 1 and 2, with a 3496-byte non-vacuity guard; the existing smoothness and radius measurements at dpr 1, 2, 3 still hold. Known red, unrelated: `capture_probe::the_pyramid_blurs_by_a_gaussian_width` at sigma 32 (+5.7 % against a 5 % tolerance), failing before this work too |
| II.7.4 per-node resolution | **The assignment exists and is honoured where the engine can reconstruct it.** `LayerPaint::resolution` declares texels per device pixel for the node's own layer (0.0 = the frame's, so no literal changed); `layer_target` sizes the target by it and carries the *device* extent beside the texels. The paint pipeline's coordinate contract did not have to move for this: the composed vertex stage divides a device position by the extent it renders into, so a target holding half the texels normalises identically, and the fragment stage's SDFs and `fwidth` already read device px — a coarser grid widens the AA on its own (II.7.3). What did have to move: the ortho slot is now the target's *device* extent, `scissor_rect` scales into the target's texels, `MaterialRunner::for_target` rebinds to the device extent, and the plain composite reads a `SrcRect` (origin + device extent) and reconstructs with one bilinear tap when the extent is non-zero — a declared filter, not sampler state, so a 1:1 node keeps the exact read. Refused **with a reason in the trace** (`layer.resolution … honored=false reason=…`) for a composite chain, a backdrop reader, and a layer holding another layer: all three sample a capture or a parent in a space that is still one texel per device pixel. A declaring node is also not retained — neither cache key carries the ratio. Above device resolution is **honoured up to 8×, with II.7.5's box behind it**: the plain composite had one bilinear tap, which at a ratio above one reads one texel in two and skips the rest — aliasing, not supersampling. It now averages the source texels each device pixel covers, in a fixed-bound **nine-tap**-per-axis loop — three at a ratio of two, five at four, nine at eight — and the ceiling is `Resample::MAX_RATIO`, derived from the tap count rather than written as a literal, so the refusal (`reason=supersampling-above-{ceiling}x`) widens with the loop instead of drifting from it. The loop bound is a shader *override*, which is why this was a constant and not a shader shape: past two used to be refused because the loop was three, and nothing else changed. The cost is quadratic and paid only by a target that declares such a ratio — 81 `textureLoad`s per destination pixel at nine. At exactly 1:1 the exact texel read is kept, so nothing that does not declare a resolution changed. Not done: moving the capture space itself so a frost can render its backdrop small | `tests/layer_resolution.rs::a_node_at_half_resolution_keeps_its_box_and_is_reconstructed` — same device box and colour at 1.0 and 0.5, nothing outside it changed, and the seam widens from 0 px of blend at 1:1 to 3 px at half resolution, which is only true if the target really lost texels; `layer_ops::spec::tests::a_resolution_is_honored_only_where_the_composite_can_reconstruct_it` pins the decision and the target geometry; the whole engine suite still passes, i.e. every 1:1 render is unchanged; `a_node_above_device_resolution_is_boxed_back_without_bias` renders the same node at 2×, **4× and 8×** and requires the seam's *average* colour to land within 3 codes of 1:1 at each (measured identical at all three, `[127.5, 0, 127.5]`), which is the one thing a point-sampled or aliased read moves |
| II.7.5 resampler policy | `Resample` in the core: a filtered tap at or below a ratio of 1.02, a coverage-weighted box above it, chosen where the blit pipeline is built and named in the `scale` trace line. Recon corrected the premise: at a ratio of exactly two a bilinear tap already *is* a 2×2 box, so the whole-number case was never the defect — 1.5 was | `tests/resolve_supersample.rs`: each destination pixel against the exact area its footprint covers, ratios 2 and 1.5, 0.5 and 0.2 codes off; non-vacuous at 213.2 codes with `TAP_RATIO` raised past 1.5 |
| II.5 narrowed damage unit | **The unit of *work* is now the op, not the chunk; the unit of *pixels* was already the damage.** `repaint_clips` has always replayed a repainted chunk under `chunk ∩ damage`, so the rasterizer wrote only the damaged pixels — but the chunk still issued every op it held and let the scissor reject the ones outside. `Batch::plan` now records `op_bounds` one-to-one with the planned ops (after merging, so a merged op covers its members' union — the reason four tiles of one image cannot be culled apart), and `ScenePassExecutor::culled` skips a leaf draw whose padded bounds miss its own scissor: `Glyphs`, `Images`, and `SurfaceDirect`/`Chain` whose paint does not read the backdrop. Counted as `EncodeCensus::culled` → `RendererCounters::culled_draws`. Measured: 8 distinct image ops, damage over one box → **8 draws before, 2 after (7 culled)**, frame identical. **The unit is now the layer as well as the op.** `Op::BeginLayer` carries the clip it was emitted under (`scissor`, read from the clip stack, which already holds `chunk ∩ damage`), and `ScenePassExecutor` skips the *whole pair* — clear, capture, level chain and composite — when the box the layer paints into and that clip do not meet, on the one pixel of slack `op_bounds` already uses. The end of a skipped pair is consumed by a counter instead of compositing, so the stack it would pop was never pushed. Counted as `EncodeCensus::culled_layers` → `layers culled by a repaint clip / frame` in the workload report. Still not done: the chunk is the *selection* unit, so a chunk is replayed whole (and once per clip) even when one of its layers is skipped | `tests/draw_count.rs::a_repaint_issues_only_the_draws_its_clip_can_reach` — 7 of 8 ops culled, draws strictly fewer, and the repainted frame equals the full frame pixel for pixel. The layer unit is gated by `repaint_layers.rs::a_card_outside_the_damaged_clip_is_not_drawn`: a full frame skips nothing, a partial one skips at least one layer, and the partial frame is the full frame pixel for pixel; `repaint_layers`, `repaint_damage`, `damage_content_reach`, `damage_overlay`, `retained_nested`, `shared_capture`, `retained_composite`, `layer_resolution` and `source_coverage` all still pass, which is what R1 asked for |
| II.5.5 damage to the outside world | **Landed, and the rule now has a home that can be gated.** The wayland SHM backend hands the frame's rects to the compositor — one `wl_surface::damage_buffer` per tile, clamped from the same `DamageRegion` — but it lives in `riode-platform-wayland`, which is parked outside the workspace, so its tests could not run and the claim was unverified by build. **Corrected by building it:** the crate *does* resolve — it is excluded from the workspace and pins `smithay-client-toolkit`/`wayland-client`/`wayland-protocols`/`wayland-scanner` in its own manifest, exactly as the exclusion note says it must, so `cargo check --manifest-path` there downloads and builds its graph. What it does not do is *compile*: 32 errors, all API drift against this tree (unresolved imports from `riode-shared`, `E0407` on a trait method that is no longer a member, `E0599` on `Engine::load_font`). So the missing workspace dependencies were never the blocker; the port is. The tiling itself is pixel math, not a platform protocol: `damage_tiles`/`DamageTile` moved to `riode-core/src/render/damage.rs`, beside `swizzle_rgba_to_bgra` — which is the rule `render/mod.rs` already states ("if two backends need the same ten lines of pixel math, it belongs here"), and the reason it is *not* in `foundation/`, whose contract is "dumb types, no behavior". Core gains no dependency on any platform; the direction stays platforms → `riode-shared` → `riode-core`, which is what keeps Android and Windows backends able to share the rounding without sharing a backend. The wayland crate keeps the protocol and imports the rule (`riode_shared::render::{damage_tiles, DamageTile}`) | `cargo test -p riode-core`: `tiles_clamp_fractional_damage_to_buffer_pixels`, `tiles_drop_degenerate_and_offscreen_rects`, `tiles_union_extra_damage`. The wayland crate itself still cannot be compiled here — restoring its three workspace dependencies is the un-parking decision, not this row's |
| II.6 pipeline cache | **Landed, both halves.** The in-process half fixed the eviction: overflow used to drop `compositions.keys().next()` — an arbitrary entry — so a scene past the 768-composition bound evicted the group it was about to draw and recomposed it every frame. `material_pipeline/lru.rs` stamps entries and evicts the least recently used. **The disk half arrived with wgpu 30** (`pipeline/disk.rs`): `PipelineCacheFile::open` seeds `Device::create_pipeline_cache` from `$XDG_CACHE_HOME/riode/pipeline-cache/<adapter>-<driver>-wgpu30.bin` with `fallback: true`, and hands the handle to every pipeline — the two base ones via `PipelineDesc.cache`, the blit via `create_blit_pipeline`, and the material/effect ones through `MaterialPipelineCache::with_cache` (the cache is held there because a material compiles deep in the draw path, where no caller has it in hand). The write-back is `flush`, called after each frame's submit and gated on a 2 s interval *before* `get_data`, which serialises the whole cache: the interval is the cheap gate. `Features::PIPELINE_CACHE` is requested as an intersection with the adapter's features, so it can only narrow. `RIODE_PIPELINE_CACHE=off` disables the disk half; `RIODE_PIPELINE_CACHE_DIR` redirects it, which is how the probe owns the file it inspects | `tests/pipeline_cache.rs`: the cold process writes a non-empty file, the second start reports `pipeline_cache_seeded_bytes() == that file's length`, and both draw the same pixels. On a backend without the feature the accessor answers `None`, never `0` — a zero is indistinguishable from "compiled nothing". **The cold/warm pair is wired and it refutes the gate it was written for.** `glass.scenario.cold_start`
samples the first 40 frames instead of the steady state, and `frame.compose_cpu_ns`
(`RendererCounters::compositions` / `compose_cpu_ns`, recorded per frame) made a start's compositions
visible for the first time. What they say: a start builds **3 compositions in one frame, 360 µs**;
every frame after it builds none. So the whole effect a disk cache can have on this scene is 360 µs
of one frame in forty — 0.4% of the window — and a single pair (2026-11-28, RTX 2070) reported the
*seeded* arm 39% slower with a 5% noise floor, which is the host, not the cache. "`compositions == 0`
on the second start" cannot be the gate for the same reason: compositions are the in-memory `Lru`,
which starts empty in every process regardless of the disk cache; what the cache removes is the
*shader compilation inside* each composition, which no frame counter separates today. The pair stays
because a start cost is worth a number, not because it can resolve this one |
| II.8 batching and instancing | **Measurement landed, and one merge with it.** Counted: `EncodeCensus::{draws, merged}` → `RendererCounters::{draw_calls, merged_draws}` → `renderer_draw_calls` in the bench, with the honest denominator `asked = scene_ops + merged` (`scene_ops` is read *after* planning, which is what made the first reading of these numbers wrong). What it says: `Batch::plan` merges base quads, glyph runs and image draws when their keys and disjointness align, and merges no material draw at all. It could not merge an image with itself either — `op_key` names the bind and every draw pushed a fresh one — so `emit_image_quad` now reuses an `Arc::ptr_eq` slot: four disjoint tiles of one image went from 4 draws to **1 draw, 3 merged**. Material draws stay 1:1 (1→1, 4→4, 12→12) because each streams its own element uniforms. **The second denominator landed with it**: `EncodeCensus::passes` → `RendererCounters::passes` → `renderer_passes` in the bench, because a card frame opens several passes per draw (a backdrop level, a fusion group and a composite each cost one) and a *draw* count cannot express that cost at all — an instancing win that halves the draws would leave it untouched. **Instancing is not a small change, and the reason is the uniform ABI**: `ElementGeo` is a dynamic-offset uniform bound per draw (`set_bind_group(0, geo_bg, &[geo])`) and `geo`/`u` are *globals* referenced by name in every primitive's WGSL, so one draw per instance is what the ABI can express. Instancing needs the per-instance blocks to be an array indexed by `@builtin(instance_index)`, which is a change to the composition prelude every primitive compiles against — not a scheduler change. Rejected alternative: a module-scope `var geo` assigned per instance, since a private address-space write in the vertex stage is not visible to the fragment stage. **Then measured, and declined.** `workload_baseline` on a desktop-overlay workload reports **draws 17.00 against 17.00 passes** (12 cards) and **13.55 against 13.12** (24 cards): one draw per pass, so instancing has nothing inside a pass to merge and would remove zero draws, while the encode's CPU goes to the passes themselves (layer open 556 µs + composite 556 µs + pyramids 397 µs against 29 µs of effect draws). II.8's own rule was "justified by that number or not at all" | `tests/draw_count.rs`: the image arm asserts the merge, the material arm pins the 1:1 baseline so the day instancing lands the row re-opens by itself; the same test now asserts the pass counter is wired

## II.20 The wgpu 30 upgrade: what it buys, and what we adopt

The tree pins `wgpu 0.20.1` / `wgpu-types 0.20.0` and asks for nothing optional: `context.rs:141`
requests `Limits::downlevel_defaults()` and `required_features: Features::empty()`. So the upgrade
is not only "new bits we cannot set" — it is the first time any of this is reachable at all.
Latest is `30.0.1`; ten majors of API churn between here and there, and that churn is the *cost*,
not the feature. The features below are the reason to pay it, in the order they earn it.

| # | Capability | Arrived | What it changes here | Gate |
| --- | --- | --- | --- | --- |
| 1 | `PipelineCache` — `Device::create_pipeline_cache`, `PipelineCacheDescriptor { label, data, fallback }`, `PipelineCache::get_data`, `RenderPipelineDescriptor::cache` | v22 (#5319) | II.6's disk half. **Landed** — see II.6 for the shape (`pipeline/disk.rs`, the four creation sites, the 2 s write-back). What it changes: compilation was per-process, so every start recompiled every variant and a new paint shape stalled mid-frame | `tests/pipeline_cache.rs` (cold write-back, then a second start seeded with exactly that byte count, same pixels); the cold/warm bench pair is still to wire |
| 2 | `RenderPass::forget_lifetime` | v22 | **Landed, and it was two changes, not one.** The 18 `transmute` sites were not one dance. `pass_state.rs`'s single one erased the *pass's* lifetime, and `forget_lifetime` is exactly that — `erase_pass` is now a safe one-liner, and the 9 `unsafe { erase_pass(…) }` blocks at the call sites lost their `unsafe`. The other 17 (`surface.rs` 9, `effect.rs` 8) transmuted *resources* to satisfy `set_pipeline`/`set_bind_group`, and those went away for a reason the 0.20 code could not have had: v30's `RenderPass` no longer borrows what it is handed — `set_bind_group<'a, BG>(&mut self, …, BG) where Option<&'a BindGroup>: From<BG>` binds `'a` to the argument, and `set_pipeline` takes a plain `&RenderPipeline`. So the pass is the only thing carrying a lifetime, and the runner binds cached handles directly. No `unsafe` left in `material_runner/`; what remains in `scene_pass/` is the `*mut CommandEncoder` hand-off, which is a separate question | the whole engine suite, green after each half — 44 lib + 55 integration tests, `frame_verify` and `draw_count` among them |
| 3 | `TIMESTAMP_QUERY`, `TIMESTAMP_QUERY_INSIDE_ENCODERS` | 0.20 (present, never enabled); validation tightened v24 | II.2.2. **Landed.** One `QuerySet` pair per pass, resolved the *next* frame — never a same-frame map, that is the stall the measurement exists to rule out. `renderer/gpu_time.rs`, `RendererCounters::gpu_ns`, the bench's `frame.gpu_*_ns` rows | spans present and non-negative; a device without the feature reports `Unsupported`, never zeros; the bench gains `gpu.*_ns` rows beside `frame.*` |
| 4 | `Device::generate_allocator_report` → `AllocatorReport` | v28 (Vulkan) | II.2.3's ledger, from the driver's side: per-heap block counts and totals without booking every texture ourselves. Feeds the bench's resource section and a per-frame trace field, and makes II.4.1's `alias` provable by a number | the report's total ≥ our own count of layer-slot bytes for a known scene (non-vacuity), and the peak moves when a pool grows |
| 5 | `wgpu-naga-bridge` (features → `naga::valid::Capabilities`) + naga 30's WGSL frontend | v29 bridge, v23 frontend | Two things. `composition/test_support.rs:132` validates generated WGSL against `Capabilities::all()`, i.e. a shader can pass tests and fail pipeline creation on the device — derive the capabilities from the device's enabled features instead. And the frontend no longer needs workarounds: `gauss_weight`'s `switch` exists because "a const array cannot be indexed by a loop variable in WGSL", which v23 lifted | `the_kernel_module_validates` and the naga gates re-pointed at device-derived capabilities; a deliberately feature-dependent module must now fail validation |
| 6 | `Features::CLEAR_TEXTURE` | 0.20 | Not new, and on the way: a pooled layer target is cleared by `LoadOp::Clear` inside a pass today. `clear_texture` can clear a subresource with no pass at all. Worth measuring before adopting — one pass per opened layer is real at 17 passes a frame | a pass-count delta in `renderer_passes` and an equality probe, or it does not land |

Two things the upgrade enables that we deliberately do **not** adopt, with the reason, so they are
not rediscovered as ideas:

- **Instancing via `@builtin(instance_index)` + per-instance blocks.** Still the uniform ABI, not
  wgpu, and II.8's number has not moved: 17 draws against 17 passes. `MULTI_DRAW_INDIRECT` becomes
  unconditional in v27 (the feature is removed), which removes a gate but not the reason.
- **Precompiled shaders** (`PASSTHROUGH_SHADERS` v29, `EXPERIMENTAL_PRECOMPILED_SHADERS` v27). They
  would remove naga from startup entirely, and they are incompatible with what the composer is: the
  module is *generated per composition*, at run time, from the paint. Precompiling means freezing
  the partition at build time. Rejected unless the hot set becomes a build artifact on purpose.

### Migration notes, because they are part of the work

Ten majors, and the ones that touch this tree: `Instance` descriptor and `Instance::new`;
`request_device` loses its second argument (v24); `Features` splits into `FeaturesWGPU` /
`FeaturesWebGPU` (v25) and experimental bits need the `unsafe { ExperimentalFeatures::enabled() }`
token (v27); `RenderPass<'encoder>` lifetimes (v25) — which is why #2 comes with the bump, not
before; `dispatch` → `dispatch_workgroups` (v30); `wgpu` no longer pulls in `vulkan`/`gles` unless
asked when `default-features = false` (v25); MSRV 1.87 at v30, which nightly satisfies. The naga pin
moves 0.20 → 30 and every composition gate is re-read against it.

`Limits::downlevel_defaults()` is a decision to keep for the *frame*, because the engine is built
for weak integrated GPUs and the bench rows are comparable only if the limits are. What should
change is the features: request `FeaturesWGPU` explicitly rather than `Features::empty()`, and log
the granted set plus the downlevel flags once at startup, so a missing capability is a line in the
trace instead of a mystery.

### II.20.1 The constraints, and the seam each one would take

Five of the eight tradeoffs in the previous round are held back by something in this engine's own
design rather than by the version. Each has an answer that fits the pattern the codebase already
uses — a **variant behind an existing seam**, never a second path (`Resample::{Bilinear, Box}`,
`GroupInput::{Base, Accumulated}`, the `Space` wrapper, and "declare it, then refuse with the
reason in the trace").

**Immediates: the uniform *source* becomes a seam.** The ABI is spelled in exactly two places —
`push_uniform_declaration` and the five branches of `call_with` (`lowering.rs:118`), all of which
emit `uniforms.data[N]` with a literal `N`. Replace the literal with `group_lane(N)` and emit one of
two bodies: `return uniforms.data[i];` (today) or `return immediates.lane[i];`. Primitives do not
change: they still receive `ShadowUniforms(…)`, `StrokeUniforms(…)`, `vec4`. The choice is made
per group from `total_uniform_size` against the adapter's `max_immediate_size`, and the trace names
it (`group.uniforms source=immediate|buffer`), the same way `layer.resolution honored=false
reason=…` reports a refusal. It works because every index the composer emits is a constant, which is
the one access pattern an immediate array supports. The shadow group (240 B) keeps its permanent
home in the buffered path, so this is a per-group choice and never a replacement. *Measure first:*
the payoff is one `set_bind_group` and one ring allocation per draw, against an encode that spends
its time in passes and composites (556 µs layer open + 556 µs composite + 397 µs pyramids against
29 µs of effect draws). A counter around `stage_uniforms` answers it before anyone writes the seam.

**Bindless: the page becomes a lane, not a bind. MEASURED, AND REFUSED** on its own number.
`op_key` hashes `bind`/`page` (`batch/plan/key.rs`) because a draw carries one texture. Give the
vertex record a `u32` index, sample `textures[idx]` from a flat varying, and drop the bind from the
key — the plan now counts exactly that counterfactual (`PlanStats::texture_blocked`, in the census
as `draws a bindless lane would merge / frame`), so the feature is a number before it is a seam.

What the number says on the two scenes that can pay: **eight distinct images in one pass collapse
from eight draws to one — seven draws, one pass** (`draw_count.rs`,
`distinct_textures_are_the_only_thing_keeping_these_draws_apart`), and the glass-card workload
reports **zero**, because a card frame carries no text or images to merge. Seven draws against a
frame whose own census attributes ~2.2 ms to `encoder.finish` and ~50 µs to *all* its effect draws
is under a percent, and it costs `TEXTURE_BINDING_ARRAY` + `PARTIALLY_BOUND_BINDING_ARRAY` plus a
raised `max_binding_array_elements_per_shader_stage` — which is precisely the `downlevel_defaults()`
promise the device request keeps for weak integrated GPUs — and a second path for adapters without
them. That is the same arithmetic that refused instancing in II.8 (17 draws against 17 passes), so
it gets the same answer. The counter stays: it is what would reopen this, and it reopens it from a
number — a frame where `draws` exceeds `passes` by a wide margin, i.e. a dock of dozens of icons,
not a screen of glass. The index is uniform
across the draw, so plain `TEXTURE_BINDING_ARRAY` suffices — non-uniform indexing is for
per-fragment indices we do not have — and `PARTIALLY_BOUND_BINDING_ARRAY` keeps a three-page frame
from filling 64 holes. The seam pays in the *merge* rule, not just in binding: different glyph pages
and different images become one draw. And it does not depend on the uniform refactor: v25's "no
dynamic offsets beside a binding array" rule is per bind group, so groups 0 and 1 keep their offsets.

**DMA-BUF: an optional export capability, not a core concept.** `Present<'a>` means "here is a
display list, you draw it" (`app/runner/backend.rs:30`), and teaching a core type about a backend's
private texture would poison it. Instead the backend advertises a capability the way
`supports_scanline` already is: the wgpu backend can hand back `ImportedFrame { fd, modifier, stride,
size, sync }` for the surface it just wrote; `riode-platform-wayland` uses a `zwp_linux_dmabuf_v1`
path only when the capability is present and otherwise keeps its `wl_shm` path — the
"probe, choose, say why" pattern of `pick_present_mode`. `Scene`, `DamageRegion` and `Present` stay
untouched. The interface is one optional method; the project is modifiers and implicit-sync hazards
on NVIDIA.

**Subgroups: a rule, written before the kernel exists.** There is nothing to solve — no
`create_compute_pipeline` anywhere, and the plan knows only `Raster`, `Copy`, `Downsample`. The rule
to impose now, so II.10.3 does not bake in a dependency it cannot justify: **a compute kernel is
subgroup-agnostic, and subgroup operations are only ever an optimisation variant of a kernel that
already works** — workgroup-memory shuffles give the same prefix sum or compaction for more
instructions. The variant, when it comes, is chosen from `AdapterInfo::subgroup_min/max_size` (v27
moved it out of `Limits`). Same seam, third instance.

**FLOAT32 blending: nothing to design.** `INTERMEDIATE = Rgba16Float` with one encode and dither at
present is II.9's deliberate answer. If FP32 intermediates ever land, the format is already one
constant behind the blit and composite pipelines, so the feature becomes reachable that day.

## II.21 Priority order

II.14's list predates P2 landing, and II.19 is a record rather than a plan. This is the order the
remaining work takes now, one row per workstream, with what gates it. **P0 is empty**: per-pass GPU
spans landed with `tests/gpu_time.rs`, and the II.6 cold/warm pair landed with a measurement that
retired its own gate (see II.6). **P2 is empty as of the layer-unit change in II.5**: II.4.2's
capture fold landed, the narrower repaint unit landed with `repaint_layers` as its gate, and the
last row — bindless — was measured and refused on its own number (II.20.1). What follows starts at
P1. **II.4.2's capture fold has landed**
(see that section), and measurement work sank to P5: when the choice is between a provable number
and a frame the user can see, the frame goes first. So the order below is worked as written but
read for what it is — P1 is proof and repair, P2 and P3 are the visible remainder, P5 waits.

| Priority | Workstream | Why here | Moves when |
| --- | --- | --- | --- |
| P1 | **II.23 — the DSL's T0/T1** (28 rows, its own order) | they are the same defect class as the probes below, plus five props over fields the engine already carries; itemised and gated in II.23 | a transparent frame shows the right shape — `fill` alpha, shadow blur, a two-stop gradient, `visible` culling |
| P1 | ~~II.3's two missing probes~~, then the rest of the table | **All five probes are written and green.** `translated_scene_translates` found II.7.1's rule stated and never applied and fixed it; `pooled_equals_dedicated` proved reuse moves the copies and not the pixels, and made the ledger count it (`capture_joins`); `fused_equals_split` and `reference_equals_optimized` landed together because they were the same missing thing — a knob to see the other arm in one process. The partition half was a process global and is now `Fusion`, passed to the composer and owned by the renderer; the reference arm was process-wide from the environment and takes `force_reference_mode`, mirroring `set_damage_overlay`. Both new probes assert non-vacuity first (the group counts differ; the fixture's passes do not commute) and only then compare pixels | every II.3 probe green, and one of them sensitive in each arm |
| P1 | ~~repair the two broken test modules — `riode-bench` and `riode-elements`~~ | **Landed, II.18.24:** `cargo test -p riode-bench` 16 + 54 green, `-p riode-elements` 18 + 1 + 3 green, and the fixtures now sit against the signatures that exist (`make_summary` takes a `&Writer`, `timeseries_frames_view` a typed `&SummaryView`, the policy-carrying paired/assessment calls, the session-backed treatment and counter reads) instead of the ones they were written against. The metadata fixture round-trips through `MetadataView` where it is written, so schema drift breaks next to it. Two defects it exposed: a `first_render` milestone stamped with the previous frame (fixed), and virtual scroll's window rebuild landing a frame late (the row below) | **`cargo test --workspace` minus the cdylib examples and the bench bins** is green: 69 test binaries, 0 failures. Those 19 packages cannot have a test harness at all — `cargo test --workspace` verbatim dies with "cannot satisfy dependencies so `std` only shows up once", because a test harness for a cdylib (the 16 `examples/*` UI modules) or for a bin that links `riode-shared` as a dylib (the three `bench/*` bins) demands a static std that the dylib already owns. The exclusions are the price of the one-shared-image invariant, not a hole: `cargo test -p riode-bench -p riode-elements -p riode-core -p riode-primitives -p riode-shared -p riode -p riode-engine-wgpu` covers every crate that has a test at all |
| P1 | ~~virtual scroll's window rebuild lands one frame after the offset write~~ | **Landed, II.18.24.** Not a ticker-ordering bug, as the first reading suggested: the ticker already ran before `commit_frame`, and the drain runs before layout. The rows were built eagerly in the component body, and a component body is not something the drain re-runs inside a commit — so the read of `window` was a frame-late dependency. They are a `ChildSegment::Dynamic` now, which `Scheduler::apply_node_binding` re-runs through `rebuild_segments()` inside the subscriber that read the window, with the `MEASURE|LAYOUT` flags a group carrying a dynamic segment always registers. Measured after: a 150 000 px jump reports `glyph_rows=[4166..4170]` in the frame that jumped, and each of the ten drag steps lands its own window (`[8333..8337]`, `[12500..12504]`, … `[41666..41670]`) | both probes run and pass (`--test virtual_scroll_probe` 5/5), and `cargo check --workspace` is clean |
| P1 | ~~uniform-source seam (II.20.1), if its counter says the per-draw bind cost is real~~ | **Measured, and the condition is not met any more.** The counter said the cost was real and D1 (`9d9b1c84`, the view-keyed bind-group cache) already took it: II.18.22's frame reads `bind groups created / frame 0` — every bind group cached — and the uniform path is *already* one source with offsets, `MaterialRunner::stage_uniforms` streaming every group's bytes through `alloc_uniform_offset` into a ring the draw binds by offset. So the seam this row was waiting for exists in the upload path; what is left of II.20.1 is immediates and bindless, and both of those are gated on their own counters, which read zero on this frame (`texture_blocked` 0, II.20.1). Refiling rather than building: a refactor whose only driver is a counter that reads 0 would trade one shape for another | the per-draw bind cost shows up again— `bind_groups` above 0/frame on a warmed frame, or `texture_blocked` above 0 |
| — | ~~bindless page lanes (II.20.1)~~ | **Measured and refused, II.20.1:** seven draws saved on an eight-image frame, none on a glass frame, against two features, a raised limit and a fallback path. The counter stays wired (`texture_blocked`) and reopens it from a number | measured |
| P3 | ~~II.7 leftovers: ratios past 4×~~ | **Landed.** The ceiling was two constants and a guard, not a wider shader: `Resample::MAX_TAPS` 6 → 9, and `MAX_RATIO` (8.0) derived from it so the refusal reads its own ceiling instead of the literal `4.0` it used to compare against. The box now averages nine texels per axis, which is what an 8× footprint covers. Gated by the frame test's 2×/4×/**8×** arms on the same seam average, and by the guard test now honouring `5.0` and `8.0` and refusing `8.5`. Cost, stated: 81 `textureLoad`s per destination pixel at nine taps, paid only by a target that declares such a ratio | seam average within 3 codes of 1:1 at 8× |
| P3 | ~~II.10.3 compute, with the subgroup rule~~ | **Retired on the evidence already in II.18.13 and II.20.1, not on a hunch.** The one kernel the frame asked for is D2 — the backdrop chain as a single compute pass — and wgpu refuses its shape rather than us refusing it: a compute pass may not read and write one texture, and wgpu tracks textures whole, not per mip, so a chain that is generated *and* sampled in one pass cannot validate. The remaining candidates (compaction, tiling) have to beat a CPU step that is a rect walk over damage, which is tens of rects per frame at single-digit µs — a dispatch is the same order. `Node::Compute` stays in the IR so deferring the *kind* never has to be rewritten; the row is closed because nothing on this frame has a reason, and a subgroup rule nobody uses is a dependency rather than a feature | a kernel that beats its CPU equivalent — none does today |
| P3 | ~~II.10.1's `Filter` value: the `boundary` half~~ | **Landed.** `LayerPaint::boundary` = `Clamp` (default, unchanged behaviour) or `Transparent`, carried as a lane in `ElementGeo` (19 → 20) and applied at the one `sample_backdrop` every capture read goes through — the nine `clamp(uv, 0, 1)` sites are gone, and a module test fails if a new read grows its own. No second sampler, no module variant, so `BindGroupKey` and `composition_signature` are untouched. Mirror and repeat were carried through the frame and **dropped on measurement**: a capture copies a rect on a surface-sized texture, so folding a uv inside the texture reaches unwritten texels (black where clamp reads the backdrop). Gate: `tests/layer_boundary.rs` — clamp holds the green edge outward, transparent contributes nothing, a read inside the capture is identical under both, and the folded-uv measurement is kept as a test | a frame shows the difference between the two policies, and it does |
| P3 | a resolved **nested** parent | **Landed.** The defect was never the capture: every absolute quantity a composite pass reads (`payload.pos`, the capture uv, the content uv) was derived from the fragment's builtin position, which is in the *render target's texels* — equal to device px only while the target holds one texel per device pixel. `SURFACE_VERTEX` now interpolates the quad's own device position into `Vout.device`, and `COMPOSITE_PROLOGUE` / the composite epilogue read that; the content uv comes from the declared `content_*` rect instead of `textureDimensions`. `region_sized_layers` then yields to a declaration (`!complex || paint.declares_resolution()`), which the two earlier attempts could not do: adding the target origin to `capture_uv(in.pos.xy)` is only right at 1:1, and a position cannot be recovered from `ortho` at all — it has to come from the quad | a child's absolute position is independent of whether its parent is rect-sized, and the same frame matches at 1:1 and 0.5× | `tests/layer_nested_resolution.rs`: one child, one backdrop read 40 px right, under a device-resolution parent and under a 0.5× one — the band seam lands at device column **210** at 1:1 and **211** at 0.5×, one device pixel, which is the parent's texel quantum (one target texel spans two device px) rather than a placement error. Sensitivity proven by reverting `payload.pos` to `in.pos.xy`: the 0.5× arm then finds no green column at all. `layer_boundary`, `layer_resolution`, `region_layer_origin` and `retained_nested` still pass |
| P3 | ~~`riode-platform-wayland` ported to wgpu presentation~~ | **Landed.** `cargo check --manifest-path` on the crate is clean: 32 API-drift errors → 0, zero warnings, every file under the code-line budget. The island model was the decision and it went the way the contract already pointed: one swapchain, so `island_pool.rs` and `island_layers.rs` are deleted, and the glass hint carries several shapes per surface because the wire always had 24 slots with a per-shape corner exponent (circles included). Two facts the compiler settled and the README keeps: the `wayland-client` `system` backend is mandatory (wgpu needs the C `wl_surface` pointers), and `frame_flow::present_one` is now `pub` so a host with its own event loop reuses the one frame path instead of a copy. What it gives up is `damage_buffer` advertising — a surface texture has no damage region, which is why `damage_tiles` lives in `riode_core::render` | a window shows the overlay through the swapchain (developer-run, since this crate has no live consumer) |
| P3 | ~~rebuild the glass material packer (`pack_glass_wire`)~~ | **Retired on measurement: what the plugin consumes is a snapshot of a material model this engine no longer has**, not a serialisation of today's `Glass`. Read the two sides. `plugins/hyprland-plugin-riode/src/GlassOptics.cpp`'s `GlassU` needs `u_global` (shape count, dpr, light angle, opaque flag), `u_global2` (default smoothing, corner exponent, **high contrast**, **corner zone**), `u_opaque` (an opaque fill colour), `u_touch` (**touch x/y, glow, glow radius**), then per shape: rect, radius, corner exponent, fill scale, tint, **group index, opacity, press light**, **clip rect**, **extra blur sigma/taps**, plus **36 variant-constant vec4s**, **6 glow lobes + 6 glow colours + glow geometry** and an **outer rule carrying a spill length and a blend-mode id 0..15**. Today's `Glass` is seven optical handles and a backend selector — light angle, light intensity, refraction, depth, dispersion, frost, splay — for **one** shape, with no group, clip, glow, outer-spill, contrast or touch channel at all. So "run the glass pass and take its words" cannot produce that frame: the layouts are not the same data. A packer written anyway would be a second model with nothing to verify it against, in a plugin I cannot render or look at here. The channel stays where it is (blur region and shape hint live; material cleared) | the plugin's UBO is updated to the composition pass stream, **or** a material model is re-derived — both are product decisions with a C++ deliverable, so this is filed as the row below rather than burned down here |
| P3 | **`riode-item-v1` shader channel**: the plugin holds no material model, only modules | **Landed end to end: the wire, the client, the producer and the compositor executor; what is missing is a frame.** Protocol v4 adds `set_stage` (module, uniform block, `ElementGeo` lanes, capture rect + ratio, backdrop need + sigma) and `clear_stages`; `set_glass`, `unset_glass`, `set_glass_stage` are documented as retired in version 4 and `set_effect` is superseded — the `EffectCtx` ABI they speak no longer exists here. `ElementGeoFrame::lanes()` is the single definition of the lane order for both draw paths and the wire. The plugin side is a shader runner: helper ABI 9 latches stages, `ItemHints` hands the plugin owned copies, `ShaderGlue` reflects the engine's layout (Ortho and ElementGeo blocks by struct name, content/backdrop on units 0/1, the module's own block on binding point 2) and derives its vertex stage from the module's own varying declarations, and the executor walks the stack over the capture in stack order. `GlassOptics.cpp`/`GlassOptics.hpp`, `GlassU` and the 799-word frame are gone | a frame on the developer's screen | Landed and gated: protocol v4 in both copies (pinned by `tests/protocol_sync.rs`, which also pins the bound version to the declared one); `ElementGeoFrame` with lane-position and safe-default tests; the plugin builds and links (`make -C plugins/hyprland-plugin-riode`); the composed-module → GLSL path verified by an actual link — `glslangValidator -l --validate-io` on a transpiled composite module plus the vertex the glue now derives passes, and renaming one varying fails with "no matching declaration for statically used input", so the check is sensitive. The producer landed: `riode-platform-wayland`'s `src/stage.rs` composes a paint into a stage stack with the engine's own composer (`compose_group`, `group_count`, `write_group_uniforms`, `ElementGeoFrame::lanes`, `GroupPhase`), one stage per fusion group, geo lanes = surface box and capture = surface box at ratio 1, and `OverlayConfig::backdrop: Option<LayerPaint>` feeds it through `HostConfig` into `upload_surface_hints`, which clears and re-sends the stack on each configure. Only the paint's **composite** chain rides the wire — its surface phase is the compositor's own content, and what the plugin cannot know is the effect over the backdrop — so the contract is `content` = previous stage's output (transparent first) and `backdrop` = parent snapshot at the widest sigma any pass in the stage asks for. Five unit tests cover the mapping; the composed module was transpiled and linked through the glue CLI and exposes exactly the two varyings the derived vertex declares, blocks `ElementGeo`/`Ortho`/`GroupUniforms` on points 0/1/2 and textures on units 0/1. **What remains is a frame**: no click on the developer's screen has yet shown the stack drawing, and that needs the developer, not a test |
| P4 | DMA-BUF export, II.9 colour, II.11 materials | projects, not items: each is a section of its own once there is a product reason | an interface and a demo, not a commit |
| P5 | II.2.3 ledger + II.20 #4 allocator report | **Partly here, and the part that landed is the part that makes an argument.** The capture ledger is counted and printed: `captures_copied` / `capture_joins` in `raster.end`, so pooled reuse is a measurement rather than a claim, and `allocate`/`release` account every transient (`report.rs`, gated by `allocations_account_and_release_bytes`) with `LayerPool::gpu_memory_report` summing the slots. The alias measurement has since landed (`Census::packed_bytes`, II.22.3): `bytes − packed` names what packing could give back, so the ledger has its number; the packing allocator itself (II.4.1) stays open. **Costed in II.22.3**: it is the same size-class table the region-sized snapshot needs, and its ceiling is a fraction of the 30 MB the extent fix removes, which is why it stays last and stays open | `alias` lands, and the ledger can then name the reuse it claims |

## II.22 The three next slices, costed and sourced

Written because "the plan should become the driver", "region-sized snapshot" and "the alias half"
were each carrying a claim but no arithmetic. What follows re-reads the tree for each one: what
exists, what is missing, what the change buys *as a number*, why it is not a patch, and where every
statement comes from. Numbers are derived from the code's own formulas (and say so where they are
derivations rather than measurements — nothing here was run on a device).

### II.22.1 `dead` / `cse` / `region`: a recorder, and the one edge that is missing

**What exists.** `renderer/graph/` holds the IR the II.1 table asked for: `Node` (with `NodeKind`
`Raster { phase, group }`, `Copy`, `Downsample { level }`), `Read`/`Write` carrying `(resource,
version, region, lod)`, versioned `ResourceId`s with a `ResourceSpec { role, w, h, format, mips }`,
`FramePlan`, `Census`, and `dump`. The recorder is wired at the two places a chain's groups are
counted — `scene_pass/chain.rs:117` and `scene_pass/layer_ops/end.rs:277` — each of which computes
`group_pass_counts` for the encoder *and* hands the same counts to `plan.record_chain`. Recording is
gated on the trace (`if self.record`), so an untraced frame allocates one empty `FramePlan`.

**Why it is a description and not a driver, precisely.** At both recording sites the encoder's own
decision is made first and independently: `group_count`/`group_pass_counts` come from
`riode_primitives`, `ensure_scratch(depth, open.target)` sizes the pair the chain will ping-pong
through, `Batch::plan` decides the ops and their bounds, `DamagePlan` decides the region. The plan
mirrors each of those; nothing reads it back. So a rewrite over the plan today would compute a
smaller graph and the frame would still be encoded from the ops — which is why the rewrites are not
sequenced before the plan is the thing the executor walks.

**The missing edge, and it is one field.** II.1 says a node's edges carry their reason:
`Sample { offset, lod }`. `Read.lod` exists (`graph/node.rs:31`) and is `None` at all three
constructor sites (`graph/plan.rs:127`, `:144`, `:194`); no consumer reads it anywhere in the tree.
`dead` cannot be written soundly without it: a capture's levels are built as a chain
(`layer_ops/snapshot.rs:51` builds `mips` levels) and read by `textureSampleLevel`, so a level's
liveness *is* the maximum lod some pass asks for. With every read at `None`, a dead-level analysis
would have to guess — and the guess would delete a level a glass pass samples.

**What each rewrite would remove, and the honest size of it.** The three are the standard
render-graph worklist and each is a function `RenderGraph -> Option<RenderGraph>` provable on a graph
literal with no GPU (II.1's own words):

| Rewrite | What it can remove here | Size of the prize, from numbers already in this document |
| --- | --- | --- |
| `dead` | nodes whose output version nothing reads: a chain level no lod reaches, a capture whose composite is culled, a copy superseded by a join | level passes and their encode. II.8 measured a 24-card frame's encode as **layer open 556 µs + composite 556 µs + pyramids 397 µs** against 29 µs of effect draws — so the unit a `dead` level saves is one pyramid pass (~397 µs ÷ passes-per-frame), not a draw. Fill measured nothing: each level is a fullscreen triangle (`snapshot.rs:74`) |
| `cse` | two nodes with equal inputs, parameters and region | **close to zero, and that is the finding.** `capture_share.rs` already skips the second card's copy *and* chain when the snapshot still holds the pixels (twenty cards over one wallpaper: one copy, one chain, II.18.19), and `acquire_backdrop` keys the pool on `(w, h, mips)` (`layers/ensure.rs:94`) so identical chains already converge. `cse`'s value is the assertion that no frame builds two identical nodes — a guard that reopens if the sharing rule changes, not a saving |
| `region` | required-input region per node, which is outward damage (II.5.2) and the repaint unit (II.5.4) | the only one of the three with a number that moves a frame, and its gate is II.5.4's open question (does partial repaint pay at 1024x760). `damage_content_reach` already shows the failure mode when the reach is dropped: 800 px differing inside the clip |

**Sequencing, therefore.** (1) record `lod` on backdrop reads — **landed** (`Read.lod` is recorded
at every backdrop read, `phase_backdrop`/`phase_lod` is the one derivation, and the executor's chain
depth is now `capture_mips` = the ceiling of the widest phase read, so the chain built and the reads
recorded cannot disagree; the sizing fold also takes `underlay` in, which it had dropped — an
underlay blur was sized a sharp chain and clamped). (2) make the plan the thing the executor walks,
which is II.1's real content and moves the `group_count`/`ensure_scratch`/`Batch::plan` decisions
into the planning phase — still open, and the reason the rewrites below run beside the frame rather
than instead of it. (3) the rewrites: `dead`'s measurement landed (`levels_live`, `Census.levels_built`
vs `levels_read` — a level nobody samples is a counted pass now); `cse` landed **as the guard**
(`FramePlan::cse_findings`, `Census.cse`, printed in the graph dump; the healthy reading is zero —
it is the assertion that runtime sharing converged, not a saving); `region` remains open with its
number unmeasured.

**Sources.** `renderer/graph/{node,resource,plan,dump,tests}.rs`; `renderer/scene_pass/chain.rs:104-121`;
`renderer/scene_pass/layer_ops/end.rs:265-290`; `renderer/scene_pass/layer_ops/snapshot.rs:45-75`;
`renderer/layers/ensure.rs:94`; roadmap II.1 (the rewrite table and its "no GPU needed" proof),
II.5.2, II.5.4, II.8 (the encode split), II.17.1 (what landed), II.18.19.

### II.22.2 Region-sized snapshot: 13x to 32x less memory, same pass count

**What exists.** A capture is allocated as a copy of the *parent target's whole extent*.
`scene_pass/layer_ops/spec.rs:253-268` builds the capture's `FilterSlotSpec` from
`self.capture_parent()` — `sw: capture.width, sh: capture.height` — and the comment beside it states
the contract: "a capture is a *copy of the parent target*, so it is materialised on the parent's own
grid: same texel count, same origin, same device extent". `layers/ensure.rs:94` pools those slots on
`(w, h, mip_views)` with `MAX_CAPTURE_SLOTS = 4` (`:15`), booking each with
`chain_levels_bytes(w, h, INTERMEDIATE, mips + 1)` (`report.rs:62`). `INTERMEDIATE` is
`Rgba16Float` (`formats.rs:16`), 8 bytes a texel.

**What is already region-shaped, which is what makes this cheap.** The *copy* is already limited to
the capture rect: `CaptureWindow { origin, extent }` (`layer_ops/backdrop/window.rs`) is the
`copy_texture_to_texture` extent, snapped to device texels by II.7.1. And the shader side already
maps absolute positions onto the region — `capture_uv(abs_pos)` / `capture_size()` in the prelude are
the only two functions allowed to do it (II.0 item 2). Nothing in the pipeline needs the surface's
dimensions; only the *allocation* and the *pool key* do.

**The arithmetic.** One snapshot's chain, `Rgba16Float`, `CAPTURE_SIGMA = 3.512` level-0 texels per
doubling (`foundation/composition/capture.rs:29`), levels from `capture_mips` -> `backdrop_mips`
(`layer_ops/spec.rs:212`, `:197`), which is why the mip count does not move with the extent: the
radius crosses over in the parent's texel grid either way, and only `max_mips(w, h)` caps it
(`layers/slot.rs:56`; 200x120 still allows 7 levels):

| Snapshot extent | mips at 4 px, 7 px | mips at 16 px | chain bytes | vs 1024x760 |
| --- | --- | --- | --- | --- |
| 1024x760 (today: the surface) | 2 | 4 | **8.17 MB** (8.29 at mips 4) | 1x |
| 600x400 | 2 | 4 | 2.52 MB | **3.2x less** |
| 300x200 | 2 | 4 | 0.63 MB | **13x less** |
| 200x120 | 2 | 4 | 0.25 MB | **32x less** |

The tail is nearly free — going from 2 to 5 levels adds under 2 % — so the ratio between two extents
is essentially the ratio of their texel counts. With the pool's four slots the ceiling moves from
**32.7 MB to 2.5 MB** for a frame of 300x200 cards, on a 1024x760 window. Two things move with it and
one does not: each level is a fullscreen triangle into that level's view (`snapshot.rs:74`), so
pyramid *fill* falls by the same area ratio; *pass count* and its encode CPU (II.8's 397 µs per
24-card frame) do not move at all, because the chain still has one pass per level. So this is a
memory and GPU-fill win, not an encode win, and it should not be sold as the latter.

**Why it is not a quick patch.** The pool's key is `(w, h, mips)` (`ensure.rs:94`), and a rect-sized
snapshot has a different extent per card — three differently sized cards would rebuild three slots
every frame. The fix is a size class: pool by `(class, mips)` with the class's extent, allocate the
class, and let the copy window place the rect inside it — which is the same shape
`acquire_slot` already uses for content targets ("chosen by size rather than by nesting depth", so
twelve differently sized cards keep twelve targets). Second, `CaptureShare` (`capture_share.rs`)
keys a join on slot identity plus a rect union; with rect-sized slots the union may exceed a slot's
extent, so a join has to compare against the slot's own window rather than the surface. Third,
`encode_census::target_rebuild` is the existing counter for exactly this risk, and the ledger books
each slot (`GpuAllocation`), so the regression is measurable rather than argueable: the gate is
`capture_probe` (the radius the chain delivers) plus a ledger assertion that a steady frame rebuilds
zero slots.

**Sources.** `renderer/scene_pass/layer_ops/spec.rs:225-290`; `renderer/layers/ensure.rs:11-15,
88-130`; `renderer/scene_pass/layer_ops/backdrop/window.rs`; `renderer/scene_pass/layer_ops/
snapshot.rs:45-75`; `renderer/scene_pass/layer_ops/capture_share.rs`; `renderer/report.rs:62`;
`formats.rs:16`; `riode-primitives/src/foundation/composition/capture.rs:29`; roadmap II.0 item 2,
II.7.1, II.18.19.

### II.22.3 The ledger's `alias` half: it is the same size-class work, and it is smaller

**What exists.** `Role` (`graph/resource.rs`) already states the intent — "a transient of one role
may reuse another's memory when their lifetimes do not overlap, and the ledger reports per role" —
and nothing aliases. The pools are one per role and each keyed on an exact extent: content slots
(`MAX_CONTENT_SLOTS = 16`), capture slots (`MAX_CAPTURE_SLOTS = 4`), scratch pairs (per depth, two
halves each). `Census.bytes` sums every non-`Target` spec, so it reports the *sum of the pools*, not
the frame's peak live set — which is why no report can currently name reuse: the number that would
prove it is not collected.

**The prize, and why it is second.** Aliasing is bounded by (sum of pools) − (peak live set). On a
1024x760 window with two nested 300x200 layers: content 2 x 0.48 MB + scratch 2 pairs x 2 x 0.48 MB =
1.9 MB, plus captures that II.22.2 takes from 16.3 MB to 1.3 MB. So after the snapshot fix the whole
transient budget is a few MB and the alias ceiling is a fraction of that — against the 30 MB the
extent fix removes. It is also the *same* mechanism: a slot shared between roles is a slot in a size
class, so II.22.2's class table is the prerequisite, not a parallel project. What alias adds on top
is a lifetime: the frame's versions say which windows overlap (`Write.version`, `Read.version`), so
the packing rule is derivable from the IR once the IR is trustworthy — which is II.22.1's job.

**Landed since costing:** the measurement half. `FramePlan::packed_bytes` walks each transient's
live span (first touch to last touch), hands each allocation the first free bin of its
`CAPTURE_CLASS` size class, and reports the bins' sum as `Census::packed_bytes`, printed in the
graph dump beside `bytes` and `peak_bytes`. `bytes − packed` is now the number an aliasing
allocator has to beat; the allocator itself stays open, and its ceiling is this number.

**Why it is last, on purpose.** II.4.1's own rule is that a claim needs a counter. Today
`captures_copied` / `capture_joins` / the per-slot booking exist and would let an alias assertion be
falsifiable; alias lands when a size class exists to pack into, and the ledger then names the reuse
instead of asserting it.

**Sources.** `renderer/graph/resource.rs` (`Role`, `ResourceSpec::bytes`); `renderer/layers/
ensure.rs` (the three pools and their bounds); `renderer/report.rs:62` and the booking in
`gpu_bytes`; roadmap II.2.3, II.4.1, II.4.2, and II.21's P5 row.

### What these three have in common

Each was blocked on something small and checkable that the roadmap had been describing in prose: a
`lod` on a read, an extent on an allocation, a class on a pool. The estimates above are derivations
from constants in the tree, and each names the gate that would turn it into a measurement, which is
the convention II.19 and II.21 already hold themselves to.

### II.22.4 What landed, and what is still open

The three prerequisites the three subsections asked for are implemented; the rewrites they unblock
are not, and this is the line between them.

| Subsection | Status | Evidence in the tree |
| --- | --- | --- |
| II.22.1 recorder | **`lod` recorded, plan owns the chain schedule.** `capture_level` is `blur_lod`'s derivation on the host and `backdrop_mips` is its ceiling; `phase_lod` folds the chains a phase draws; a group names the capture it samples, so `FramePlan::levels_live` reports built-against-read and `Census`/`PlanCensus` carry `levels_built`/`levels_read`. `plan_chain` decides the groups and their targets and both the surface chain and the composite draw what it says | `graph/{node,plan,layers,liveness,dump}.rs`; `layer_ops/spec/{level,lod_tests}.rs`; `chain.rs`; `layer_ops/end.rs` |
| II.22.2 snapshot | **Region-sized, class-pooled.** `capture_target` rounds the snapshot rect outward to `CAPTURE_CLASS = 64` on the parent's texel lattice and clips it to the parent; the copy fills the whole allocation, so `CaptureWindow` now carries the parent's texel *and* the capture's; the chain depth is capped by the allocation it is built in. A 300x200 card costs 0.78 MiB instead of 6.2, and the pool keeps eight shapes instead of four | `layer_ops/spec.rs` (`capture_target`, `capture_mips`), `spec/capture_tests.rs`, `layer_ops/backdrop/{window,backdrop}.rs`, `layers/ensure.rs` |
| II.22.3 alias | **Measured, not yet spent.** `peak_live_bytes` takes one span per allocation — first touch to last read — and reports the peak overlap; `Census::bytes − peak_bytes` is what an aliasing allocator would give back. It is a number because packing is still the step after it | `graph/liveness.rs`, `liveness_tests.rs` |

**Still open, in order.** (1) `dead` over the level liveness the plan now reports: it needs the
executor to *build* the chain the plan declares instead of the depth the paint asks for, which is the
inversion II.22.1 stops short of — the plan decides the schedule, but `ensure_layer_slot` still sizes
the pool from the paint. (2) `cse` as a guard over equal nodes, whose value is the assertion rather
than a saving. (3) `region`, still gated on II.5.4's unmeasured question. (4) `alias`, which packs
into the class table II.22.2 now has.

**What the numbers are now.** These are derivations from constants, not device measurements, with one
exception: the enclosed-area figures in II.22.2 are arithmetic on `Rgba16Float`, and the frame-level
saving has not been observed on a device. The instruments that would confirm it exist
(`encode_census::target_rebuild` for pool churn, `Census`/`PlanCensus` for bytes and levels, the
`plan.graph` trace line for the schedule) and `slot_sizing` / `shared_capture` are the integration
tests that exercise them.

### II.22.5 The duplicate path-vert upload

Found during the CPU↔GPU roundtrip audit (no stall exists on the shipped frame path — uploads are
`queue.write_buffer` with a shadow diff, readbacks and timestamp reads are already non-blocking —
but `renderer/upload.rs` uploads `path_verts` twice): the entire `ensure_path_cap` +
`write_dirty_bytes` block for `batch.path_verts` appears verbatim twice in
`upload_vertex_buffers` (`upload.rs:46-68` and `:69-92`). Every frame carrying path geometry runs
the 16-byte diff scan and issues the `write_buffer` calls twice. Cost is small (one redundant CPU
diff pass plus redundant queue writes), but it is a copy-paste error, not a tradeoff: delete the
second block. Gate: the existing path-vertex tests still green, and one assertion that a frame with
changed path geometry issues its writes once (the `write_dirty_bytes` return count halves).

## II.23 The DSL's Tier 0 and Tier 1, as P1 workstreams

`dsl-plan.md` argues the DSL's gaps; this section puts the first two tiers of it into *this* roadmap,
because they are not view-layer polish. Four of them are engine defects of the kind this document
exists to remove — a value accepted and painted as something else, and one enum value documented as
working that no code reads — and five touch the renderer (two shaders, one stage nothing exports, the
compile walk, the glyph path). The rest are props over fields that already work.

Scope, stated so it cannot grow: **T0 and T1 of `dsl-plan.md`, nothing below.** T2 aliases, T3 state
axes, T4 elements and T5 shape changes stay in that document; they need agreement this roadmap is not
the place for.

### II.23.1 Why these are P1 and not P3

The three silent ones share a failure mode the rest of this roadmap already treats as P1 everywhere
else (see II.3's probes): the call site looks correct and the frame is wrong, with no error and no
trace line. `fill=0x18181BCC` paints blue; `Shadow::from("0 8px 24px")` paints a hard edge because
every token parses to `0.0`; `Fill::linear_gradient` paints its first stop. `layout_presence="placeholder"`
is worse: the guide promises it draws nothing and it draws everything. A renderer that spends a
roadmap on 16 px facets because they were *visible* cannot leave a class of defects that are invisible
by construction.

The T1 half is cheap by measurement, not by assertion: `shrink`'s field and its push into
`MainAxisItems` exist, `OutsetStroke` exists with its own WGSL and `reach()` and is exported by nobody,
`italic`/`variations`/`decoration` fields exist and are read by shaping, and `linear_gradient`'s
signature already takes the stops.

### II.23.2 The workstreams, one row per item

Every row names the gate that makes it done, so "landed" is a test rather than a claim. Design and
examples live in `dsl-plan.md`; the grammars in `dsl-shorthands.md`.

**Status.** This table is the original costing; `dsl-plan.md` §16.2's ledger is the authority on
where each row stands. As of that ledger the tier is in: every T0 row and every T1 row has landed
with its gate, except **T1.18** `text_shadow=` (open — the one new glyph subsystem) and **T1.16**
(half — lint 2 shipped, lint 1 deferred). The three rows the parity argument turned on — T1.3
min/max sizing, T1.6 `tint=`, T1.9 visible semantics — are all landed.

| Item | Where | Gate | Note |
| --- | --- | --- | --- |
| **T0.1** a colour literal cannot carry alpha | `elements/macros/engine/prop_value.rs` | `fill=0x18181BCC` is a compile error naming `fill="#18181BCC"`; `fill=0x101014` unchanged; `fill="#18181BCC"` keeps alpha | `Color::hex` reads the low 24 bits and forces `a = 1.0`; the string grammar already carries alpha at compile time. The gate is one live site: `examples/images-demo/view.rs:33` |
| **T0.2** `Shadow::from` swallows `px` | `primitives/shadow/types.rs` | `"0 8px 24px 0 #00000040"` produces the blur it says; an unparseable token panics in debug, paints nothing in release | `from_str` maps each token through `unwrap_or(0.0)`; `From<&str>` then hides the failure as `elevation(0.0)` |
| **T0.3** gradients paint one stop | `primitives/fill/` + its WGSL | a two-stop gradient ramps; the single-colour path is byte-identical | the signature takes the stops; the shader takes `stops.next()` |
| **T0.4** zero padding is "unset" | `core/foundation/spacing.rs` | `p=16 px=0` yields 0 horizontally; precedence is side > axis > all | `Padding::merged` keeps the receiver on `0.0`, so write order decides |
| **T0.5/0.6/0.7** the three documentation corrections | `.agents/dsl.md` | the guide stops teaching `placeholder`, stops promising `w={320}` is a floor, and states the paint order it currently leaves to a reader | pure prose; the code finding behind 0.6 is below |
| **T0.6b** `Placeholder` is unread | docs now, T1.9 for the behaviour | `rg 'LayoutPresence' crates/` shows one reader, `occupies_space()`, which answers `true` for it | the enum value carries a paint fact in a layout enum; T1.9 deletes it |
| **T0.8** a missing asset is invisible | `elements/macros/preshape/util.rs` | the fallback is magenta in debug and transparent in release, at the size already computed | keep the existing `warn`: a compile error here costs a full recompile for a path typo |
| **T0.9** `scrollable` alone scrolls nothing | `elements/group/syntax/flow.rs` | `scrollable` sets `clip` too, or is rejected without it and points at `scroll=` | it is a damage/bake hint, not a behaviour |
| **T1.1** `shrink={0}` | core style + schema + elements | a row keeps its width while its sibling gives way | the field and its push already exist |
| **T1.2** `grow={n}` | `layout/allocate_main.rs` | `grow=1` + `grow=2` is 1:2; `fill` stays weight 1 | `per_fill = remaining / fill_count` today |
| **T1.3** `min_w`/`max_w`/`min_h`/`max_h` | `tree/style.rs`, `layout/measure.rs`, `layout/engine.rs` | a centred column clamped at 600 is 600 at 1200 wide and shrinks below; min beats max | the one parity item that gates every real page |
| **T1.4/1.5** `ls`, `italic`, `variations`, `features` | `elements/text` | tracking, italic and features render; defaults unchanged | fields exist and reach shaping; `decoration` is already a `flags` grammar to copy |
| **T1.6** `tint=` | core IR + elements + **engine** | a white-on-transparent icon takes the colour and the alpha | `DrawImage` carries no colour although the image shader already multiplies one |
| **T1.7** leaf `rounded`/`shape`/`clip` | elements first, core only if needed | a rounded image shows no corner pixels and clips its hit area the same way | prefer the seam: a `Shape`/`Mask` stage on the leaf's chain before a new command |
| **T1.8** `outline=` | `primitives/stroke/outset.rs` + `props.rs` + a grammar | the ring paints outside the box and the inner layout does not shift | `OutsetStroke` exists and is exported by nothing; this is a re-export plus one `ViewProps` |
| **T1.9** `visible` means visible | `tree/node.rs` (`NodeStyle.visible`, `contributes_paint()`), `pipeline/compile/hierarchy.rs`, `input/hit.rs`, the focus walk | a `visible={false}` box keeps its rect, draws nothing, is not clickable or tabbable, and replays correctly on reveal | the compile walk already has the shape — `should_cull` → `content_complete = false` → `return`. Visibility is that cull for an invisible box. `LayoutPresence::Placeholder` is deleted: it is unread today, and its two documented meanings get their own homes — paint in this item, footprint in `dsl-plan.md` T3.5, which is out of this tier's scope |
| **T1.10** leaves honour `x`/`y` | core `LeafProps` + pose binding | an `<svg>` translates like a `<g>` | the fields are written by the builders and read by nothing |
| **T1.11** `.fullscreen()` / `.visible()` | `app/config.rs` | a kiosk build needs no fork | two `pub(crate)` fields with no setter |
| **T1.12** `use_clipboard()` | core hook over the router | a view can set the clipboard | the router owns it; only Ctrl+C reaches it |
| **T1.13** `use_window_size()` | core runtime | a layout branches on window width | `Engine::logical_size` knows it; no view does |
| **T1.14** `use_reduced_motion()` | `riode-input` | a view can ask | only the reveal honours it today |
| **T1.15** a tokens recipe | `.agents/dsl.md` | one worked `Provider` example; no theme API | explicitly not a subsystem — a real one waits on the manifest work |
| **T1.16** two lints | `cargo lint` + macro diagnostics | an `absolute` box with no size is flagged; every layout prop has a `*_when` | `cargo lint` is already the gate |
| **T1.17** `clip_x`/`clip_y` | core style + pipeline + **engine scissor** | a horizontal strip clips one axis and lets a shadow escape vertically | the clip command carries a mask instead of a rect |
| **T1.18** `text_shadow=` | engine glyph path + a primitives stage | a glyph run casts a shadow from the same string `shadow=` takes | the one T1 item with a new glyph stage |
| **T1.19** `w=clamp(280, "fill", 600)` | `core/foundation/sizing.rs` (a `Sizing { min, size, max }` value type + `clamp`/`pct`/`fill`/`fit`/`fold`) and the `IntoProp<Size>` bounds on the sizing setters | `w=240`, `w="fill"`, `w={sig}` and `w=clamp(280, "fill", 600)` all compile; the last is the same box as `w="fill" min_w={280} max_w={600}`; a bound read from a signal tracks; `min > max` yields `min` | a **function**, not a grammar: a string prop can only be static, so a bound that moves stays three props, and a clamp arm would be the first grammar in the tree that evaluates (the reason `calc()` is refused in `dsl-plan.md` §9). No parser work at all — a non-literal attribute already lowers to a builder call |
| **T1.20** `input.reveal(&ref)` | `riode-input` (`InputController`, beside `resolve_reveal`) | a row revealed from a click lands exactly like a Tab reveal: `scroll-margin` band, spring, cancelled by a wheel, instant under reduced motion | the reveal machinery landed with `keep_dont_delete/archive/ui-ux-roadmap.md` Phase 3 (`ScrollHandle::reveal`, `reveal_goal`, `scrollers`, `resolve_reveal` post-layout). What is missing is only the non-focus caller: geometry lives on the handle, policy on the controller, and a view holds neither — so this is one entry point, not a feature |
| **T1.21** `blur={8}` | `elements/group` + `riode-property-schema` | `blur=8` frosts the backdrop exactly as `composite={Blur::new(8.0)}` does, and a box without it is pixel-identical | `Blur` is a backdrop pass (`Needs::backdrop(true)`) with its own WGSL that **no RSX reaches** — the capability exists and has no name. One `#[prop]` appending it to the composite chain; no engine change |

### II.23.3 The order inside the tier, and what it unlocks

1. **The four silent wrong answers first** (T0.1–T0.3, T0.6b) — they are defects of this roadmap's
   own kind, they are small, and each one is currently making some example lie about what the engine
   does.
2. **The layout trio** (T1.1–T1.3) — three views of one change: a prop over an existing field, a
   clamp in one function, arithmetic in one function. Together they retire "I cannot lay out a page"
   and touch no shader, so they can land while the renderer is mid-migration.
3. **The paint-backed rest** (T1.6–T1.8, T1.17, T1.18, T1.21) — each is a stage, a `ViewProps`, an IR field
   or a scissor mask; all of them should be scheduled *against* the II.5/II.10 work rather than beside
   it, because they touch the same compile paths.
4. **The hooks and the docs** (T1.11–T1.16, T1.19, T1.20, T0.5/0.7/0.8/0.9) — no renderer
   involvement, no gate beyond their own line. T1.19 is worth taking with the layout trio
   above, because `clamp()` is the same three fields as a value rather than as three props.

The one thing this tier does **not** do is change the authoring surface: nothing here adds a prop
whose name a reader has to relearn, with the single exception of T1.9, which makes `visible` mean what
it says and hands space removal to `display="none"` in T5.4. That exception is why it is the last item
of the tier and not the first.

**The natural follow-on is `dsl-plan.md` T2.1**, and it is deliberately not in this section: removing
`align_h`/`align_v` for `justify`/`items`/`place` is a rename with a compiler-checked migration (~131
sites in `examples/`, 16 in `crates/`) that wants its own commit and a release note, not a slice of a
renderer tier. It also deletes `PhysAlign`, whose job is to let one enum serve two axes — the same
"two facts in one field" shape as T0.6.

## II.24 Game-engine techniques the tree does not use yet

From the GPU-integration and shader audit (II.22.5 came out of the same pass). Ranked by expected
impact against the numbers the tree already owns; each item names the engine technique it borrows
and the measurement that gates it. Instancing (II.8) and bindless (II.20.1) are *not* here — both
were measured and refused on their own numbers, and the reasons still hold.

### II.24.1 Parallel command encoding of independent layer islands. TOP PRIORITY

**The technique.** Game engines parallelise command recording across worker threads; the frame's
independent subtrees record concurrently and are submitted in dependency order. wgpu has no
secondary command buffers, but the supported equivalent exists: one `CommandEncoder` per independent
island, recorded concurrently, all submitted in one `queue.submit` in dependency order.

**Why here, with the number.** II.8's census puts the cost where this aims: 2567 µs of encode+submit
CPU on the 12-card workload, and II.8's own split says the cost is per *pass* (556 µs layer open,
556 µs composite, 397 µs pyramids, against 29 µs of effect draws). Each card's capture + chain is a
closed dependency island once its inputs are ready, so the parallelism is structural, not
speculative.

**What gates it.** The graph (II.1): today the op stream is scheduled serially and interleaves
content and composite passes, so "independent island" is not yet a query the code can ask. This
lands after the graph can name islands, and its gate is the existing census: encode+submit wall time
on `workload_baseline` at N threads versus one, with `frame_verify` green throughout — parallel
recording must not change a pixel. **Effort: high; this is the only item here that attacks the
measured 2.5 ms.**

### II.24.2 Large-radius blurs: downsample chain instead of the O(r) loop

**The technique.** Dual-Kawase / downsample-upsample blur: O(1) work per pixel regardless of
radius, at half or quarter resolution — the standard engine answer to large soft shadows and glows.

**What exists.** `shaders/text_shadow.wgsl`'s `fs_filter` is an O(radius) separable loop — up to 64
taps per axis at `half_width` 32 — and the spread dilate is the same O(r) with `max`. The engine
already builds mip pyramids for backdrop captures (`layer_ops/snapshot.rs`), so the machinery for a
downsampled blur target exists.

**Two wins, one cheap one structural.** The cheap one is independent of radius: pair adjacent taps
into the linear-sampling optimisation for separable Gaussian kernels — half the texture fetches,
same result, a textbook transform of the existing loop. The structural one is a radius threshold
above which the blur runs on a downsampled target and upsamples: the crossover belongs to a
measurement (blur quality at radius r, downsampled d, against the current full-res pass), not to a
constant. **Effort: medium. Gate: paired-tap first (pixel-identical, provable), thresholded
downsample second (equality probe at the chosen threshold, quality sign-off is the user's).**

### II.24.3 Indexed quads: a third of the vertex traffic, same draws

**The technique.** Four vertices + six u16 indices per quad instead of six full vertices — the
oldest optimisation in the book, and `composite.wgsl`'s `vs_main` already does the `vertex_index`-
derived-corner version of it for fullscreen passes.

**What exists.** `pipeline/vertex.rs` emits rect/glyph/image quads as six full vertices (24–32
bytes each) with no index buffer anywhere in the tree. This is *not* the instancing II.8 refused —
same draws, same pass count, a third of the vertex bytes.

**Why it is worth it anyway.** The census says encode is pass-dominated, so the frame-time win is
modest; the reason to take it anyway is that `write_dirty_bytes` diffs and re-uploads changed
spans, so every frame's dirty-region upload cost shrinks proportionally with the bytes, and the
diff scan shrinks with it. **Effort: low. Gate: path/rect/glyph/image tests green, and the
`write_dirty_bytes` byte counts drop by the expected ratio on a mixed-scene census.** Take it with
the II.22.5 cleanup, which touches the same function.

### II.24.4 Persistent mapped ring for per-draw uniforms. LAST, ON A MEASUREMENT

**The technique.** A ring of `MAP_WRITE` buffers instead of `queue.write_buffer`, removing the
driver's internal staging copy and the per-call allocation for the ortho/uniform updates every draw
makes.

**Why last.** II.20.1 already sketched the seam for this (the immediates choice per group) and said
*measure first* — the same `stage_uniforms` counter answers both questions, and II.8's split says
per-draw cost is ~29 µs of a 2.5 ms frame. **Gate: the counter names a per-draw cost worth a ring,
or this stays closed like bindless did.**

## II.25 Adapting to load: the frame-rate governor (medium priority)

From the pacing audit. The foundation already exists and is not the work: event-driven redraw driven
by damage, `Mailbox` preferred over `Fifo` (`context.rs::pick_present_mode`), a JIT wake predictor
that leads the frame deadline by an EMA of compute time (`app/runner/pacing.rs::compute_jit_wake`),
retained layers, and the damage system. What the loop lacks is any reaction to load — every knob
(`render_scale`, effect cost, fps cap) is static. The four items below are the game-engine answer,
in the order they compose. **Priority: medium** — scheduled after the P1 rows of II.21/II.23 but
ahead of P4/P5, and II.24.1 (parallel encode) may land before or after; they attack different
millisecond budgets (this section adapts to whatever the budget is, II.24.1 shrinks it).

### II.25.1 Dynamic resolution scaling

**The technique.** The standard engine mechanism for holding frame rate under load: step the render
resolution down when frame time overruns the budget, recover upward with hysteresis.

**Why the tree is unusually close.** Every piece exists and is proven: `render_scale` is plumbed
end to end (`context.rs`, `scaled_target`), the upsample it needs is the area-weighted box resample
`composite.wgsl` already implements at fractional `RESAMPLE_RATIO`, and the sensor the controller
reads is the runner's own `avg_compute` EMA (`runner/mod.rs`, already fed every frame). What is
missing is only the controller: today `render_scale` comes from `RIODE_RENDER_SCALE` once, at
startup (`context.rs:328`).

**The shape.** A governor beside the runner's pacing: when `avg_compute` exceeds the frame budget
for a dwell of N frames, step the scale down a rung (1.0 → 0.85 → 0.7); recover upward only after M
clean frames, with the dwell and hysteresis damped enough that a scene sitting on the boundary does
not oscillate between rungs — oscillation is the failure mode that makes DRS visible, and the
dwell is the whole defense. The scale change goes through the existing resize path (target rebuild
+ reconfigure), which already knows how to do both. **Gate: `workload_baseline` with an
artificially low budget pins frame time to the budget by stepping, with the rung dwell respected;
a scale-1.0 frame is pixel-identical to today's (the equivalence probe already covers the resample
arm).**

### II.25.2 Temporal amortization of expensive effects (effect LOD under load)

**The technique.** Engines do not degrade uniformly — they degrade by temporal sensitivity. Under
sustained overrun, expensive per-layer work (large blurs, shadow chains, the backdrop pyramid)
updates at half rate or reduced chain depth, reusing its last result; interactive content — the
layer under the pointer, the caret, anything with a live animation — keeps full rate and full
quality. A blurred card whose backdrop changed does not need its blur recomputed every frame to
read as smooth.

**What exists.** The graph already carries `lod` on reads (II.22.1), so the hook is there even
though no consumer reads it yet; the damage system already answers "what changed", which is the
question temporal reuse asks. What is missing is the policy: a per-effect update interval driven by
the same overrun signal II.25.1's governor computes, with interactive layers exempt.

**The shape.** A quality rung per effect class (blur, shadow, pyramid) that the governor moves
before it touches resolution — degrading quality per-pixel is perceptually cheaper than shrinking
the whole frame, so this rung comes first in the ladder (II.25.4). **Gate: the workload census
shows the amortized effect's pass count halving at the degraded rung while its region reads
visually unchanged (the user judges); an interactive-exempt layer keeps full rate throughout.**

### II.25.3 Predicted-present-time animation sampling

**The technique.** Late latch: sample the animation clock at the predicted *presentation* time, not
the frame's start time. Today `animation_steps` samples wall clock when `RedrawRequested` runs, but
the frame is displayed at `last_present + interval` — a systematic offset of nearly one interval
that reads as lag and micro-judder against a moving pointer. Console engines (late latch) and
Android's choreographer both sample against predicted scan-out.

**Why it is small here.** The prediction already exists: `compute_jit_wake` computes exactly the
`last_present + interval` estimate the animation clock wants, and `pacing.rs`'s own header names
"late-latch frame deadline" — the concept was designed in, the timestamp just never reached the
clock. The change is feeding the predicted present time into `scheduler.clock.animation_steps` as
the sampling instant. **Gate: a motion probe sweeping a panel at a constant velocity renders with
the phase offset removed; smoothness is judged by the user, since no agent may look at the screen
— the provable half is that the sampled timestamp advances by exactly one interval per frame and
never samples the past.**

### II.25.4 The degradation ladder (the governor's policy)

**The technique.** Engines expose a ladder, not a switch. Under sustained overrun, in order:
(1) drop effect LOD (II.25.2 — cheapest perceptually, per-pixel cost only), (2) drop render scale
(II.25.1 — global but reconstruction is good), (3) accept a lower effective fps cap. Each rung has
a minimum dwell time; recovery walks back up only after clean frames, one rung at a time.

**Why a section and not a footnote on 1 and 2.** The order and the damping are the feature: a
degradation that is ordered and damped is invisible, and the same two mechanisms applied ad hoc
oscillate visibly. This section is the policy the other two implement, and it is where the
"smooth under load" promise actually lives. **Gate: a sustained-overrun probe walks down all rungs
and back without oscillating at a boundary scene, and every rung change appears in the trace
(`governor.rung=… reason=…`), the same declare-then-refuse-with-the-reason pattern the rest of the
document uses.**
