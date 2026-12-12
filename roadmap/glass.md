# glass.md — the glass ports against their upstream shaders: what still differs, and what the demo cannot show

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Ports: `synthesis/wgpu/{android/lens, liquid-glass-kit/glass, react-native-26/glass,
react-native-27/glass, glassen/glass, react-native-scroll-edge/glass}.wgsl`, each `include_str!`ed by
its `examples/liquid_glass_lab/labs/*.rs` lab.
Upstreams: `synthesis/` and `liquid/`; the allowed-deviation list is `synthesis/wgpu/README.md`, and
anything outside it is a finding. Ids (A/K/N/M/S/C/X) are the audit's own, so the worked arithmetic stays
findable in `glass-shaders-findings.md` until that file is retired.

## Reverified 2026-12-17: four items landed, one was mis-stated, one gap opened

The port list is now six stages: glassen and `scroll_edge` joined it, and the Android file lost
three findings to one commit. What this pass changed, so the next reader does not re-derive it:

- **A1, A2, A6 landed** (`7829687a`). The refraction gradient is normalised as
  `Refraction.agsl:54` has it, the rim re-derives its own field as `DefaultHighlight.agsl:40` has
  it, and the rim is upstream's constant `width` stroke rather than a ramp with a device-px floor.
  Pinned by `the_lens_displaces_by_its_amount_and_not_twice_it`, whose two halves are the two
  answers a marker at 140..150 gives behind a card whose rim is at 120: x = 120 when the gradient is
  unit, 123..125 when it is not. The probe was re-run against the old shader and fails there.
- **A3 landed** (`765fd340`). `ad_backdrop` encodes around `ad_vibrancy` and decodes back, so the
  saturation matrix runs where Skia fitted it, and the body declares `EncodedBody`. The gate is an
  identity: a card over one flat colour returns the matrix applied to the input byte, and over
  `0x993366` the linear-light answer `(174, 0, 107)` is *also* computed, so the probe fails as blind
  if the two ever meet.
- **G1b was wrong as written** and is rewritten: the pass inverts a strip *inside* its own box, not
  white outside it. The old text sent the next reader to the silhouette; the re-measurement is in
  the item.
- **K1 was wrong as written** too, and the corrected finding is sharper: Kit scales its displacement
  by `capture_size()`, i.e. by its own reach, where upstream uses the view.
- **New gap**: `reach_calibration` still enumerates four ports, so the two stages added yesterday
  declare reaches nothing has measured — and glassen is the first stage here that paints outside
  its box, which the harness has no arm for.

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
| liquid-glass-react-native | macOS **26**, macOS **27**, and **`scroll_edge`** (`ios/ScrollEdge.metal`, `src/scroll_edge.glsl`) | `mac26.rs`, `mac27.rs`, `scroll_edge.rs` ✓ |
| glassen (new, npm) | one shader, light/dark × refraction / dispersion / shadow / highlights | `glassen.rs` ✓ (light, every control at its default) |

The RN repo also carries `backends/{d3d11,vulkan}` — the same two optics in HLSL and Vulkan GLSL. That
is a *translation*, not a third mode: one line in `synthesis/README.md`, not a port.

- [ ] 🧭 **G1 — glassen's *modes*, now that its port is in the lab.** The port
  (`synthesis/wgpu/glassen/glass.wgsl`) and its lab (`labs/glassen.rs`) landed 2026-12-17, transcribed
  statement for statement from `www/goo/orb.glsl.js`; what the lab shows is one card of each size with
  the light appearance, set to the refraction (`100`) and dispersion (`12`) the reference's own page
  was asked for — not its defaults, which are `190` and `4`. The other half of the source is its
  *controls*: `appearance(dark, refraction, dispersion, shadow, highlights)` is four bounded numbers
  and one flag, so glassen is the one source here whose modes are all slot values.
  - Why: the table below claims "light/dark × refraction / dispersion / shadow / highlights" and the lab
    can only show one point of that space. The dark set is not a tint change — it moves the shadow alpha
    from `0.12` to `0.0`, the ring from `0.12` to `0.24`, the shadow scale from `180` to `240`, the
    diffuse amount from `0.008` to `0.018` and the shine from `0.4` to `1.0`, i.e. a different material.
  - Where: `labs/glassen.rs`'s constants become lanes, and `labs/mod.rs` gives the lab its mode enum
    (this is G3's mechanism; glassen is the source it pays off on first).
  - Gate: the lab switches light↔dark and two control extremes without a recompile.
  - **The four controls landed 2026-12-09** as `glassen=(refraction, dispersion, shadow,
    highlights)`, taken from the reference's own option table now that its site is reachable:
    `refraction` default `190` clamped `0..=350`, `dispersion` `4` clamped `0..=12`, `shadow` `1`
    clamped `0..=2`, `highlights` `1` clamped `0..=3`. The door carries the *controls*, not the lanes:
    `refraction` is `P[0].w` and `dispersion` is `P[1].x` outright, `shadow` multiplies the shadow
    pair (`P[1].y`, `P[2].x`) and `highlights` the specular pair (`P[2].w`, `P[3].x`). The clamps are
    applied in the port, because the reference refuses to draw outside them and a card showing
    `refraction = 1000` would be showing something the reference cannot. The cards keep drawing the
    *setting* the demo was built at (`100 / 12`), which is not the reference's default (`190 / 4`) —
    the earlier note here said the lab raised `100` above a default of `100`, and that was wrong.
    What is still owed is the appearance flag: `dark` is not a tint but five other material constants,
    and `IntoProp` carries no `bool` inside a tuple, so it needs either a second prop or the mode
    enum G3 wants. `tests/uniform_lanes.rs` pins the mapping, the multipliers and the clamps.
  - Not ported, and stated in the shader header: `orbContentCoverage` (the contained-source plume) and
    the CRT/ASCII decorators. Neither has a host in this lab, and both are `PREPARE`-side, not optics.
  - Missing piece: `synthesis/glassen/README.md`, the phase-by-phase analysis the other four have.

- [ ] 🐛 **G1b — glassen's strip renders inverted, and the record of it was wrong.** Reverified
  2026-12-17 against `render_probe`'s plausible-panel scene: a 12 px black strip on the page (at
  x 240..246) comes back through the glassen card as **black at 238, white at 243, black at 250** on
  row 160 — the inverse of the page around it. As first written this item said the pass painted
  white "outside the element box"; the box spans 120..360, so that strip is *inside* it and the
  finding is the opposite: the face inverts where it should be sharp.
  - Why: an inverted strip is not a material. The orb's own bend does not explain it either — its
    profile only vanishes 100 core px in, the inscribed circle's radius is `min(half) = 80`, so the
    centre carries a ~5 px displacement and *that* is glassen behaving as glassen. Five pixels does
    not turn a 6 px strip inside out.
  - Where: `synthesis/wgpu/glassen/glass.wgsl` — the coverage→alpha tail, and the seven-tap
    `glassen_spectrum` that averages across the strip; `labs/glassen.rs`'s inscribed-circle mapping.
  - Gate: the same scene, asserting the strip's three pixels against the page they came from.
  - **Re-observed in the running demo, 2026-12-17:** the glassen card was **cropped** rather than
    filling its box, and the text inside it **shrank**. Both were the engine, not the port —
    `ElementGeoFrame` filled two lanes (the shape's box and the composite's source rect) with whichever
    rect the call site held, which is identical until some paint declares an outward reach. glassen is
    the first stage in the lab to declare one (the ring shadow's 108 px painting outset), so it was the
    first to draw through a source rect stated as the box: it read the top-left fraction of a
    region-sized target, scaled by its own outset. Fixed in `4a6c62f6` — one constructor,
    `ElementGeoFrame::for_paint(quad, node)`, derives every lane from the rect that means it, and the
    layer path threads both. **The port is untouched and the fix is unverified visually**: the card is
    back in `examples/liquid_glass_lab/view.rs`, so the strip probe below and the demo are the gates.
  - The `stale SignalId` panic from the same demo was never glassen's: it takes a hot-reload and a
    signal read after the commit, at any card count, and it is fixed separately in `cbe96908` — a
    generation-based sweep disposed the state a live instance had just recalled, once for a raw
    signal and once more for a hook that files a *cell* of them (`Animated`, a transition, a flip, a
    scroll). The sweep now follows hook state, which is the liveness record.

- [ ] 🧭 **G3 — the lab has no mode selector.** One lab per *source* means the modes inside a source are
    unaudited, which is exactly how `scroll_edge` went missing. Every source gets its modes in one lab,
    switchable at runtime, so a divergence is a click rather than a re-read of the audit.
  - Where: `examples/liquid_glass_lab/labs/mod.rs` (one `Lab` per source, a mode enum per lab), the
    appearance slots of each port where the modes are parameterised.
  - Gate: each source's modes cycle in one lab and the geometry/optics tests run per mode.

## Refraction and lens geometry

- [ ] 🐛 **K1 — Kit scales its refraction by the capture *region*, where upstream uses the view.**
  `glass.wgsl:299` sets `dims = capture_size()` and `:300` builds
  `offset = -normal * edge_shift * 0.05 * aspect * dims`. Upstream's `resolution` is the view's
  extent; `capture_size()` is the capture *region*'s — the element grown by the reach and snapped
  (`layer_ops/spec.rs`). The comment two lines above says "the capture is the whole surface" and the
  code asks the capture, which is the confusion N4 was, in the one file that got N4 right.
  - Why: a displacement is a length in the view's px. Made a function of the region, it is a function
    of the pass's own reach: Kit declares 87 px, so a 100 px card is rendered through a 274 px
    "view" and displaces at 57 % of upstream's rate, while a card as large as the surface is within
    4 % — which is why the demo, whose cards are large, does not show it.
  - Where: `synthesis/wgpu/liquid-glass-kit/glass.wgsl:299`; `geo.surface_w/surface_h` is the fact,
    and `:266` already reads it for the aspect term of the same expression.
  - Gate: a marker behind a card much smaller than the surface in a fixed 480×320 frame; its
    appearance must not move when the card's size changes. `REACH` stays as it is —
    `1414·edgeShift·0.05` is the peak either way.

- [ ] 🐛 **K2 — Kit's Fresnel and glare bands use the device height.** Upstream uses `logicalResolution.y`;
  the port uses `resolution.y` at three sites (`glass.wgsl:280/308/327` against upstream
  `metal:455/484/504`). The SDF value is DPR-invariant as a function of logical position, so
  `shapeDistance · resolution.y` is a depth in device px where upstream's is in points.
  - Why: measured on a 200x150 card at dpr 2, the Fresnel band ends 29.4 logical px in upstream and 14.7
    in the port; the glare band 4.59 vs 2.29. `fresnelIntensity` is 0 in the lab, but the lane is live.
  - Where: same file; `kit_primary_shape` is the only consumer of the height argument.
  - Gate: a probe reading the band's extent in logical px is dpr-invariant at 1, 2 and 3.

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

- [ ] 📊 **The reach harness is blind, and two ports are outside it anyway.** Two facts, measured
  2026-12-17, that together mean *no* declared reach in this lab is currently verified:
  1. `reach_calibration` fails its own sensitivity control. `every_shipped_port_declares_the_reach_it_needs`
     panics with "the harness has gone blind on 160x120: a pass that reads 20 px outward measured 0 px",
     so its `Tap` arm can no longer tell a reach too small from one that is merely generous. It fails
     the same way on the pre-2026-12-17 shaders, so this is not a port change: either the capture region
     stopped being limited by the declared inset (which would make each port's recording meaningless
     rather than wrong) or the fixture's 6 px stripe page no longer reaches the tap. **Narrowed the same
     day, without a fix:** the fixture still puts a 160×120 card at (250,230) on a 900×700 surface, so a
     20 px tap is nowhere near the card edge and the stripes are there to be crossed — what is left is
     the *slot*. `frame()` paints the magenta history at `HISTORY_REACH = 800` and then the measured arm
     at the declared inset, and if the two land in different pooled snapshots the measured arm reads a
     stale stripes snapshot instead of magenta: identical to the oracle, for the wrong reason. The next
     step is to assert which slot each draw landed in, not to touch the ports. The recorded table
     in `main.rs`'s own doc comment is therefore unverified, and the numbers in this file's "Decisions
     that bind" inherit that.
  2. The harness enumerates four ports (`LabAndroid`, `LabKit`, `LabMac26`, `LabMac27`); the two stages
     added on 2026-12-17 are not in it. glassen declares `(190 + 4 + 8) · dpr` of sampling inset and
     108 px of *painting* outset, scroll_edge `3 · (70 · 0.5)` — numbers someone typed.
  - Why: this is the only instrument that can separate "reads the slot's history" from "declares slack",
    and it is currently returning its own blindness. Fixing the control comes before adding arms.
  - Where: `examples/liquid_glass_lab/tests/reach_calibration/{main,ports,harness}.rs`.
  - Gate: the `Tap` control measures 20 px again, then all six ports are in the table at both card
    sizes with their declared numbers confirmed or re-recorded, and glassen gets a *painting* arm.

## Declarations — the documents that are audited instead of the code

- [PENDING] 🧭 **The deviation list is not in the repository.** `synthesis/wgpu/README.md` is the
  document X1 says an auditor is told to trust, and `.gitignore:92` (`synthesis/wgpu/**/*.md`) excludes
  it: the rewrite landed in the working tree only, so no commit carries it, no reviewer sees it, and a
  fresh clone does not have it. Its siblings are ignored for a reason (`synthesis/AndroidLiquidGlass/`
  and friends are upstream clones with their own licences), but this file is *ours* and it is a spec.
  - Why: a document that is not in the tree cannot be reviewed against the shaders it describes, which
    is how its claims got six revisions stale in the first place.
  - Where: `.gitignore:92` — the owner's call, since un-ignoring a directory rule can drag the clones in
    with it; the narrow form is a negation for `synthesis/wgpu/*.md` and `synthesis/wgpu/*/*.wgsl`'s
    sibling headers.
  - Gate: `git ls-files synthesis/wgpu` lists the README, and a fresh clone's auditor can read it.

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
  - **Narrowed 2026-12-19:** `synthesis/wgpu/README.md`'s "What is not here" now lists all four
    Android host effects and Kit's SwiftUI `shadowView`, so the *record* half is done and what is left
    is the decision itself.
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
- [ ] 🐛 **N6 — RN 26's shape merge is absent.** `uExtraCount`, `uShape2..4`, `uMergeK` and `smoothUnion`
  (`liquid_glass.glsl:367-376`, `:761-770`) have no lane and no body. Inert at `uExtraCount = 0`, but the
  README lists `smoothUnion` under Verbatim and the "not ported" list omits it. Latent cap: one shape per
  element.
- [ ] 🐛 **The recipe's remaining swaps, stated once.** X1 rewrote the README's deviation list on
  2026-12-17, so the *engineering* claims are now checkable and the two it used to get wrong
  (`fresnelIntensity` 0.35, `smoothUnion`/`blurRamp*` claimed as verbatim) are corrected. What is
  still missing is the *value* list: RN 26 and 27 run `preset('clear')` matrices and their own
  `blurRadius`, 27 writes `key_fill.amount = 0.0` where `preset('macos27')` sets 0.7
  (`params.ts:158`), and its `holding_tone_opacity` is 0, so the "SDR holding tone" the file
  credits as ported never executes (M5). Android's `DISPERSION = 0.0` and Kit's `TINT`
  substitution are already stated where they are set.
  - Why: "the demo disagrees with the reference" is a choice only if it is written down as one.
  - **Re-read 2026-12-19:** the README still has no value table, and it now contradicts the labs in
    three places — `:315` says the ports run `defaultParams()` unchanged while `labs/mac26.rs` runs
    `preset('clear')`; `:327` says "key fill 0.7" while `labs/mac27.rs:41` writes 0.0; `:322` credits
    the holding tone as verbatim while the lane is zero. Both labs also run `blurRadius: 10` against
    `params.ts`'s 28.
  - Where: `synthesis/wgpu/README.md` (one table), `labs/{mac26,mac27}.rs` (the comments that
    already admit it).
  - Gate: every lane the Rust writes has either upstream's value or a line saying why not.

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
