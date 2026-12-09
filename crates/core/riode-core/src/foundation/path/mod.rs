// Responsibility: Vector path data — the SVG `d` grammar parsed into
// segments, with flattening and bounds.
//
// Pure geometry: no paint, no element, no shader. A first-class vector
// element stamps this into the scene; engines rasterize it; morphing and
// path-following (the DrawSVG/MotionPath family) read the same segments.
//
// Grammar: the SVG path `d` string — `M/m` (move), `L/l` (line),
// `H/h`/`V/v` (one-axis line), `C/c` (cubic), `S/s` (smooth cubic),
// `Q/q` (quadratic), `T/t` (smooth quadratic), `Z` (close). Arcs (`A`) are
// refused by name: an arc-to-centre conversion is its own item, and a
// silent circle approximation is how a fitted constant ends up wrong.
// Coordinate pairs may use any SVG separator (spaces, commas, sign
// changes, exponent floats). After a command letter, repeated coordinate
// groups repeat the same command — the SVG implicit-repeat rule.

use super::geometry::ResolvedRect;

/// One path instruction in absolute coordinates. `Point` is (x, y).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    /// Starts a subpath at this point.
    MoveTo(f32, f32),
    /// Straight line to.
    LineTo(f32, f32),
    /// Cubic Bézier: control 1, control 2, end.
    CubicTo(f32, f32, f32, f32, f32, f32),
    /// Quadratic Bézier: control, end.
    QuadTo(f32, f32, f32, f32),
    /// Closes the current subpath with a straight line to its start.
    Close,
}

/// A path's stroke: width in logical px, centred on the outline, in one
/// colour, with an optional dash pattern. The pattern is the SVG dasharray:
/// alternating on/off lengths in path units, held inline (four spans) so the
/// stroke stays `Copy` across the scene — a longer pattern is authoring
/// noise, and the reveal (DrawSVG) animates one growing on-span anyway.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathStroke {
    pub width: f32,
    pub color: crate::foundation::color::Color,
    /// The alternating on/off lengths; spans past `dash_len` are ignored.
    pub dash: [f32; 4],
    /// How many of `dash`'s spans are live; zero is a solid stroke.
    pub dash_len: u8,
}

impl PathStroke {
    pub fn new(width: f32, color: crate::foundation::color::Color) -> Self {
        Self {
            width,
            color,
            dash: [0.0; 4],
            dash_len: 0,
        }
    }

    /// The live pattern, empty for a solid stroke.
    pub fn pattern(&self) -> &[f32] {
        &self.dash[..usize::from(self.dash_len.min(4))]
    }

    /// Sets the dash pattern from an alternating on/off list.
    pub fn dashed(mut self, pattern: &[f32]) -> Self {
        self.dash_from(pattern);
        self
    }

    /// In-place form of [`Self::dashed`].
    pub fn dash_from(&mut self, pattern: &[f32]) {
        for (slot, len) in self.dash.iter_mut().zip(pattern.iter().take(4)) {
            *slot = *len;
        }
        self.dash_len = u8::try_from(pattern.len().min(4)).unwrap_or(4);
    }

    /// How far this stroke's ribbon paints outside its own path, in logical px.
    ///
    /// The ribbon is centred on the path, so half of it is always outside. A mitre reaches
    /// `MITRE_LIMIT × half` from the vertex before the join bevels, and that is the further of the
    /// two. It is the bound the node's bounds need: a `<vec>` that declares nothing here has its
    /// outer band outside the chunk's cull rect, the damage rect and the clip a partial repaint is
    /// scissored to, so a moving path leaves a smear of its old outline.
    pub fn ink_reach(&self) -> f32 {
        self.width * 0.5 * MITRE_LIMIT
    }
}

/// The joint limit the tessellator applies, as a multiple of the half-width: a mitre that would
/// reach further is cut back to a bevel (the SVG default, and what
/// [`triangulate`](super::path::triangulate) implements).
pub const MITRE_LIMIT: f32 = 4.0;

/// A stroke authored as one value: `(width, colour)` in code, `"2 #ff0000"` as an attribute.
///
/// The attribute language hands a setter *one* value, so the pair spelled two arguments only for as
/// long as a stroke could not be written in a view at all. A tuple is the code spelling, and the
/// string is the attribute's — `"<width> <colour>"`, the same two words a reader already says.
impl From<(f32, crate::foundation::color::Color)> for PathStroke {
    fn from((width, color): (f32, crate::foundation::color::Color)) -> Self {
        Self::new(width, color)
    }
}

impl From<&str> for PathStroke {
    /// `"2 #ff0000"` — a width in logical px and one colour, which is everything a stroke is.
    ///
    /// A malformed string is refused by name in debug and degrades to a hairline in release, the same
    /// policy the `d=` grammar keeps: a typo must not kill a build, but it must be seen.
    fn from(text: &str) -> Self {
        let mut words = text.split_whitespace();
        let width = words.next().and_then(|w| w.parse::<f32>().ok());
        let color = words.next().map(crate::foundation::color::Color::from);
        match (width, color) {
            (Some(width), Some(color)) => Self::new(width, color),
            _ => {
                debug_assert!(
                    false,
                    "vec stroke= expects \"<width> <colour>\", e.g. \"2 #ff0000\"; got {text:?}"
                );
                Self::new(1.0, crate::foundation::color::Color::BLACK)
            }
        }
    }
}

/// Parsed vector path: segments in absolute coordinates.
///
/// Clones are cheap to make expensive-to-regret decisions safe: an
/// `Arc`-shared path crosses paint boundaries by identity, like a
/// `GlyphRun`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathData {
    pub segments: Vec<Segment>,
}

impl PathData {
    pub fn flatten(&self, tolerance: f32) -> Vec<Vec<(f32, f32)>> {
        let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
            tolerance
        } else {
            0.1
        };
        let mut subpaths = Vec::new();
        let mut pen = (0.0_f32, 0.0_f32);
        let mut start = pen;
        let mut current: Vec<(f32, f32)> = Vec::new();
        for segment in &self.segments {
            match *segment {
                Segment::MoveTo(x, y) => {
                    if !current.is_empty() {
                        subpaths.push(std::mem::take(&mut current));
                    }
                    pen = (x, y);
                    start = pen;
                    current.push(pen);
                }
                Segment::LineTo(x, y) => {
                    pen = (x, y);
                    current.push(pen);
                }
                Segment::Close => {
                    if pen != start {
                        current.push(start);
                    }
                    pen = start;
                    if !current.is_empty() {
                        subpaths.push(std::mem::take(&mut current));
                    }
                }
                Segment::QuadTo(cx, cy, x, y) => {
                    let mut points = Vec::new();
                    flatten_quad(pen, (cx, cy), (x, y), tolerance, &mut points);
                    points.push((x, y));
                    for p in points {
                        current.push(p);
                    }
                    pen = (x, y);
                }
                Segment::CubicTo(x1, y1, x2, y2, x, y) => {
                    let mut points = Vec::new();
                    flatten_cubic([pen, (x1, y1), (x2, y2), (x, y)], tolerance, &mut points);
                    points.push((x, y));
                    for p in points {
                        current.push(p);
                    }
                    pen = (x, y);
                }
            }
        }
        if !current.is_empty() {
            subpaths.push(current);
        }
        subpaths
    }

    /// The tight bounding box, curve controls included through sampling.
    /// Exact for lines; curve bounds come from the flattened polyline, so
    /// they are within `tolerance` of exact — the box a paint stage needs,
    /// not the looser control-point hull.
    pub fn bounds(&self, tolerance: f32) -> Option<ResolvedRect> {
        let flat = self.flatten(tolerance);
        let mut min = (f32::INFINITY, f32::INFINITY);
        let mut max = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let mut any = false;
        for subpath in &flat {
            for &(x, y) in subpath {
                any = true;
                min.0 = min.0.min(x);
                min.1 = min.1.min(y);
                max.0 = max.0.max(x);
                max.1 = max.1.max(y);
            }
        }
        any.then_some(ResolvedRect {
            x: min.0,
            y: min.1,
            width: max.0 - min.0,
            height: max.1 - min.1,
        })
    }
}

/// Subdivides a quadratic until its control point sits within `tolerance`
/// of the chord's midpoint, then emits the interior subdivision points
/// (the endpoints belong to the caller).
fn flatten_quad(p0: (f32, f32), c: (f32, f32), p1: (f32, f32), tol: f32, out: &mut Vec<(f32, f32)>) {
    let flat = (c.0 - (p0.0 + p1.0) * 0.5).abs() <= tol
        && (c.1 - (p0.1 + p1.1) * 0.5).abs() <= tol;
    if flat {
        out.push(((p0.0 + c.0) * 0.5, (p0.1 + c.1) * 0.5));
        return;
    }
    // de Casteljau at t = 0.5.
    let ab = ((p0.0 + c.0) * 0.5, (p0.1 + c.1) * 0.5);
    let bc = ((c.0 + p1.0) * 0.5, (c.1 + p1.1) * 0.5);
    let mid = ((ab.0 + bc.0) * 0.5, (ab.1 + bc.1) * 0.5);
    flatten_quad(p0, ab, mid, tol, out);
    out.push(mid);
    flatten_quad(mid, bc, p1, tol, out);
}

/// One Bézier as its four control points.
type Ctrl = [(f32, f32); 4];

fn flatten_cubic([p0, c1, c2, p1]: Ctrl, tol: f32, out: &mut Vec<(f32, f32)>) {
    let flat = (c1.0 - (p0.0 + c2.0) * 0.5).abs() <= tol
        && (c1.1 - (p0.1 + c2.1) * 0.5).abs() <= tol
        && (c2.0 - (c1.0 + p1.0) * 0.5).abs() <= tol
        && (c2.1 - (c1.1 + p1.1) * 0.5).abs() <= tol;
    if flat {
        out.push((c1.0, c1.1));
        return;
    }
    // de Casteljau at t = 0.5, left then right.
    let ab = ((p0.0 + c1.0) * 0.5, (p0.1 + c1.1) * 0.5);
    let bc = ((c1.0 + c2.0) * 0.5, (c1.1 + c2.1) * 0.5);
    let cd = ((c2.0 + p1.0) * 0.5, (c2.1 + p1.1) * 0.5);
    let abc = ((ab.0 + bc.0) * 0.5, (ab.1 + bc.1) * 0.5);
    let bcd = ((bc.0 + cd.0) * 0.5, (bc.1 + cd.1) * 0.5);
    let mid = ((abc.0 + bcd.0) * 0.5, (abc.1 + bcd.1) * 0.5);
    flatten_cubic([p0, ab, abc, mid], tol, out);
    out.push(abc);
    out.push(bcd);
    flatten_cubic([mid, bcd, cd, p1], tol, out);
}

mod lexer;
mod parse;
mod motion;
mod morph;
mod fill;
mod triangulate;

pub use parse::PathError;
pub use morph::{morph, same_shape};
pub use motion::{length, sample, Sample};
pub use fill::{fill_triangles, FillRule};
pub use triangulate::{stroke_triangles, stroke_triangles_dashed};

#[cfg(test)]
#[path = "path_tests.rs"]
mod path_tests;

#[cfg(test)]
#[path = "triangulate_tests.rs"]
mod triangulate_tests;

#[cfg(test)]
#[path = "feature_tests.rs"]
mod feature_tests;

#[cfg(test)]
#[path = "stress_probe.rs"]
mod stress_probe;
