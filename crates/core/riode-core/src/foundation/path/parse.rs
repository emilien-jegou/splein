// Responsibility: The SVG `d` parser — a lexer over the path grammar
// and the command application it drives.
//
// Arcs (`A`) are refused by name: an arc-to-centre conversion is its own
// item, and a silent circle approximation is how a fitted constant ends
// up wrong. Coordinate pairs take any SVG separator (spaces, commas,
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
                return Err(PathError {
                    at: lx.pos,
                    message: "arcs (A) are not supported; convert to cubics".to_string(),
                });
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
