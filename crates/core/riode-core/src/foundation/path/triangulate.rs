// Responsibility: Stroke tessellation — a polyline ribbon with mitred
// joints, and the dashed variant of the same walk.

use super::{Cap, Join, PathData};

/// How many triangles a round cap's half-disc is cut into. Six is the number a door does not need
/// more of: at a stroke's width the segments are under a pixel apart, and the fan is built once per
/// painted frame.
const CAP_SEGMENTS: usize = 6;

/// The most pieces a round join's arc is cut into, whatever the angle. A join spans half a turn on a
/// u-turn and a few degrees on a gentle one, so the count is taken from the angle rather than fixed —
/// a corner that barely turns does not need eight triangles.
const JOIN_SEGMENTS: usize = 8;

/// How a ribbon is drawn — the four knobs the tessellator has, as one value.
///
/// A value rather than four arguments because the two entry points share three of them and a caller
/// that adds a fifth (a join style, a miter limit) must not have to thread it through every call site
/// to reach the one that wants it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Ribbon {
    /// How finely curves are flattened, in path units: the error the polyline may have.
    pub tolerance: f32,
    /// The ribbon's full width, in path units.
    pub width: f32,
    /// How the ends of an open subpath finish.
    pub cap: Cap,
    /// How the ribbon turns a corner.
    pub join: Join,
    /// Where a dash pattern starts, as a distance into it.
    pub offset: f32,
}

impl Ribbon {
    /// A solid, butt-capped ribbon of `width`.
    pub fn new(tolerance: f32, width: f32) -> Self {
        Self {
            tolerance,
            width,
            cap: Cap::Butt,
            join: Join::Miter,
            offset: 0.0,
        }
    }

    pub fn capped(mut self, cap: Cap) -> Self {
        self.cap = cap;
        self
    }

    pub fn joined(mut self, join: Join) -> Self {
        self.join = join;
        self
    }

    pub fn phased(mut self, offset: f32) -> Self {
        self.offset = if offset.is_finite() { offset } else { 0.0 };
        self
    }
}

/// Stroke triangles: a ribbon of `width` px along every subpath's polyline.
///
/// The outline is butt-capped. Joints are mitred: the two segments' offset
/// lines meet at the mitre point, so a bend has no open wedge — past the
/// mitre-limit ratio of 4 (≈ 29° half-angle) the join falls back to a bevel
/// (a straight cut), where a mitre's tip would spike. Inner-side overlap is
/// left to the raster: the ribbon is one colour and blending collapses it.
pub fn stroke_triangles(path: &PathData, ribbon: Ribbon) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    if ribbon.width <= 0.0 {
        return out;
    }
    let half = ribbon.width * 0.5;
    for contour in path.flatten(ribbon.tolerance) {
        cap_ends(&contour, half, ribbon.cap, &mut out);
        for pair in contour.windows(2) {
            let (ax, ay) = pair[0];
            let (bx, by) = pair[1];
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= f32::EPSILON {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            out.push([ax + nx, ay + ny]);
            out.push([bx + nx, by + ny]);
            out.push([ax - nx, ay - ny]);
            out.push([ax - nx, ay - ny]);
            out.push([bx + nx, by + ny]);
            out.push([bx - nx, by - ny]);
        }
        join_contour(&contour, half, ribbon.join, &mut out);
    }
    out
}

/// The joint pieces between consecutive segments: at each interior vertex, the wedge outside the turn
/// is closed the way the stroke's `join` says.
///
/// The three styles differ only in that wedge, so one function computes the vertex and the two offset
/// corners and hands them to the piece that fills it: the mitre point where the two offset lines meet
/// (falling back to a bevel cut past the mitre limit, reach > 4·half, the SVG default), a straight cut
/// across the wedge, or an arc around the vertex.
fn join_contour(pts: &[(f32, f32)], half: f32, join: Join, out: &mut Vec<[f32; 2]>) {
    for i in 0..pts.len().saturating_sub(2) {
        let a = pts[i];
        let b = pts[i + 1];
        let c = pts[i + 2];
        let d1 = (b.0 - a.0, b.1 - a.1);
        let d2 = (c.0 - b.0, c.1 - b.1);
        let cross = d1.0 * d2.1 - d1.1 * d2.0;
        if cross.abs() <= f32::EPSILON {
            continue; // Collinear: the two quads already tile the bend.
        }
        let n1 = left_normal(d1);
        let n2 = left_normal(d2);
        // On a left turn the outer side is the right one, and vice versa.
        let flip = if cross > 0.0 { -1.0 } else { 1.0 };
        let o1 = (n1.0 * flip, n1.1 * flip);
        let o2 = (n2.0 * flip, n2.1 * flip);
        let c1 = [b.0 + o1.0 * half, b.1 + o1.1 * half];
        let c2 = [b.0 + o2.0 * half, b.1 + o2.1 * half];
        // The mitre point: where the two offset lines meet.
        let r1 = o1.0 * b.0 + o1.1 * b.1 + half;
        let r2 = o2.0 * b.0 + o2.1 * b.1 + half;
        let det = o1.0 * o2.1 - o2.0 * o1.1;
        let m = [(r1 * o2.1 - r2 * o1.1) / det, (o1.0 * r2 - o2.0 * r1) / det];
        let reach2 = (m[0] - b.0) * (m[0] - b.0) + (m[1] - b.1) * (m[1] - b.1);
        match join {
            // The chord across the wedge is the whole bevel.
            Join::Bevel => {
                out.push([b.0, b.1]);
                out.push(c1);
                out.push(c2);
            }
            // The fan covers the wedge *and* the arc, so the chord triangle is not stated here: an
            // arc stacked on the triangle paints the corner twice, which reads as a fatter joint.
            Join::Round => round_join(b, c1, c2, out),
            Join::Miter => {
                // The wedge: corner to both offset corners, then the tip beyond the chord.
                out.push([b.0, b.1]);
                out.push(c1);
                out.push(c2);
                // Past the limit the tip is dropped, which *is* the bevel — the SVG rule, and the
                // reason a sharp mitre looks cut rather than spiked.
                if reach2 <= (half * super::MITRE_LIMIT) * (half * super::MITRE_LIMIT) {
                    out.push(c1);
                    out.push(m);
                    out.push(c2);
                }
            }
        }
    }
}

/// The arc across the outer wedge of a corner: a fan of triangles around the vertex, from one offset
/// corner to the other.
///
/// The sweep is the angle between the two corners *as seen from the vertex*, taken the short way —
/// the other way around would draw the inner side of the turn, which the two segments already cover.
fn round_join(vertex: (f32, f32), from: [f32; 2], to: [f32; 2], out: &mut Vec<[f32; 2]>) {
    let a = (from[0] - vertex.0, from[1] - vertex.1);
    let b = (to[0] - vertex.0, to[1] - vertex.1);
    let sweep = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1);
    let steps = ((sweep.abs() / core::f32::consts::PI * JOIN_SEGMENTS as f32).ceil() as usize)
        .clamp(1, JOIN_SEGMENTS);
    let point = |step: usize| -> [f32; 2] {
        let angle = sweep * step as f32 / steps as f32;
        let (sin, cos) = (angle.sin(), angle.cos());
        [
            vertex.0 + (a.0 * cos - a.1 * sin),
            vertex.1 + (a.0 * sin + a.1 * cos),
        ]
    };
    for step in 0..steps {
        out.push([vertex.0, vertex.1]);
        out.push(point(step));
        out.push(point(step + 1));
    }
}

/// The two ends of an **open** subpath, finished the way the stroke says.
///
/// A closed contour has no ends — `flatten` repeats the first point to close it — so a cap is ignored
/// there, which is what SVG does and why a rectangle looks the same with any cap.
///
/// The cap is geometry of its own: a `round` end is a half-disc *past* the endpoint, so a 1-unit rule
/// with `dash(1 2) cap(round)` is a row of round dots half a unit across rather than a row of squares.
/// It therefore paints outside the path's own bounds by half a width — which
/// [`PathStroke::ink_reach`](super::PathStroke::ink_reach) already covers, because a mitre reaches
/// four times further still.
fn cap_ends(contour: &[(f32, f32)], half: f32, cap: Cap, out: &mut Vec<[f32; 2]>) {
    if cap == Cap::Butt || contour.len() < 2 || contour.first() == contour.last() {
        return;
    }
    let last = contour.len() - 1;
    cap_one(contour[0], outward(contour[0], contour[1]), half, cap, out);
    cap_one(
        contour[last],
        outward(contour[last], contour[last - 1]),
        half,
        cap,
        out,
    );
}

/// Which way is *off* the contour at `point`, given the neighbour inside it.
fn outward(point: (f32, f32), inside: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (point.0 - inside.0, point.1 - inside.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len <= f32::EPSILON {
        (0.0, 0.0)
    } else {
        (dx / len, dy / len)
    }
}

fn cap_one(point: (f32, f32), dir: (f32, f32), half: f32, cap: Cap, out: &mut Vec<[f32; 2]>) {
    if dir == (0.0, 0.0) {
        return;
    }
    // The ribbon's own normal, at half-width, and the tip a cap reaches.
    let normal = (-dir.1 * half, dir.0 * half);
    let (left, right) = (
        (point.0 + normal.0, point.1 + normal.1),
        (point.0 - normal.0, point.1 - normal.1),
    );
    if cap == Cap::Square {
        let (tl, tr) = (
            (left.0 + dir.0 * half, left.1 + dir.1 * half),
            (right.0 + dir.0 * half, right.1 + dir.1 * half),
        );
        out.extend_from_slice(&[
            [left.0, left.1],
            [tl.0, tl.1],
            [right.0, right.1],
            [right.0, right.1],
            [tl.0, tl.1],
            [tr.0, tr.1],
        ]);
        return;
    }
    // A half-disc from one ribbon edge, through the tip, to the other — a fan around the endpoint.
    let arc = |step: usize| -> [f32; 2] {
        let angle = core::f32::consts::PI * step as f32 / CAP_SEGMENTS as f32;
        let (sin, cos) = (angle.sin(), angle.cos());
        [
            point.0 + half * (cos * -dir.1 + sin * dir.0),
            point.1 + half * (cos * dir.0 + sin * dir.1),
        ]
    };
    for step in 0..CAP_SEGMENTS {
        out.push([point.0, point.1]);
        out.push(arc(step));
        out.push(arc(step + 1));
    }
}

fn left_normal(d: (f32, f32)) -> (f32, f32) {
    let len = (d.0 * d.0 + d.1 * d.1).sqrt();
    (-d.1 / len, d.0 / len)
}

/// A dashed stroke: the ribbon, cut to the dash pattern.
///
/// `pattern` alternates on/off lengths in path units (`[4.0, 2.0]` is four
/// painted, two skipped). An odd-length pattern repeats from its start, so
/// the SVG rule "the dash continues" holds. Coverage walks each subpath's
/// cumulative length: a polyline segment is subdivided at every dash
/// boundary it crosses, and each on-span is a ribbon quad — so a dash ends
/// mid-segment exactly where the length says, which is what makes a
/// stroke-dashoffset reveal (DrawSVG) animate from this same geometry.
pub fn stroke_triangles_dashed(path: &PathData, ribbon: Ribbon, pattern: &[f32]) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    if ribbon.width <= 0.0 || pattern.is_empty() {
        return out;
    }
    let half = ribbon.width * 0.5;
    let period: f32 = pattern.iter().sum();
    if period <= 0.0 {
        return out;
    }
    for contour in path.flatten(ribbon.tolerance) {
        // Caps sit on the contour's ends, not on each dash: a dash's ends are cut square by the
        // pattern, which is what makes `dash(1 2) cap(round)` a line of dots rather than a line of
        // slivers.
        cap_ends(&contour, half, ribbon.cap, &mut out);
        // The phase is stated once for the whole subpath, so a pattern starts `offset` units in.
        let mut walked = ribbon.offset;
        for pair in contour.windows(2) {
            let (ax, ay) = pair[0];
            let (bx, by) = pair[1];
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= f32::EPSILON {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            // Walk the segment in dash phase; every crossing is a boundary.
            let mut at = 0.0_f32;
            while at < len {
                // Where in the pattern this point sits.
                let phase = (walked + at) % period;
                let (index, into) = span_of(pattern, period, phase);
                let span_end = into.min(len - at);
                if index % 2 == 0 {
                    // An on-span: one ribbon quad from `at` to `at + span_end`.
                    let (x0, y0) = (ax + dx / len * at, ay + dy / len * at);
                    let (x1, y1) = (
                        ax + dx / len * (at + span_end),
                        ay + dy / len * (at + span_end),
                    );
                    for v in [
                        [x0 + nx, y0 + ny],
                        [x1 + nx, y1 + ny],
                        [x0 - nx, y0 - ny],
                        [x0 - nx, y0 - ny],
                        [x1 + nx, y1 + ny],
                        [x1 - nx, y1 - ny],
                    ] {
                        out.push(v);
                    }
                }
                at += span_end;
            }
            walked += len;
        }
    }
    out
}

/// Which pattern span `phase` falls in, and how far into it: (index, into).
fn span_of(pattern: &[f32], period: f32, phase: f32) -> (usize, f32) {
    let mut rest = phase % period;
    for (index, len) in pattern.iter().enumerate() {
        if rest < *len {
            return (index, *len - rest);
        }
        rest -= len;
    }
    (pattern.len() - 1, 0.0)
}
