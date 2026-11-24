# Riode DSL and liquid-glass handoff notes

## Correction: `Geo` is logical geometry

The first glass-uniform conversion assumed the renderer `Geo` carried a DPR
field. It does not: `Geo` is a logical-pixel snapshot containing size, resolved
corner radii, and the shape exponent. DPR lives in the renderer's separate
`ElementGeo` uniform. The earlier `geo.dpr` conversion was therefore both a
compile error and a unit-boundary mistake. Effect uniform generation now
receives logical dimensions from the renderer and resolves the group's shape
against that geometry.

## Layout, resize, and scrolling relevant to the demo

- `w="fill"` / `h="fill"` are parent-constrained sizes, not fixed viewport
  measurements. The root therefore follows the window's current layout bounds.
- The demo's color stripe backdrop fills its parent; its glass row is
  absolutely overlaid on that same band. Glass panels have fixed 220×150
  logical dimensions. At the authored 820px window width, the 748px inner width
  (after 36px side padding) accommodates all three panels. Narrower windows
  below 732px total width cannot fit that row without compression or overflow;
  the current demo does not implement a responsive one-/two-column breakpoint.
- `scrollable` is only a clipped viewport when paired with `clip`; scroll
  offsets are transform/scroll invalidations, not layout-size changes.
  Damage planning records scroll shifts with their clip, and the frame carries
  those shifts to the raster path. This demo has no scroll container, so it
  relies on flex layout and window resizing rather than scrolling.
- The composite glass pass snapshots the parent backdrop around the isolated
  group's region. Glass declares depth/frost outsets for that copy; it does not
  change layout bounds. Its shader's texture coordinates remain device-space,
  while SDF settings and radii are logical-space.
- In the WGPU path, `LayerPool` textures are viewport-sized, not cropped per
  group. `BeginLayer` clears the layer target, stamps the group's own surface
  within its region, then descendants draw into that target under the inherited
  clip stack. The group only adds its own clip when `clip=true`. `EndLayer`
  composites under the remaining ancestor scissor.
- There are two separate margins: backdrop-copy margin in
  `scene_pass::execute_begin_layer` (max of 32 device px and effect-declared
  outsets), and composite-quad margin in `command::end_layer` (fixed 32 device
  px for any composite). The latter is not the backdrop sample boundary:
  effect coverage is evaluated per pixel, and the glass SDF is zero-coverage
  outside its silhouette. They must not be conflated when diagnosing a crop.

Run with `cargo run -p liquid_glass`. Human visual inspection remains the
authority for whether resize behavior and the rendered effect look right.
