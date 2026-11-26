# Memory model and estimates

The model below is now **calibrated against measurements** for the renderer side;
the per-component decomposition (`A`, `I`, `E`) is still modelled. The measured
point is a minimal 800×600 app on an NVIDIA RTX 2070 Max-Q under Hyprland, release
build (see [measurement.md](measurement.md)).

## The model

With `N` components, `R` runtime/renderer, `A` app state, `S` surface resources,
`E` sandbox overhead, `I` hosted per-client overhead:

```
Standalone:         M = N(R + A + S)
Embedded native:    M = R + N(A + S)
Embedded sandboxed: M = R + N(A + S + E)
Hosted:             M = R + N(A + S + I)
```

Two structural facts still hold:

- Sharing saves `(N-1) × R` in the model — the only term that matters for the
  memory argument.
- Embedded native vs embedded sandboxed differ only by `N × E`.

`E` is the memory price of a WASM guest (T2, or optional depth inside a T3
client). Third-party code does not pay it as an embedded tenant: it is a hosted
client and pays `A + S + I` instead. Which components pay which price is a trust
decision, not a memory one; see [security.md](security.md).

What the measurements change is the **value of `R`**, the fact that **`R` is not
the whole per-process footprint**, and that the *marginal* `R` of an additional
process is lower than the first one's.

## Measured calibration

Using `crates/engines/riode-engine-wgpu/examples/memory_probe.rs` (headless
context + renderer, no UI) and the release `startup_bench` binary, sampled from
`/proc/<pid>/smaps_rollup` at steady state:

| Process | PSS | USS | private clean | private dirty | shared clean |
|---|---|---|---|---|---|
| Empty app (800×600) | 128.1 MB | 111.7 MB | 86.5 MB | 25.2 MB | 48.8 MB |
| Renderer stack only | 95.7 MB | 79.7 MB | 55.8 MB | 23.9 MB | ~16 MB |

Concurrent processes give the **marginal** costs, which are what `(N-1) × R`
needs:

| Pair | First PSS | Second PSS | Sum |
|---|---|---|---|
| Two empty apps | 127.5 MB | 93.1 MB | 220.6 MB |
| Two renderer stacks | 70.3 MB | 104.7 MB | 175.0 MB |

Reading:

- `R` ≈ **80–96 MB PSS**: ~65 MB of wgpu instance/adapter/device initialization
  plus ~13 MB of renderer (4 MB atlas, 8 MB engine-booked GPU, buffers,
  pipelines). The first renderer costs ~96 MB; an additional renderer costs
  ~79–93 MB because driver text pages are already shared.
- `A + S` ≈ **32 MB PSS** for the empty app (app runtime, scene, window/font
  plumbing, surface). GPU is only 8 MB of that; the rest is CPU-side.
- Sampled GPU bytes are **8.0 MB** (4 MB atlas + ~3.7 MB surface textures +
  ~0.3 MB buffers). This is engine-owned memory only; driver VRAM and
  swapchain allocation are not in it.

## Revised decomposition of the 128 MB app

| Bucket | Measured/modelled | Basis |
|---|---|---|
| `R` | 80–96 MB | renderer probe, marginal 79–93 MB |
| `A` | 10–20 MB | app minus renderer, `A` share |
| `S` | 12–20 MB | persistent target + scroll scratch + window/swapchain plumbing |
| Font | 0.9 MB | file-backed, shared |

Mid values: `R`=88, `A`=15, `S`=15 → 118 MB, close to the measured 128 MB PSS
(the remainder is allocator/framework overhead). The original model's 70 MB `R`
and 20/15 split were directionally right; the total was low because it used a
105 MB sum against a measured 128 MB PSS.

## Revised totals

Use PSS, not RSS: RSS (155 MB) counts ~49 MB of shared pages once per process.

Standalone app: 128 MB first, ~93 MB marginal for each additional app (measured
two-app pair). Hosted client: `A + S + I` ≈ 32 MB + `I`. Host: one `R` ≈ 96 MB.

| N | Standalone PSS | Hosted, `I`=5 MB | Saving |
|---|---|---|---|
| 1 | 128 MB | 133 MB | **−5 MB** (hosted loses) |
| 5 | 500 MB | 281 MB | 219 MB (44%) |
| 10 | 965 MB | 466 MB | 499 MB (52%) |
| 30 | 2,825 MB | 1,206 MB | 1,619 MB (57%) |

If `I`=10 MB/client the savings drop to ~43% at N=10 and ~49% at N=30; if `I`=20
they drop to ~31% and ~39%. With `I`=0 the ceiling is ~65%. **`I` is the single
most important unmeasured term.**

Per additional component, the planning number is therefore **~45–65 MB saved**
(`R_marginal − I`), not 70 MB and definitely not the 107 MB USS of the whole app.
For small components (small `A`), the saving is closer to the full 79–93 MB.

## What the measurement invalidates

1. **"USS is exactly what embedding can eliminate."** Wrong. USS includes `A`
   and private clean pages; only the renderer's share is removable. The empty app
   measures 112 MB USS but only ~80 MB of removable renderer footprint.
2. **Using RSS 152 MB as the per-component unit.** Measured steady-state PSS is
   128 MB; RSS double-counts 49 MB of shared pages per process.
3. **`(N-1) × R_single`.** The second process's marginal renderer cost is
   ~79–93 MB, not the first's 96 MB. Use the marginal figure for large `N`.
4. **N=30 identical full apps.** Components are not full 128 MB apps. `R` is
   still paid in full per standalone component, so the per-component saving is
   preserved; what shrinks is the baseline and `A`. The percentage saving for
   tiny components is *higher* (R dominates), not lower.
5. **GPU as a motivation.** 8 MB engine-owned; sharing a device does not shrink
   per-surface VRAM. The 80–96 MB `R` is CPU-side driver/wgpu memory.
6. **Hosted as a memory optimization over embedded native.** The memory formulas
   are the same minus `I`; embedded native is strictly cheaper on memory. The
   reason to ship hosted is fault containment, not bytes.
7. **Hosted at N=1.** The host pays a full `R`; a single hosted app always costs
   more than the standalone app. The break-even is N=2 and only if `I` is small.

## Confidence

- **`R` absolute value: medium.** One GPU/driver/OS. An iGPU, software renderer,
  or another OS can shift the driver share substantially. The two-process
  measurements are noisy (second renderer varied 79–105 MB).
- **`(N-1)` scaling: medium-low.** Measured only at N=2. Shared page accounting
  and driver behaviour at N=10+ are unverified.
- **`I` and `E`: low.** Both are guesses until the transport/WASM runtime exists.
  `I` decides whether the hosted version of the saving survives.
- **Ranking: robust.** Embedded native ≥ hosted on memory; both beat standalone
  for N≥2; the dominance of `R` over `S` means per-surface costs do not change
  the ranking.
