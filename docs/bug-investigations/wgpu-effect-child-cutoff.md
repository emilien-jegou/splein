# WGPU effect-layer child cutoff

## Fixed and regression-tested

Initial isolation showed that the cutoff persisted with effect stages disabled
but disappeared when the effect compositor was bypassed. It also remained
with exact texel fetches and replacement writes, ruling out the individual
effect stages, filtered source sampling, and effect-pipeline blending.

### Stale ortho uniform buffer after resize

`create_effect_pipeline` creates and caches a geo bind group referencing the
renderer’s `ortho_buf`. WGPU bind groups retain the buffer allocation bound at
creation; replacing the renderer’s `ortho_buf` and `ortho_bg` on resize did not
retarget cached effect bind groups. The ordinary layer-composite pipeline uses
the updated `ortho_bg`. This explains why bypassing effects removes the bug
and why both glass and opacity are affected.

For the height-only repro, the cached effect group keeps ortho height 520
while the new render target height is 220. For a vertex at device coordinate
`y`, the effect vertex shader computes `ndc_y = 1 - 2*y/520`. The 220px
viewport maps this back to framebuffer coordinate `y' = y*(220/520)`, so the
composite quad is vertically compressed and the child appears cropped.

`WgpuRenderer::resize` now preserves the ortho buffer allocation and clears
the upload shadow. The next frame's normal uniform upload writes the new
viewport dimensions into the same buffer, visible to all cached bind groups.
Glass and opacity were visually confirmed fixed at the exact resize.

**Do not repeat:** testing only the glass mask, the scissor overlay, or
disabling effects. Those have already localized the issue to effect
compositing.

## Reproduction

- App: `liquid_glass`
- Keep the window floating (`Forcefloat` title prefix).
- Resize height only, exactly **820×520 → 820×220**.
- Run with `RIODE_TRACE_FRAME=1`.
- The bounded harness is `scripts/liquid-glass-vertical-trace.sh`; it
  verifies the initial and resized dimensions and closes the demo on exit.
  It identifies the window by `initialTitle` and terminates its client PID
  during cleanup, including after the visible title changes. Set
  `RIODE_TRACE_HOLD_SECONDS` to leave the diagnostic window open briefly;
  cleanup still runs afterward.

## Established evidence

- Scissor diagnostics and the translucent green overlay showed that the
  effective layer scissor is correctly clipped to the viewport. The child
  glyph operations use the full viewport scissor.
- At 820×220, a glass layer has region `(36, 122.4, 220, 150)`, target
  `820×220`, and the expected viewport-clipped paint scissor
  `(36, 122, 220, 98)`. The opacity layer is similarly positioned at x=300.
- `RIODE_DEBUG_BYPASS_EFFECT=1` removes the cutoff, but also removes effects.
  The user confirmed the bug affects opacity as well as glass.
- `RIODE_DEBUG_EFFECT_VIEW=glass` still showed the cutoff on the first two
  boxes. The first box's child text disappearing in this view is expected:
  this diagnostic returns glass output only, not the child layer.
- `RIODE_DEBUG_EFFECT_VIEW=source` skipped all effect-stage functions while
  retaining the effect compositor's source sampling and alpha blend. The
  user confirmed the cutoff **remained**. This rules out a glass-only mask
  or opacity-stage-only explanation.
- `RIODE_DEBUG_EFFECT_VIEW=texel` skips effect stages and uses `textureLoad`
  for exact source texels while retaining the effect pass and blend state.
  The user confirmed the cutoff **remained**, ruling out filtered source
  sampling as the cause.
- The temporary shader/debug environment controls used during investigation
  have been removed; the reusable resize harness and regression test remain.

## Regression coverage

`crates/engines/riode-engine-wgpu/tests/effect_resize_regression.rs` warms an
opacity effect pipeline at 820×520, resizes to 820×220, and checks a pixel
inside the expected post-resize effect quad. The test passes with the fix and
fails with the old buffer replacement (the pixel is transparent), guarding
the cached-bind-group resource identity invariant.
