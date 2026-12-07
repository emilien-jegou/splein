# The largest open tasks, as code

Eight items from `roadmap/`, each as the code it writes today and the code it writes when done.
Sizes are measured on the tree, not estimated. Items 1, 4, 5 and 6 are Rust inside the framework;
items 2, 3 and 7 change what an app writes, and those show the DSL. Item 8 is one edit that cannot
be verified from an agent session.

## 1. The paint ABI leaves core (`architecture.md`, priority 4)

Core owns a shader dialect: 36 `impl Pass for` blocks, 41 `wgsl()` definitions. "Backend-neutral"
is then a claim about the dependency graph only.

```rust
// before — crates/core/riode-core/src/foundation/pass.rs:157
pub trait Pass: 'static {
    fn wgsl(&self) -> &'static str;
    fn uniform_size(&self) -> usize;
    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]);
}
```

```rust
// after — core declares what a pass IS; the engine supplies what it compiles to.
// crates/core/riode-core/src/foundation/pass.rs
pub trait PaintStage: 'static {
    fn params(&self) -> StageParams;      // CPU-side, backend-neutral
    fn write(&self, geo: &Geo, out: &mut [u8]);
}
```

```rust
// after — the WGSL is the wgpu backend's, so the pass's shader is an impl beside it.
// crates/engines/riode-engine-wgpu/src/stage/solid.rs
impl StageCodegen for Solid {
    fn wgsl(&self) -> &'static str { SOLID_WGSL }
    fn uniform_size(&self) -> usize { 16 }
}
```

Nothing an app writes changes. What changes is that `grep -rn "wgsl\|uniform_size\|write_uniforms"
crates/core/riode-core/src` returns nothing, which is the gate.

## 2. The frame learns to use a pool (`architecture.md` ⚡)

Every pass runs on the caller's thread, and the compile pass holds `&mut` on the arena while it
lowers. `runtime/frame.rs::run_frame_passes` is one 174-line body because of it.

```rust
// before — runtime/frame.rs:244: the compile is one call, on this thread, borrowing the arena mutably.
CompileResult::compile(
    &mut scheduler.arena,
    root,
    scene,
    frame_damage,
    CompileView { viewport, resize_window },
)
```

```rust
// after — the read is separated from the write, so the lowering half can be dispatched.
// (shape, not shipped code: the item is gated on a frame-profile number first)
let plan = LoweringPlan::read(&scheduler.arena, root, frame_damage);
pool.scope(|scope| {
    for chunk in plan.fresh_chunks() {
        scope.spawn(|| lower_chunk(chunk, &plan));
    }
});
scene.commit(plan.finish());
```

This is also what un-defers `ContentId` (`architecture.md`, `[!]`): an address-keyed cache is
sound only while the key holder retains the payload on one thread.

## 3. The wayland toolkit crate (`toolkit-system.md`, priority 9)

`crates/toolkit/riode-toolkit-wayland` does not exist, so a bar cannot place a layer surface. What
exists is the platform runner doing it by hand, one pointer at a time:

```rust
// before — the only way to build a layer surface: platform code, below the facade.
// crates/platforms/riode-platform-wayland/src/surface_target.rs:60
pub unsafe fn wayland_surface_target(
    surface: NonNull<std::ffi::c_void>,
    display: NonNull<std::ffi::c_void>,
) -> wgpu::SurfaceTarget<'static> { … }
```

```rust
// after — the call site the crate exists to make possible (the seam names these hooks; the
// spelling is not shipped API yet).
let outputs = use_outputs();                       // output tracking, fractional scale
let idle = use_idle_pair();                        // idle inhibit + timeout

view! {
    <layer_surface namespace="bar" anchor={Anchors::TOP} height={bar.height(outputs.primary())}>
        <row gap=8>
            <for each={outputs.list()}>
                <output_chip />
            </for>
            <g on:click={move |_| idle.inhibit(Idle::WhileVisible)}>"stay lit"</g>
        </row>
    </layer_surface>
}
```

Order inside the milestone, per the file: connection, registry, output tracking, fractional scale,
layer surface, toplevels, idle pair, capture, background effect, popup positioner, data device.

## 4. Closing core's module tree (`architecture.md`)

16 `pub mod` at core's root (13 more in `riode-elements`, 4 in `riode-primitives`), and 285 files
name `riode_core::…`, so every module path is public API whether or not it was meant to be.

```rust
// before — crates/core/riode-core/src/lib.rs
pub mod a11y;
pub mod anim;
pub mod dsl;
pub mod foundation;
pub mod layout;
pub mod prelude;
pub mod reactive;
pub mod render;
pub mod runtime;
pub mod scene;
pub mod tree;
// … 16 in total, the engine already sitting at `mod` + a curated `pub use`
```

```rust
// after — the tree is closed, and the surface is enumerated.
mod a11y;
mod anim;
mod dsl;
mod foundation;
mod layout;
mod prelude;
mod reactive;
mod render;
mod runtime;
mod scene;
mod tree;

pub use a11y::{Accessibility, Role};
pub use foundation::{Clip, ClipAxes, Color, Point, Px, ResolvedRect};
pub use layout::{forget, transaction};
pub use reactive::use_signal;
pub use runtime::{Engine, FrameDiagnostics};
pub use tree::NodeId;
```

```rust
// consumer before — a submodule path, which is public only because `pub mod` made every path
// public, so every internal refactor has to keep it valid.
use riode::foundation::geometry::Point;

// consumer after — the enumerated name, and an import the compiler checks against the list.
use riode::foundation::Point;
```

## 5. Splitting the macro crate (`dsl.md`, priority 8)

8258 lines in one proc-macro crate, holding two unrelated jobs: property grammars and the RSX view
expander.

```rust
// before — crates/core/riode-elements/macros/src/lib.rs
mod engine;        // the RSX expander: ast, children, for_node, if_branches, match_node, spread
mod grammar;       // property grammars
mod holes;
mod schema;
mod primitives { pub(crate) mod attr; pub(crate) mod value_parser; }
mod props_bundle;
mod view_props;

#[proc_macro] pub fn view(tokens: TokenStream) -> TokenStream { … }
#[proc_macro] pub fn parse_prop(tokens: TokenStream) -> TokenStream { … }
```

```rust
// after — two crates, one entry point each, and the existing door re-exports both.
// riode-prop-macros: grammar, holes, schema, primitives/{attr,value_parser}, props_bundle
// riode-view-macros: engine/, view_props, leaf_element, bundle_*

#[proc_macro] pub fn parse_prop(tokens: TokenStream) -> TokenStream { … }  // prop crate
#[proc_macro] pub fn view(tokens: TokenStream) -> TokenStream { … }        // view crate
```

```rust
// app code — before = after
view! {
    <col gap=8 shadow="0 8 24 #00000040">
        "hello"
    </col>
}
```

## 6. The metrics sink (`architecture.md`)

The nine `RIODE_*` dials are a `RenderOptions` value now; the counters are still process statics, so
two renderers in one process cannot be told apart and tests step on each other.

```rust
// before — engines/riode-engine-wgpu/src/report.rs:93
static PROCESS_GPU_BYTES: AtomicU64 = AtomicU64::new(0);

impl GpuAllocation {
    pub(crate) fn texture(bytes: u64) -> Self {
        PROCESS_GPU_BYTES.fetch_add(bytes, Ordering::Relaxed);
        PROCESS_TEXTURES.fetch_add(1, Ordering::Relaxed);
        Self { object: GpuObject::Texture, bytes }
    }
}
```

```rust
// after — the meter is the owner, and an allocation holds the one it charges.
pub(crate) struct GpuAllocation {
    meter: Arc<GpuMeter>,
    object: GpuObject,
    bytes: u64,
}

impl GpuAllocation {
    pub(crate) fn texture(meter: &Arc<GpuMeter>, bytes: u64) -> Self {
        meter.gpu_bytes.fetch_add(bytes, Ordering::Relaxed);
        meter.textures.fetch_add(1, Ordering::Relaxed);
        Self { meter: Arc::clone(meter), object: GpuObject::Texture, bytes }
    }
}
```

16 `GpuAllocation` sites, plus `INSTANCE_LOCK` in `context.rs:85` and two unattributed counters
(`glyph/analytic.rs:682`, `renderer/encode_census.rs:139`). The gate is two renderers in one process
reporting independent totals.

## 7. `Sheet` (`scroll.md`, priority 5)

`VirtualTable` windows both axes but has no header band and no frozen column prefix, and a `<for>`
per row cannot keep a band aligned to a column track. This is the demo as it stands:

```rust
// before — examples/scroll_demo/rows.rs:118
<ScrollView width="fill" height="fill" axis={ScrollAxes::BOTH} handle={handle}>
    <VirtualTable
        len_rows={logical_rows}
        len_cols={WIDE_ROW_COLS}
        rows={ScrollTrack::uniform(VIRTUAL_ROW_HEIGHT)}
        cols={ScrollTrack::uniform(WIDE_ROW_W / WIDE_ROW_COLS as f32)}
        cell={|r, c| view! { <VTableCell row=r col=c /> }}
    />
</ScrollView>
```

```rust
// after — one component owns the band, the frozen prefix and the body, all from `area.offset`.
// (the gate's shape: a 10⁶-row × 16 384-column sheet, band and body on the same frame)
<Sheet
    area={area}
    rows={ScrollTrack::uniform(VIRTUAL_ROW_HEIGHT)}
    cols={ScrollTrack::uniform(CELL_W)}
    header={|c| view! { <HeaderCell col=c /> }}
    frozen={1}
    cell={|r, c| view! { <VTableCell row=r col=c /> }}
/>
```

## 8. H10 — the surface target is `wgpu`-typed (`audit.md`, priority 1)

The engine's target door takes a wgpu type, so the platform crate links wgpu to hand it a handle
pair — one more crate tracking wgpu's major version.

```rust
// before — engines/riode-engine-wgpu/src/context.rs:490
pub async fn init_target(
    target: impl Into<wgpu::SurfaceTarget<'static>>,
    extent: Extent,
    options: RenderOptions,
) -> Result<Self, String>
```

```rust
// after — the neutral description crosses the seam; the conversion happens inside the backend.
pub enum RenderTargetDesc {
    RawHandles { display: NonNull<c_void>, window: NonNull<c_void> },
    Owned(Box<dyn HasDisplayHandle + HasWindowHandle>),
}

pub async fn init_target(
    target: RenderTargetDesc,
    extent: Extent,
    options: RenderOptions,
) -> Result<Self, String>
```

The platform crate then writes no `wgpu::` at all:

```rust
// before — surface_target.rs returns a wgpu type.
pub unsafe fn wayland_surface_target(surface, display) -> wgpu::SurfaceTarget<'static> { … }

// after — it returns the handles it already owns.
pub unsafe fn wayland_target(surface, display) -> RenderTargetDesc {
    RenderTargetDesc::RawHandles { display, window: surface }
}
```

Blocked, not sized: the crate is `exclude`d from the workspace and an agent session cannot build it
(the `cc` wrapper resolves to clang out of the harness's `_internal` directory, whose libstdc++ is
too old). The edit is small; the verification is the developer's.

## Not in this file

- D2's step 2 (the `ResolvedRect` extent becoming a `Px`) is **dropped**, owner's call 2026-12-07:
  `pub width: Px, pub height: Px` spends `.get()` on every read to buy a clamp no reader can
  observe. A clamp that matters belongs to the engine's frame arithmetic, where the numbers are
  produced. The reasoning is recorded in `roadmap/audit-defensive.md` under deliberate exceptions;
  its step 1 (the per-axis `ClipSpan` walk) landed and stays.

- `glass-renderer.md` is parked (owner's call, 2026-12-07) except the wgpu 31 bump, which is an API
  break rather than a performance claim.
- `architecture-text.md`'s Phases 1–7 are conditional on Phase 0, which is "capture a baseline" —
  there is no before/after to write until that number exists.
