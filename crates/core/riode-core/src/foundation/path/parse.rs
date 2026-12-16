// Responsibility: The SVG `d` parser — a lexer over the path grammar
// and the command application it drives.
//
// Arcs (`A`) are converted to cubics here rather than refused: a path file is
// meant to be usable as written, and a hand conversion is how the fitted
// constant of `4/3·tan(θ/4)` ends up applied to an angle it is wrong for. Coordinate pairs take any SVG separator (spaces, commas,
// sign changes, exponent floats); after a command letter, repeated
// coordinate groups repeat the same command — the SVG implicit-repeat
// rule.

use super::lexer::Lexer;
use super::{PathData, Segment};

#[derive(Clone, Debug, PartialEq)]
pub struct PathError {
    /// Byte offset into the `d` string.
    pub at: usize,
    pub message: String,
}

impl std::fmt::Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "at byte {}: {}", self.at, self.message)
    }
}

/// One `A` command as cubics — the SVG endpoint parameterisation, in the order the grammar states it.
///
/// The spec defines an arc by its two endpoints, two radii, an x-axis rotation and two flags; the
/// centre form is what can be emitted as curves. This is that conversion (`SVG 1.1`, F.6.5) followed
/// by the split into quarter-turn pieces (F.6.5.1): one cubic per 90°, because a cubic's error against
/// a circular arc grows with the angle it spans and vanishes below a quarter turn.
///
/// It exists so a path file can be used **as written**. Hand-converting an arc to cubics is how a
/// fitted constant ends up wrong in one direction (`0.5523` is only right for a quarter turn, and only
/// at one radius), and an icon set that has to be transcribed by hand is a set that drifts from its
/// source.
fn arc_to(
    out: &mut Vec<Segment>,
    from: (f32, f32),
    radii: (f32, f32),
    rotation_deg: f32,
    large: bool,
    sweep: bool,
    to: (f32, f32),
) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    // A degenerate radius, or an arc that ends where it started, is a line and nothing: the spec says
    // the first is a `LineTo` and the second is dropped.
    if rx == 0.0 || ry == 0.0 {
        out.push(Segment::LineTo(to.0, to.1));
        return;
    }
    if (from.0 - to.0).abs() < f32::EPSILON && (from.1 - to.1).abs() < f32::EPSILON {
        return;
    }
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    // Endpoints in the ellipse's own frame, relative to their midpoint.
    let (dx, dy) = ((from.0 - to.0) * 0.5, (from.1 - to.1) * 0.5);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    // Radii too small to reach: scale both up by the same factor, which is what keeps the ellipse an
    // ellipse. Without this an icon authored with a tight radius comes out pinched.
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let grow = lambda.sqrt();
        rx *= grow;
        ry *= grow;
    }
    let (rx2, ry2) = (rx * rx, ry * ry);
    let numerator = rx2 * ry2 - rx2 * y1 * y1 - ry2 * x1 * x1;
    let denominator = rx2 * y1 * y1 + ry2 * x1 * x1;
    let mut coef = if denominator == 0.0 {
        0.0
    } else {
        (numerator / denominator).max(0.0).sqrt()
    };
    if large == sweep {
        coef = -coef;
    }
    let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let (cx, cy) = (
        cos * cx1 - sin * cy1 + (from.0 + to.0) * 0.5,
        sin * cx1 + cos * cy1 + (from.1 + to.1) * 0.5,
    );
    // The two parameter angles, the second measured from the first.
    // `atan2(y, x)`, and the two argument orders here differ on purpose: `atan2` takes y first.
    let start = ((y1 - cy1) / ry).atan2((x1 - cx1) / rx);
    let end = ((-y1 - cy1) / ry).atan2((-x1 - cx1) / rx);
    let mut delta = end - start;
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let quarters = (delta.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0);
    let step = delta / quarters;
    let pieces = quarters as usize;
    // Half the handle a quarter turn needs: `4/3 · tan(θ/4)` of the radius, per piece.
    let handle = (4.0 / 3.0) * (step * 0.25).tan();
    let mut theta = start;
    for _ in 0..pieces {
        let next = theta + step;
        let (s0, c0) = theta.sin_cos();
        let (s1, c1) = next.sin_cos();
        let point = |c: f32, s: f32, k: f32| {
            // A point on the unit circle in the ellipse frame, back out to user space.
            let (px, py) = (c - k * s, s + k * c);
            (
                cos * rx * px - sin * ry * py + cx,
                sin * rx * px + cos * ry * py + cy,
            )
        };
        let (x1c, y1c) = point(c0, s0, handle);
        let (x2c, y2c) = point(c1, s1, -handle);
        let (ex, ey) = point(c1, s1, 0.0);
        out.push(Segment::CubicTo(x1c, y1c, x2c, y2c, ex, ey));
        theta = next;
    }
}

impl PathData {
    /// Parses an SVG `d` string.
    pub fn parse(d: &str) -> Result<Self, PathError> {
        let mut out = Vec::new();
        let mut lx = Lexer::new(d);
        // The pen: current point and the last cubic/quadratic control, for
        // the smooth forms. `None` until the first MoveTo; the SVG rule is
        // that path data outside a subpath is dropped silently by browsers,
        // but refusing is the honest reading — we error instead.
        let mut current: Option<(f32, f32)> = None;
        let mut subpath_start = (0.0_f32, 0.0_f32);
        let mut last_cubic_ctrl: Option<(f32, f32)> = None;
        let mut last_quad_ctrl: Option<(f32, f32)> = None;
        let mut previous: Option<(char, bool)> = None;

        loop {
            let Some((command, absolute, _at)) = lx.command() else {
                // Implicit repeat: a bare number after a command repeats it.
                if lx.peek().is_none() {
                    break;
                }
                let Some((repeat, repeat_absolute)) = previous else {
                    return Err(PathError {
                        at: lx.pos,
                        message: "path data must begin with a command".to_string(),
                    });
                };
                Self::apply(
                    &mut out,
                    &mut current,
                    &mut subpath_start,
                    &mut last_cubic_ctrl,
                    &mut last_quad_ctrl,
                    repeat,
                    repeat_absolute,
                    &mut lx,
                )?;
                continue;
            };
            Self::apply(
                &mut out,
                &mut current,
                &mut subpath_start,
                &mut last_cubic_ctrl,
                &mut last_quad_ctrl,
                command,
                absolute,
                &mut lx,
            )?;
            previous = Some((command, absolute));
        }
        Ok(Self { segments: out })
    }

    // One match arm per command, each a few lines of reads; splitting the
    // arms into methods would scatter one grammar across eight names.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn apply(
        out: &mut Vec<Segment>,
        current: &mut Option<(f32, f32)>,
        subpath_start: &mut (f32, f32),
        last_cubic_ctrl: &mut Option<(f32, f32)>,
        last_quad_ctrl: &mut Option<(f32, f32)>,
        command: char,
        absolute: bool,
        lx: &mut Lexer<'_>,
    ) -> Result<(), PathError> {
        let mirror = |last: &Option<(f32, f32)>, here: (f32, f32)| match last {
            Some(c) => (2.0 * here.0 - c.0, 2.0 * here.1 - c.1),
            None => here,
        };
        let (x, y) = current.unwrap_or((0.0, 0.0));
        match command {
            'M' => {
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (nx, ny) = if absolute { (nx, ny) } else { (x + nx, y + ny) };
                out.push(Segment::MoveTo(nx, ny));
                *current = Some((nx, ny));
                *subpath_start = (nx, ny);
                last_cubic_ctrl.take();
                last_quad_ctrl.take();
            }
            'L' => {
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (nx, ny) = if absolute { (nx, ny) } else { (x + nx, y + ny) };
                out.push(Segment::LineTo(nx, ny));
                *current = Some((nx, ny));
                last_cubic_ctrl.take();
                last_quad_ctrl.take();
            }
            'H' => {
                let nx = lx.number()?;
                let nx = if absolute { nx } else { x + nx };
                out.push(Segment::LineTo(nx, y));
                *current = Some((nx, y));
                last_cubic_ctrl.take();
                last_quad_ctrl.take();
            }
            'V' => {
                let ny = lx.number()?;
                let ny = if absolute { ny } else { y + ny };
                out.push(Segment::LineTo(x, ny));
                *current = Some((x, ny));
                last_cubic_ctrl.take();
                last_quad_ctrl.take();
            }
            'C' => {
                let x1 = lx.number()?;
                lx.sep();
                let y1 = lx.number()?;
                lx.sep();
                let x2 = lx.number()?;
                lx.sep();
                let y2 = lx.number()?;
                lx.sep();
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (x1, y1, x2, y2, nx, ny) = if absolute {
                    (x1, y1, x2, y2, nx, ny)
                } else {
                    (x + x1, y + y1, x + x2, y + y2, x + nx, y + ny)
                };
                out.push(Segment::CubicTo(x1, y1, x2, y2, nx, ny));
                *current = Some((nx, ny));
                *last_cubic_ctrl = Some((x2, y2));
                last_quad_ctrl.take();
            }
            'S' => {
                let (x1, y1) = mirror(last_cubic_ctrl, (x, y));
                let x2 = lx.number()?;
                lx.sep();
                let y2 = lx.number()?;
                lx.sep();
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (x2, y2, nx, ny) = if absolute {
                    (x2, y2, nx, ny)
                } else {
                    (x + x2, y + y2, x + nx, y + ny)
                };
                out.push(Segment::CubicTo(x1, y1, x2, y2, nx, ny));
                *current = Some((nx, ny));
                *last_cubic_ctrl = Some((x2, y2));
                last_quad_ctrl.take();
            }
            'Q' => {
                let x1 = lx.number()?;
                lx.sep();
                let y1 = lx.number()?;
                lx.sep();
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (x1, y1, nx, ny) = if absolute {
                    (x1, y1, nx, ny)
                } else {
                    (x + x1, y + y1, x + nx, y + ny)
                };
                out.push(Segment::QuadTo(x1, y1, nx, ny));
                *current = Some((nx, ny));
                *last_quad_ctrl = Some((x1, y1));
                last_cubic_ctrl.take();
            }
            'T' => {
                let (x1, y1) = mirror(last_quad_ctrl, (x, y));
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (nx, ny) = if absolute { (nx, ny) } else { (x + nx, y + ny) };
                out.push(Segment::QuadTo(x1, y1, nx, ny));
                *current = Some((nx, ny));
                *last_quad_ctrl = Some((x1, y1));
                last_cubic_ctrl.take();
            }
            'Z' => {
                out.push(Segment::Close);
                *current = Some(*subpath_start);
                last_cubic_ctrl.take();
                last_quad_ctrl.take();
            }
            'A' => {
                let rx = lx.number()?;
                lx.sep();
                let ry = lx.number()?;
                lx.sep();
                let rotation = lx.number()?;
                lx.sep();
                let large = lx.flag()?;
                let sweep = lx.flag()?;
                let nx = lx.number()?;
                lx.sep();
                let ny = lx.number()?;
                let (nx, ny) = if absolute { (nx, ny) } else { (x + nx, y + ny) };
                arc_to(out, (x, y), (rx, ry), rotation, large, sweep, (nx, ny));
                *current = Some((nx, ny));
                last_cubic_ctrl.take();
                last_quad_ctrl.take();
            }
            other => {
                return Err(PathError {
                    at: lx.pos,
                    message: format!("unknown command `{other}`"),
                });
            }
        }
        Ok(())
    }
}
