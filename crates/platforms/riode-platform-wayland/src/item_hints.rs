// Single responsibility: `riode_item_v1` client plumbing for islands.
//
// Binds the plugin's hint manager, mints one item object per island
// surface, and uploads the per-commit stage + shape hints (the *what* +
// where it draws). Double-buffered: requests apply on the island
// surface's next commit, which for a top-level layer surface is its own
// commit.
//
// Nothing here knows what a stage *means*. A stage is a shader module the
// engine composed, the data that module reads, and the device-space rect
// its absolute reads are relative to; the plugin compiles the module and
// draws it. That is the whole coupling: this crate never names glass,
// blur, shadow or a material, so a change of look is a change of module.
//
// Client code is generated at compile time from
// `protocols/riode-item-v1.xml` (a copy of the plugin's protocol; keep
// the two in sync) via the `wayland-scanner` proc-macro — no codegen
// binary needed.
//
// Embedder contract: the event-loop `State` must implement
// `Dispatch<RiodeItemManagerV1, ()>` — a MANUAL empty impl, because the
// manager sends a `finished` event and `delegate_noop!` traps any received
// event — and `Dispatch<RiodeItemV1, ()>` (no events; `delegate_noop!` is
// fine).

pub mod generated {
    #![allow(dead_code, non_camel_case_types, unused_unsafe, unused_variables)]
    #![allow(non_upper_case_globals, non_snake_case, unused_imports)]
    #![allow(missing_docs, clippy::all)]

    pub mod client {
        //! Client-side API of the riode_item_v1 protocol.
        use wayland_client;
        use wayland_client::protocol::*;

        pub mod __interfaces {
            use wayland_client::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/riode-item-v1.xml");
        }
        use self::__interfaces::*;

        wayland_scanner::generate_client_code!("protocols/riode-item-v1.xml");
    }
}

pub use generated::client::riode_item_manager_v1::RiodeItemManagerV1;
pub use generated::client::riode_item_v1::RiodeItemV1;

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Dispatch, QueueHandle};

/// Bind the item-hint manager, accepting versions 2 through 4.
///
/// Version 4 is the stage channel; 2 and 3 predate it and cannot carry a
/// stage, so a caller that needs one checks [`RiodeItemV1::version`]. Fails
/// when the riode-glass plugin isn't loaded, or speaks only v1 — the caller
/// keeps running without hints, same as a missing manager. There is
/// deliberately no v1 fallback: the preset-name channel is dead.
pub fn bind_item_manager<State>(
    globals: &GlobalList,
    qh: &QueueHandle<State>,
) -> Result<RiodeItemManagerV1, BindError>
where
    State: Dispatch<RiodeItemManagerV1, ()> + 'static,
{
    globals.bind(qh, 2..=4, ())
}

/// Mint one item object for an island surface. At most one active item per
/// surface (the protocol raises `item_exists` otherwise).
pub fn item_for_surface<State>(
    manager: &RiodeItemManagerV1,
    qh: &QueueHandle<State>,
    surface: &WlSurface,
) -> RiodeItemV1
where
    State: Dispatch<RiodeItemV1, ()> + 'static,
{
    manager.get_item(surface, qh, ())
}

/// Which backdrop a stage's module reads.
///
/// Mirrors the protocol's `backdrop_need` enum. A stage that reads none still names one: the
/// value is what tells the plugin which snapshot to bind, and binding the wrong one is a visual
/// difference, not an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackdropNeed {
    /// The module reads no backdrop texture.
    None,
    /// The module reads the unblurred parent snapshot.
    Sharp,
    /// The module reads the frame-blurred snapshot.
    Blurred,
}

impl BackdropNeed {
    /// The wire value.
    #[must_use]
    pub fn id(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Sharp => 1,
            Self::Blurred => 2,
        }
    }
}

/// One stage, exactly as the wire carries it: a module, its data, and where its absolute reads
/// are relative to.
///
/// Borrowed rather than owned because the caller re-sends it every commit and the bytes come from
/// the composer; nothing is copied here beyond the protocol's own buffers.
pub struct Stage<'a> {
    /// Absolute position in the layer's stage stack, bottom to top.
    pub stack_index: i32,
    /// The complete WGSL module, verbatim from the composer.
    pub wgsl: &'a str,
    /// The module's uniform block, little-endian f32, whole vec4s.
    pub uniforms: &'a [u8],
    /// The `ElementGeo` lanes, in the order the struct declares them.
    pub geo: &'a [f32],
    /// Device-space region of the parent snapshot: `[x, y, width, height]`.
    pub capture: [f64; 4],
    /// That snapshot's texels per device pixel.
    pub capture_ratio: f64,
    /// Which snapshot the module reads.
    pub backdrop: BackdropNeed,
    /// The `read_blurred` sigma, device px. Ignored for any other need.
    pub backdrop_sigma: f64,
}

/// Upload one island's stage. Idempotent: the pending stage is overwritten, and a duplicate index
/// replaces the earlier one, so a restated stage can never stack.
///
/// The whole payload is forwarded as the caller built it: this function interprets nothing, which
/// is what keeps the two sides free to change their modules without a protocol revision.
pub fn upload_stage(item: &RiodeItemV1, stage: &Stage<'_>) {
    item.set_stage(
        stage.stack_index,
        stage.wgsl.to_owned(),
        stage.uniforms.to_vec(),
        riode_stage_lanes(stage.geo),
        stage.capture[0],
        stage.capture[1],
        stage.capture[2],
        stage.capture[3],
        stage.capture_ratio,
        wire_backdrop(stage.backdrop),
        stage.backdrop_sigma,
    );
}

/// Drops every pending stage, then sends one per entry: the stack a commit carries is exactly
/// the stack the caller holds, so a shrinking stack cannot leak a stage across commits.
pub fn upload_stage_stack(item: &RiodeItemV1, stages: &[Stage<'_>]) {
    item.clear_stages();
    for stage in stages {
        upload_stage(item, stage);
    }
}

/// Our name for the snapshot, as the generated protocol enum spells it.
fn wire_backdrop(need: BackdropNeed) -> generated::client::riode_item_v1::BackdropNeed {
    use generated::client::riode_item_v1::BackdropNeed as Wire;
    match need {
        BackdropNeed::None => Wire::None,
        BackdropNeed::Sharp => Wire::ReadSharp,
        BackdropNeed::Blurred => Wire::ReadBlurred,
    }
}

/// The lane array as the protocol's `array` argument wants it: little-endian f32 bytes.
fn riode_stage_lanes(lanes: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(lanes.len() * 4);
    for lane in lanes {
        bytes.extend_from_slice(&lane.to_le_bytes());
    }
    bytes
}

/// Upload one island's shape hint. Idempotent: sending the same values
/// every commit is harmless (pending state is simply overwritten).
///
/// `rect` and `radii` are island-surface-local logical px — for our
/// islands the surface IS the rect, so callers pass `(0, 0, w, h)`.
pub fn upload_item_shape(
    item: &RiodeItemV1,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radii: [f64; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        item.unset_shape();
        return;
    }
    let radii = radii.map(|r| r.max(0.0));
    item.set_shape(x, y, w, h, radii[0], radii[1], radii[2], radii[3]);
}
