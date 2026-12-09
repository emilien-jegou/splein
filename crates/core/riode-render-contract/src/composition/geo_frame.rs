// Responsibility: The `ElementGeo` lanes, built once for every draw and every wire.

use super::ELEMENT_GEO_LANES;
use riode::foundation::ResolvedRect;

/// The geometry lanes a composed module reads, as the engine draws with them.
///
/// This is the Rust side of the WGSL `ElementGeo`: the same fields, in the same order, so a
/// draw stages exactly what the shader struct declares. It exists because the lane order was
/// written by hand at each site that stages geometry — the surface path, the effect path — and
/// every one of those copies is a place the shader and the host can disagree. It is also what
/// the compositor wire carries for a stage (see `riode_item_v1`): a stage's data is a copy of
/// what this engine draws with, so there is nothing for a consumer to re-derive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElementGeoFrame {
    /// The element's own box in device px: what a module resolves its silhouette against.
    ///
    /// Not the quad the draw covers. A paint whose passes declare an outward reach is drawn over
    /// the box *grown* by that reach, and resolving a shape against the grown rect inflates every
    /// silhouette by exactly the band the pass paints into — the shape stops fitting the element
    /// it describes. [`Self::for_paint`] takes the two rects apart.
    pub node: [f32; 4],
    /// The target's device extent, which is what the vertex stage divides by to reach clip
    /// space. A target holding fewer texels than device pixels still normalises against this.
    pub surface: [f32; 2],
    /// Texels per logical pixel.
    pub scale: f32,
    /// The source texture a composite samples, relative to `origin`: `[x, y, w, h]`.
    ///
    /// A layer's content is materialised at the layer's *region* — its box grown by the paint's
    /// outward reach — so this is that region, not the box. Stating the box here reads the wrong
    /// part of the texture and scales what it reads by the outset, which stays invisible until
    /// some pass paints outward.
    pub source: [f32; 4],
    /// Device-space origin of the render target. Region-sized targets render into their own
    /// texel space, so absolute positions subtract it.
    pub origin: [f32; 2],
    /// The parent capture as a device-space region: `[x, y, w, h]`. An unbound capture is
    /// `[0, 0, 1, 1]`, so no read can shift a level.
    pub capture: [f32; 4],
    /// Capture texels per device pixel: a capture lives on the parent's grid.
    pub capture_ratio: f32,
    /// What a read outside the capture means (`Boundary::id`).
    pub boundary: f32,
}

impl ElementGeoFrame {
    /// A capture region that exists but carries nothing: one texel per device pixel, one pixel
    /// square. What a group that samples no capture stages.
    pub const NO_CAPTURE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    /// The frame for one draw of a paint, from the two rects a paint has.
    ///
    /// `quad` is what the draw covers; `node` is the element's own box. They are the same rect
    /// until a pass declares an outward reach, and from then on each lane wants the other one:
    /// the shape lanes want the box, the source lane wants the quad. Both ways of getting it
    /// wrong are silent — a shape resolved against the quad is inflated by its own band, a source
    /// stated as the box reads a fraction of a region-sized target — so the pair is named here,
    /// once, and no call site picks.
    #[must_use]
    pub fn for_paint(
        quad: ResolvedRect,
        node: ResolvedRect,
        surface: [f32; 2],
        scale: f32,
        origin: [f32; 2],
        capture: [f32; 4],
        capture_ratio: f32,
        boundary: f32,
    ) -> Self {
        Self {
            node: [node.x, node.y, node.width, node.height],
            surface,
            scale,
            // The source spans the quad from the target's own origin: a layer target is
            // allocated at its region, so its content starts at (0, 0) of it.
            source: [0.0, 0.0, quad.width, quad.height],
            origin,
            capture,
            capture_ratio,
            boundary,
        }
    }

    /// A frame that stages a capture shaped like this one, with no target around it.
    ///
    /// Default is `NO_CAPTURE` and one texel per device pixel rather than the derived zeros: a
    /// capture extent of zero would make every level map infinite, and nothing has a reason to
    /// build the invalid frame. The fields a caller must think about are the geometry ones, and a
    /// zeroed rect is visibly "not stated" rather than silently plausible.
    #[must_use]
    pub fn new() -> Self {
        Self {
            node: [0.0; 4],
            surface: [0.0; 2],
            scale: 1.0,
            source: [0.0; 4],
            origin: [0.0; 2],
            capture: Self::NO_CAPTURE,
            capture_ratio: 1.0,
            boundary: 0.0,
        }
    }

    /// The lanes, in the order `ElementGeo` declares them.
    #[must_use]
    pub fn lanes(self) -> [f32; ELEMENT_GEO_LANES] {
        [
            self.node[0],
            self.node[1],
            self.node[2],
            self.node[3],
            self.surface[0],
            self.surface[1],
            self.scale,
            // `time`: the struct declares it, no shipped module reads it, and the engine has
            // never stamped it. It stays a zero lane rather than a field nothing sets.
            0.0,
            self.source[0],
            self.source[1],
            self.source[2],
            self.source[3],
            self.origin[0],
            self.origin[1],
            self.capture[0],
            self.capture[1],
            self.capture[2],
            self.capture[3],
            self.capture_ratio,
            self.boundary,
        ]
    }
}

impl Default for ElementGeoFrame {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout is the contract with the shader and with the wire, so it is asserted by
    /// position rather than by count: every lane is put somewhere a reader can name.
    #[test]
    fn the_lanes_land_where_the_shader_reads_them() {
        let frame = ElementGeoFrame {
            node: [10.0, 20.0, 30.0, 40.0],
            surface: [320.0, 200.0],
            scale: 2.0,
            source: [1.0, 2.0, 3.0, 4.0],
            origin: [5.0, 6.0],
            capture: [70.0, 80.0, 90.0, 100.0],
            capture_ratio: 0.5,
            boundary: 1.0,
        };
        let lanes = frame.lanes();
        assert_eq!(lanes.len(), ELEMENT_GEO_LANES);
        assert_eq!(&lanes[0..4], &frame.node, "x, y, width, height");
        assert_eq!(&lanes[4..6], &frame.surface, "surface_w, surface_h");
        assert_eq!(lanes[6], frame.scale, "dpr");
        assert_eq!(lanes[7], 0.0, "time is unused");
        assert_eq!(&lanes[8..12], &frame.source, "source rect, origin-relative");
        assert_eq!(&lanes[12..14], &frame.origin, "origin_x, origin_y");
        assert_eq!(&lanes[14..18], &frame.capture, "capture rect");
        assert_eq!(lanes[18], frame.capture_ratio, "capture_ratio");
        assert_eq!(lanes[19], frame.boundary, "boundary");
    }

    /// A pass that paints outward is drawn over its box grown by that reach, and the two lanes
    /// must not swap: the shape resolves against the box, the source texture is the grown rect.
    ///
    /// The failure this pins is invisible until some pass declares an outward reach — every
    /// shipped paint before that had the two rects equal, so both spellings drew the same frame.
    #[test]
    fn an_outward_reach_moves_the_source_and_leaves_the_shape_alone() {
        let quad = ResolvedRect::new(100.0, 50.0, 496.0, 416.0);
        let node = ResolvedRect::new(208.0, 158.0, 280.0, 200.0);
        let frame = ElementGeoFrame::for_paint(
            quad,
            node,
            [900.0, 700.0],
            2.0,
            [0.0, 0.0],
            ElementGeoFrame::NO_CAPTURE,
            1.0,
            0.0,
        );
        let lanes = frame.lanes();
        assert_eq!(&lanes[0..4], &[208.0, 158.0, 280.0, 200.0], "the box");
        assert_eq!(&lanes[8..12], &[0.0, 0.0, 496.0, 416.0], "the grown quad");
    }

    /// A default frame is a frame a shader can divide by: the capture is the one-pixel dummy, not
    /// the derived zeros.
    #[test]
    fn a_default_frame_stages_a_safe_capture() {
        let lanes = ElementGeoFrame::default().lanes();
        assert_eq!(&lanes[14..18], &ElementGeoFrame::NO_CAPTURE);
        assert_eq!(lanes[18], 1.0);
    }

    /// An unbound capture must divide safely: a zero extent would make every level map infinite.
    #[test]
    fn an_unbound_capture_is_one_pixel_at_one_texel_per_pixel() {
        let frame = ElementGeoFrame {
            capture: ElementGeoFrame::NO_CAPTURE,
            capture_ratio: 1.0,
            ..ElementGeoFrame::default()
        };
        let lanes = frame.lanes();
        assert_eq!(&lanes[14..18], &[0.0, 0.0, 1.0, 1.0]);
        assert_eq!(lanes[18], 1.0);
    }
}
