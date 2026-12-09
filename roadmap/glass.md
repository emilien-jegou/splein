# glass.md — the four glass ports against their upstream shaders: what still differs, and what the demo cannot show

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Ports: `synthesis/wgpu/{android/lens, liquid-glass-kit/glass, react-native-26/glass,
react-native-27/glass}.wgsl`, each `include_str!`ed by its `examples/liquid_glass_lab/labs/*.rs` lab.
Upstreams: `synthesis/` and `liquid/`; the allowed-deviation list is `synthesis/wgpu/README.md`, and
anything outside it is a finding. Ids (A/K/N/M/S/C/X) are the audit's own, so the worked arithmetic stays
findable in `glass-shaders-findings.md` until that file is retired.

## Reverified 2026-12-16: the sources, the modes, and what the port list missed

All four sources and all four ports are on disk, so nothing needs recloning: `liquid/{AndroidLiquidGlass,
LiquidGlassKit,liquid-glass-react-native}` at the pins `synthesis/README.md` records,
`synthesis/wgpu/{android/lens,liquid-glass-kit/glass,react-native-26/glass,react-native-27/glass}.wgsl`,
and `examples/liquid_glass_lab/labs/{android,kit,mac26,mac27}.rs`.

What the port list got wrong is **coverage, not correctness**. A source ships a *set* of modes and the
lab shows one per source, so a mode that diverges from its sibling is invisible until someone compares
them by hand:

| source | modes it actually ships | in the lab |
| :--- | :--- | :--- |
| AndroidLiquidGlass | the lens optic, parameterised (`Refraction` / `RefractionWithDispersion`) | `android.rs` ✓ |
| LiquidGlassKit | `regular`, and the view's light/dark `appearance` | `kit.rs` ✓ (one appearance) |
| liquid-glass-react-native | macOS **26**, macOS **27**, and **`scroll_edge`** (`ios/ScrollEdge.metal`, `src/scroll_edge.glsl`) | `mac26.rs`, `mac27.rs` ✓ — **scroll edge absent** |
| glassen (new, npm) | one shader, light/dark × refraction / dispersion / shadow / highlights | — |

The RN repo also carries `backends/{d3d11,vulkan}` — the same two optics in HLSL and Vulkan GLSL. That
is a *translation*, not a third mode: one line in `synthesis/README.md`, not a port.

- [ ] 🧭 **G1 — port glassen, and give it a lab.** `liquid/glassen` (MIT, v0.2.0, copied verbatim
  2026-12-16) ships one shader — `www/goo/orb.glsl.js` — with Rust owning geometry, motion and
  appearance (`crates/glass-core`). The optics are the best-looking of the five and the *shape* is the
  argument: one parameterised stage rather than one shader per platform.
  - What it does that no port here does: (a) **spectral dispersion** — `spectrum()` takes weighted taps
    per wavelength instead of a three-tap RGB split, so the fringe is continuous rather than banded;
    (b) **bend as a depth profile** — `bend = -P0.w * profile(depth, 100)` over `d = -sdf`, so the
    displacement is a curve of depth, not a normal scaled by a constant; (c) **coverage alpha** — the
    final `vec4(color.rgb - underlying*(1-alpha), alpha)` derives alpha from per-channel coverage of the
    backdrop, which is how the glass composites correctly over anything without a blend-mode contract;
    (d) **a ring shadow from a second field evaluation** (`field(p + vec2(0, -200))`, two gaussian tails
    at 54), and **two-sided rim bevels** plus a sharp/diffuse spec pair about one key light
    (`highlight(d, aa, normal, ±key, 6.0 …)` / `(…, 108.0 …)`); (e) **derivative-quad preservation** —
    the early-out keeps neighbours intact so implicit mip selection stays right at the edge.
  - Where: `synthesis/wgpu/glassen/glass.wgsl` (port), `examples/liquid_glass_lab/labs/glassen.rs`,
    `synthesis/glassen/README.md` (the phase-by-phase analysis the other four have), and the
    appearance block as props (four `vec4` slots, `PORTING.md`'s host contract).
  - Gate: the lab renders at matched time against the shipped WebGL output — light and dark, a 320 px
    lens and a 64 px one, and a step edge behind the rim for the dispersion check.
- [ ] 🧭 **G2 — `scroll_edge` is a mode nothing here covers.** `liquid-glass-react-native` ships a third
  shader beside 26 and 27 (`ios/ScrollEdge.metal`, `src/scroll_edge.glsl`) — the effect at a scrolling
  container's edge. It is not a variant of either port, so it is a fourth source to port and lab.
  - Where: `synthesis/wgpu/react-native-scroll-edge/glass.wgsl`, `labs/scroll_edge.rs`.
  - Gate: a lab frame with a scrolling list under it, at both ends.
- [ ] 🧭 **G3 — the lab has no mode selector.** One lab per *source* means the modes inside a source are
    unaudited, which is exactly how `scroll_edge` went missing. Every source gets its modes in one lab,
    switchable at runtime, so a divergence is a click rather than a re-read of the audit.
  - Where: `examples/liquid_glass_lab/labs/mod.rs` (one `Lab` per source, a mode enum per lab), the
    appearance slots of each port where the modes are parameterised.
  - Gate: each source's modes cycle in one lab and the geometry/optics tests run per mode.

## Refraction and lens geometry

- [ ] 🐛 **A1 — restore `normalize` on Android's refraction gradient.** `lens.wgsl:209-213` builds
  `raw_grad = ad_grad_sd_rounded_rect(...) + depth` and then `select`s a fallback, which does not
  normalise. Both terms are unit vectors, so the displacement is scaled by `|raw_grad| = 2·cos(θ/2) ∈ (0,2]`.
  - Why: on the demo's own cards the tap lands 60 px inward where upstream lands 30, and it doubles
    `dpdx(refracted)`, so `blur_lod_minor` picks a level upstream does not and the rim gains blur.
  - Where: `synthesis/wgpu/android/lens.wgsl`; upstream is `Refraction.agsl:54`,
    `RefractionWithDispersion.agsl:55`.
  - Gate: a probe that puts a known step behind the card and measures the tap offset at mid-side
    equals `amount` (not `2·amount`); `reach_calibration`'s android arm re-recorded.

- [ ] 🐛 **N4 — RN 26/27 address the capture with `abs_pos / dims`, not `capture_uv(abs_pos)`.**
  `react-native-26/glass.wgsl:308` and `react-native-27/glass.wgsl:183`. `capture_size()` is the
  capture *region's* extent, and that region does not start at the surface origin (it is the element
  outset by the reach, snapped — `layer_ops/spec.rs`), so every tap is translated by
  `capture_origin / capture_size` per axis.
  - Why: the whole glass reads the wrong texels the moment the capture is region-sized, which it now is;
    invisible exactly when the capture was surface-sized, which is why it survived.
  - Where: both files; `capture_uv`/`capture_size` in `composition/prelude.rs` own this mapping.
  - Gate: `tests/capture_resolution.rs`-style frame at 0.5× with a two-colour page; the seam must
    land where the 1:1 arm puts it.
  - Re-observed 2026-12-16 and still unfixed in **both** ports: `react-native-26/glass.wgsl:308` and
    `react-native-27/glass.wgsl:183` each read `clamp(abs_pos / dims, …)` with `dims = capture_size()`.
    The fix is `(abs_pos - capture_origin()) / dims`, which needs `capture_origin()` beside
    `capture_size()` in `composition/prelude.rs` — metadata that does not exist yet, which is why this
    is not a one-line shader edit.

- [ ] 🐛 **K1 — Kit's refraction offset dropped `* contentsScale`.** `glass.wgsl:~298` keeps the aspect
  collapse (which is exact) and loses the leading `* contentsScale`, so the peak displacement is 79
  *device* px instead of 79 *logical* px: the lens is half as strong at dpr 2, a third at dpr 3.
  - Why: the file is internally inconsistent — pinning to `dp` at the rects, the corner radius and the
    thickness, and to 1 only here. Fixing the shader without scaling `REACH` (`labs/kit.rs:34`,
    `REACH = 79.0`) by `dp` would let the outermost band read texels the copy never wrote.
  - Where: `synthesis/wgpu/liquid-glass-kit/glass.wgsl`; `examples/liquid_glass_lab/labs/kit.rs`
    (`REACH`, and the derivation above `reach()`).
  - Gate: the displace-vs-reach assertion holds at dpr 1, 2 and 3; the shader and the reach move in
    one change.

- [ ] 🐛 **K2 — Kit's Fresnel and glare bands use the device height.** Upstream uses `logicalResolution.y`;
  the port uses `resolution.y` at three sites (`glass.wgsl:280/308/327` against upstream
  `metal:455/484/504`). The SDF value is DPR-invariant as a function of logical position, so
  `shapeDistance · resolution.y` is a depth in device px where upstream's is in points.
  - Why: measured on a 200x150 card at dpr 2, the Fresnel band ends 29.4 logical px in upstream and 14.7
    in the port; the glare band 4.59 vs 2.29. `fresnelIntensity` is 0 in the lab, but the lane is live.
  - Where: same file; `kit_primary_shape` is the only consumer of the height argument.
  - Gate: a probe reading the band's extent in logical px is dpr-invariant at 1, 2 and 3.

- [ ] 🐛 **A2 — Android's rim reuses the refraction's field.** `lens.wgsl:234-239` reads the `grad` from
  the lens, which carries the depth term and is un-normalised. Upstream
  (`DefaultHighlight.agsl:39-44`) re-derives the SDF, without the depth term, and is already unit.
  - Why: the additive term reaches `2 · 0.5 = 1.0` instead of `0.5`, so the rim saturates to white over
    the bright half of a card, and the light response is rotated toward the element centre (~20° on a
    320x200 card) — the bright arc sits at a different angle for the same `angle` uniform.
  - Where: `synthesis/wgpu/android/lens.wgsl`; give the highlight its own
    `ad_grad_sd_rounded_rect(...)`.
  - Gate: the rim's peak intensity is `light.z` and its arc angle is set by `angle` alone; a probe
    comparing the two field sources at one pixel column.

- [ ] 🐛 **A3 — Android has no sRGB boundary.** Upstream grades in gamma-encoded space; Kit
  (`kit_encode`), RN 26 (`rn_to_srgb`) and RN 27 (`r27_to_srgb`) implement the round trip and Android
  has no encode or decode anywhere, so Skia's `colorControlsColorFilter(saturation = 1.5)` matrix runs
  on linear-light values.
  - Why: it is the one deviation that makes the Android card disagree with the other three *in the same
    frame*, and no test can see it while nothing declares a space.
  - Where: `synthesis/wgpu/android/lens.wgsl`; `labs/android.rs` declares neither `space()` nor
    `approximations()` — the declaration is what would have caught it (X2).
  - Gate: `space_probe`'s gamma-group arm run on the Android composite; the grade's output at a known
    grey lands within a code of the upstream matrix applied to the encoded value.

## Tap radii — one change, five terms

- [ ] 🐛 **N1/M1/S3 — give every tap its own radius through `backdrop_blurred(uv, sigma_px)`.** All the
  taps in the two RN ports read one `sigma` (`rn_tap(..., sigma)`, `r27_tap(..., sigma)`), which folds
  four upstream radii into the face's 10. The engine already states per-tap radii, so this needs no
  new machinery and un-deads four lanes the Rust still writes and the shader never reads.
  - Why, per term: RN 26 bleed `32·S → 10·S` is **3.2× sharper** (upstream's own comment says the
    wider bleed is what sells "wet"); RN 27 shadow `26·S → 10·S` **2.6-3.5× sharper**; RN 27 bleed
    `32·S → 10·S` **3.2× sharper**; RN 27 blur fill `48·S → 10·S` **4.8× sharper**, and because
    `fill ≈ face` the partition of unity collapses to ≈ identity, so one of 27's three new subsystems
    is neutralised while the README credits it as ported. RN 26's shadow radius *is* its
    `uShadowAmount`, deliberately **not** `S`-scaled upstream; the port breaks that coupling.
  - Where: `synthesis/wgpu/react-native-{26,27}/glass.wgsl`; dead lanes in `labs/mac26.rs:28`
    (`u.blur.w`), `labs/mac27.rs:31/117/109/121-122`.
  - Gate: a per-term probe on a 6 px stripe page — each tap's delivered sigma equals its declared
    radius within the `capture_probe` tolerance; `tests/reach_calibration` re-recorded per port
    (mac27's current reach sums 48 and 32, which the shader will now actually use).

## Declarations — the documents that are audited instead of the code

- [ ] 🐛 **X1 — rewrite `synthesis/wgpu/README.md`'s deviation list.** Six stale claims, each of which
  sends the next auditor to the wrong place: `abs_pos = sample_pos + ortho.ox` (all four use
  `abs_pos = sample_pos`, which is **correct** — `FragmentPayload.pos` is device-absolute in every
  phase, so adding the origin would double-count: the rule is superseded, not violated);
  `backdrop_mips()` as a `Pass` hook (the trait has only `backdrop_sigma`); `ad_backdrop` "samples with
  `textureSampleGrad`" (it uses `textureSampleLevel` with `max(blur_lod, blur_lod_jacobian)`); Kit's
  `fresnelIntensity` "0 raised to 0.35" (`kit.rs` writes 0.0, upstream's value); RN 26 "Verbatim"
  including `blurRampRadius` and `smoothUnion` (neither exists: N3, N6); the "three staggered rates"
  (two of three: N2). Also: the recipe claims for RN 26/27 omit the `preset('clear')` /
  `macos27` swaps the Rust comments do state, and the `pass_apply` signature is the old four-argument
  form, not `ptr<function, FragmentPayload>`.
  - Why: the document an auditor is told to trust, and every item above is hidden or mis-stated by it.
  - Where: `synthesis/wgpu/README.md`.
  - Gate: each claim is checkable against a line in a port; keep the deliberate swaps, but record them
    *as* swaps with their reasons.

## Outside and behind the glass

- [ ] 🔬 **S1 — RN 26's shadow is cancelled by its own coverage term.** Upstream gates the mask to
  `dist > 0` (`liquid_glass.glsl:911`) and then multiplies by `coverage = aaStep(-dist)·edgeFade·dBody`
  (`:917`) before `if (coverage < TINY) discard` — and `aaStep(-dist)` is 0 exactly where the mask
  lives, so the shadow can only tint a sub-pixel AA band even at `shadowOpacity = 1`. macOS 27 fixed
  this by folding `smask · shadow_face_opacity` into `cover` (`liquid_glass_27.glsl:239`).
  - Why: the port reproduces both generations faithfully, so "RN 26 has an analytic drop shadow" is true
    of the code and false of the picture. Decide: backport 27's fold, or record the behaviour as inherited.
  - Where: `synthesis/wgpu/react-native-26/glass.wgsl`; `synthesis/wgpu/README.md`.
  - Gate: a card with `shadowOpacity = 1` over a contrasting page shows shadow pixels outside the
    silhouette — or the README says why it cannot.

- [ ] 🐛 **S2 — RN 27's ring shadow cannot show while its shadow is off.** The ring multiplies
  `out_rgb`, which at that point holds only the shadow layer, and `if (cover < TINY) return src_col`
  then drops the pixel. `shadow_opacity = 0` (`labs/mac27.rs:31`) matches upstream's
  `defaultParams()`, so "ring 0.3" in the README is a value that can never be seen — including under
  upstream's own `preset('macos27')`, which only raises `ringShadowOpacity` on top of a zero shadow.
  When it can show it is a ≤5 % multiply (peak `clamp(a-b) ≈ 0.17` × 0.3).
  - Why: an audited, faithful feature that reads as working and is not.
  - Where: `synthesis/wgpu/react-native-27/glass.wgsl`, the recipe in `labs/mac27.rs`, the README.
  - Gate: raise `shadow_opacity` in the demo recipe and show the ring, or state it beside the recipe.

- [ ] 🔬 **S-missing — decide the host shadows.** Android's outer shadow, inner shadow, tint veil and
  highlight `blurRadius` are all host-layer effects (`BlendMode.Clear` offset copy, blurred as a layer
  effect, `onDrawSurface { drawRect(tint) }`); Kit's is a SwiftUI `shadowView` with a `tintColor`. Neither
  is ported and neither is listed under "What is not here", so the Android card is the only one of the
  four with a hard edge against the page on all four sides.
  - Why: this is the furthest any port sits from its upstream, and it is a product decision — grow a
    host-style shadow for those two cards, or record that the demo is about the face.
  - Where / Gate: `synthesis/wgpu/README.md` "What is not here", or `labs/{android,kit}.rs`; the
    decision is written where the next reader looks, one sentence per term.

- [ ] 🐛 **C3/C4 — two discarded alphas.** Android computes the mean of the seven taps' alphas
  (`lens.wgsl:141-169`) and never reads it, compositing on `face.rgb * coverage` where upstream returns
  that mean as the fragment alpha. Kit unpremultiplies each tap and returns straight rgb where upstream's
  sampler returned premultiplied, making the body brighter by `1/a` over a translucent capture (the RN
  ports re-premultiply here; Kit does not).
  - Why: identical over an opaque page — the whole demo — and wrong over a translucent one.
  - Where: `synthesis/wgpu/{android/lens, liquid-glass-kit/glass}.wgsl`.
  - Gate: a translucent-backdrop arm in `space_probe` or a dedicated probe; the alpha is the taps' mean.

## Latent, cheap, no visual change at the recipe

- [ ] 🐛 **N2/N3/M2 — two missing radius-ramp terms.** `dBlur` (1.30, the middle of upstream's three
  staggered diffusion rates) is not computed (`glass.wgsl:286-287` computes two), so the port frosts at
  full strength from the first frame of a grow-in; and `blurRamp` was deleted rather than folded
  (`liquid_glass.glsl:535-553`, `liquid_glass_27.glsl:169-188`). Restoring it also un-deads
  `uBlurDist`/`uBlurAlpha`/`blur_alpha`/`blur_dist`. Both ≈0 optically at this recipe.
- [ ] 🐛 **N5** — `-5.0` (`:196`) and `2.0` (`:478`) are element-px constants compared against a device-px
  `dist`. At dpr 2 the specular band is cut 2.5 logical px nearer the rim and the glint's outward
  reach halves. The neighbouring constants in the same functions do multiply by `dp`.
- [ ] 🐛 **M3** — the blur fill runs **after** the outer cross-fade (`glass.wgsl:289-328`) where upstream runs
  it **before** (`:303-333`); upstream weights the fill by `(1 - t·opacity)`, which reaches 0.35 in the
  band, and the port always weights it 1. The in-file justification ("both touch the sample, so the order
  is free") is also wrong: upstream's fill sets `faceCol.a = 1.0`, so the port's outer `mix` runs on the
  aberration's mean alpha and the final grade divides by it.
- [ ] 🐛 **M5** — the key fill is off: `labs/mac27.rs` writes `amount = 0.0` where `preset('macos27')` sets
  0.7 (`params.ts:158`) and the README says "key fill 0.7" — the Rust comment admits it, the README does
  not. `holding_tone_opacity` is likewise 0, so the "SDR holding tone" credited as ported never executes.
- [ ] 🐛 **N7** — `rn_tap_average` asks for `floor(log2(max(extent)))`, typically level 8, while the chain
  holds `1 + log2(sigma/3.51)` (~4), so the "mean" is a coarse centre patch (inert: `ADAPTIVE` and
  `REDUCE_TRANSPARENCY` are 0). `uEdgeOpacity` is written as anonymous zeros — it deserves a name.
- [ ] 🐛 **A7** — Android feeds `BLUR_SIGMA` as a Gaussian **sigma** where `createBlurEffect` takes a
  **radius** (σ ≈ 0.577·r + 0.5): 1.7× too strong if anyone raises it. `AmbientHighlight.agsl` and
  `SdfShader.agsl` are not ported and not recorded as dropped.

## Judgement calls the developer owns

- [ ] 🔬 **C1 — Kit's `DISPERSION = 5.0` overdrives the split past its declared reach.** The arithmetic is
  verbatim, so this is a *value*: 5.0 drives the effective indices to 0.90 / 1.00 / 1.10 (below 1 is
  unphysical), and the red tap lands at 87.0 px against a declared reach of `79 + 0.3 + 8 = 87.3` —
  **0.3 px of headroom**. Above `DISPERSION ≈ 5.2` the red tap reads texels the copy never wrote; at
  ≥ 25 the blue factor crosses zero and blue samples the *un*refracted position. Where:
  `labs/kit.rs:14`, `REACH` at `:34`. Gate: whichever way it goes, the displace-vs-reach assertion
  passes with margin, and the value's origin is stated (the Swift presets are **not** in the repo).
- [ ] 🐛 **C2/M4 — RN 27 treats the grade as a correction, not a transcription.** Upstream grades twice on the
  blur-fill path (`:309`, `:335`); the port grades once, documented in-file as "one grade, per the model".
  Under `defaultParams()` upstream crushes white 0.307 → 0.183, so the port is equivalent to a *fixed*
  upstream — and with the demo's `preset('clear')` matrix (row sums 0.61/0.55/0.62, bias 0.06) an extra
  grade multiplies channel differences by ~0.6, so the port shows roughly **1.6× upstream's fringe
  amplitude** plus a channel-dependent bias. Gate: implement upstream's order, or record the deviation
  with the 1.6× stated.
- [ ] 🐛 **A6 — Android's rim is a ramp where upstream strokes.** Upstream strokes `2 × width` clipped to the
  shape, so the surviving inner band is a hard-edged solid of constant intensity; the port uses a linear
  ramp with a `max(rim_width, 0.5)` device-px floor that has no upstream counterpart, halving the band's
  energy, and gates the whole term on `warped` where upstream's stroke is lens-independent. Inert at the
  recipe, but a card with a small `refractionHeight` loses its rim entirely.
- [ ] 🐛 **N6 — RN 26's shape merge is absent.** `uExtraCount`, `uShape2..4`, `uMergeK` and `smoothUnion`
  (`liquid_glass.glsl:367-376`, `:761-770`) have no lane and no body. Inert at `uExtraCount = 0`, but the
  README lists `smoothUnion` under Verbatim and the "not ported" list omits it. Latent cap: one shape per
  element.
- [ ] 🐛 **Recipe or corrected, stated once.** The demo's values are swaps, not upstream's: Android
  `DISPERSION = 0.0`, Kit's `TINT` substitution and `fresnelIntensity` 0, RN 26/27 `clear` matrices and
  blur radii, 27's key fill and holding tone off. Each belongs in the README as a swap with its reason
  (X1), so "the demo disagrees with the reference" is a documented choice.

## Decisions that bind

- Android's `DISPERSION = 0.0` is the honest default: at `ca = 0` all seven taps collapse onto the
  refracted position and each channel sums to exactly 1.0, so the single-tap fast path is **provably
  lossless** — the dead path is not hiding a bug. Enabled, it would read as stacked copies of the bent
  edge (87.6 logical px centroid separation), not as fringing.
- A declared reach is a bound for *other* parameter values of the same shader, not for the measured
  configuration: four of the six ports move their sample point inward (a magnifying lens pulls its
  surroundings toward its centre), so their slack is not deletable, and `reach_calibration` ratchets both
  ways — no port may read past its capture, no port's slack may grow. Android's `0.4·half_min + 8` is
  conservative, not short (`amount` is negated, so `refracted` moves inward and the ±`D` dispersion taps
  come back at most to the silhouette); RN 26's 70 and RN 27's ~105 cover their taps plus their blur —
  until N1/M1 change the radii, at which point all three are re-derived.
- The `S`-convention map (`*S` where upstream scales, `dp` only where it does not) is preserved at every
  one of the ~20 sites, including the four places upstream deliberately omits `S`: RN 26's shadow
  amount, inverse height and distance offset, RN 27's `shadow_dist_offset` and `ring_shadow_offset.x`,
  and the whole RN 26 aberration lobe. Any fix that adds an `S` there is wrong.
- The channel splits are correct in all four (tap counts, offsets, rotations, per-channel weights summing
  to exactly 1.0). Do not "clean up" the opposed Bartlett kernel, the opposite row order in the
  aberration, or Android's signed quadrant factor: the fringe axis is deliberately not the lens axis.
  Kit's capture is a **sub-rectangle** centred on the view (`sizeCoefficient`) upstream and the whole page
  here — the one place where "same radius" does not mean "same pixels". Recorded, not a defect.
- No visual judgement is taken by an agent: every gate above is numeric or a written sentence, and the
  developer runs the demo.
