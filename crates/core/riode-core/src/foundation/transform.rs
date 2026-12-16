// 2D affine transformations and coordinate projection.

use crate::foundation::geometry::Point;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Transform {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub fn from_translation(x: f32, y: f32) -> Self {
        Self {
            tx: x,
            ty: y,
            ..Self::IDENTITY
        }
    }

    pub fn from_scale(sx: f32, sy: f32) -> Self {
        Self {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }

    pub fn from_rotation_degrees(deg: f32) -> Self {
        let rad = deg.to_radians();
        let (sin, cos) = (rad.sin(), rad.cos());
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            tx: 0.0,
            ty: 0.0,
        }
    }

    pub fn multiply(&self, rhs: &Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            tx: self.a * rhs.tx + self.c * rhs.ty + self.tx,
            ty: self.b * rhs.tx + self.d * rhs.ty + self.ty,
        }
    }

    /// Exact pure-translation check [STAGE1 #18]: only takes the fast path
    /// when `a/d` are exactly 1 and `b/c` exactly 0. Transforms built from
    /// `IDENTITY` via `from_translation`/`multiply` stay exact; anything
    /// that drifted (rotation, scale) safely takes the general path — a
    /// missed fast path, never a wrong answer.
    #[inline(always)]
    pub fn is_translation(&self) -> bool {
        self.a == 1.0 && self.b == 0.0 && self.c == 0.0 && self.d == 1.0
    }

    /// How much bigger this transform makes a length: the square root of its area scale.
    ///
    /// The exact factor for a uniform scale or a rotation, and the closest a single number can give
    /// for a skew or a non-uniform one. It is what a scalar length riding a transform needs — a stroke
    /// width, a dash span — because the geometry around it has already been multiplied.
    #[inline]
    pub fn extent(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    #[inline(always)]
    pub fn transform_point(&self, p: Point) -> Point {
        // Fast path: the common UI case (scroll offsets, placements, pure
        // translations) skips 6 multiplies. One predictable branch.
        if self.is_translation() {
            return Point::new(p.x + self.tx, p.y + self.ty);
        }
        Point::new(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    pub fn inverse(&self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-6 {
            return None;
        }
        let inv_det = 1.0 / det;
        Some(Self {
            a: self.d * inv_det,
            b: -self.b * inv_det,
            c: -self.c * inv_det,
            d: self.a * inv_det,
            tx: (self.c * self.ty - self.d * self.tx) * inv_det,
            ty: (self.b * self.tx - self.a * self.ty) * inv_det,
        })
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl std::str::FromStr for Transform {
    type Err = String;

    /// The `transform=` grammar, read as a value — the twin of `transform="…"` and of `transform!`.
    ///
    /// The parser is `riode_grammar::geometry`'s, so the ops, the `px` suffix and the two
    /// defaulted numbers (`translate 4pt` has a zero y, `scale 1.2` is uniform) are one answer for
    /// both doors.
    ///
    /// **The fold is left to right**, the grammar's meaning: `translate 4pt 8pt scale 1.2` moves the box
    /// and then scales it, so each later op premultiplies the one before. Building this the other way
    /// round is a visibly different transform on any non-uniform scale and invisible on a rotation,
    /// which is why the order is asserted in a test rather than trusted to the doc.
    fn from_str(s: &str) -> Result<Self, String> {
        let ops = riode_grammar::geometry::parse_transform(s).map_err(|error| error.to_string())?;
        let mut built: Option<Transform> = None;
        for op in ops {
            let step = match op {
                riode_grammar::geometry::TransformOp::Translate { x, y } => {
                    Transform::from_translation(x, y)
                }
                riode_grammar::geometry::TransformOp::Scale { sx, sy } => {
                    Transform::from_scale(sx, sy)
                }
                riode_grammar::geometry::TransformOp::Rotate { degrees } => {
                    Transform::from_rotation_degrees(degrees)
                }
            };
            built = Some(match built {
                None => step,
                Some(previous) => step.multiply(&previous),
            });
        }
        built.ok_or_else(|| "expected a transform: `translate x y`, `scale s`, `rotate deg`".to_string())
    }
}

impl From<&str> for Transform {
    /// A malformed transform is a dev failure, never a silent identity: it panics in debug and
    /// leaves the box untransformed in release. The loud half is the point — a box that lost its
    /// scale reads as a layout question, which is the reading this twin exists to prevent.
    fn from(s: &str) -> Self {
        match s.parse::<Transform>() {
            Ok(transform) => transform,
            Err(message) => {
                debug_assert!(false, "invalid transform `{s}`: {message}");
                Transform::IDENTITY
            }
        }
    }
}

#[cfg(test)]
mod transform_grammar_tests {
    use super::*;

    #[test]
    fn the_twin_agrees_with_the_constructors() {
        assert_eq!(
            "translate 4pt 8pt".parse::<Transform>(),
            Ok(Transform::from_translation(4.0, 8.0))
        );
        assert_eq!(
            "scale 1.2".parse::<Transform>(),
            Ok(Transform::from_scale(1.2, 1.2)),
            "one number is uniform"
        );
        assert_eq!(
            "translate 4pt".parse::<Transform>(),
            Ok(Transform::from_translation(4.0, 0.0)),
            "CSS's one-number translate"
        );
    }

    /// The list applies left to right, so the last op is the outer matrix.
    #[test]
    fn the_list_folds_left_to_right() {
        let parsed = "translate 4pt 8pt scale 1.2".parse::<Transform>().expect("a chain");
        let by_hand = Transform::from_scale(1.2, 1.2).multiply(&Transform::from_translation(4.0, 8.0));
        assert_eq!(parsed, by_hand);
        let reversed = Transform::from_translation(4.0, 8.0).multiply(&Transform::from_scale(1.2, 1.2));
        assert_ne!(parsed, reversed, "the order is observable");
    }

    #[test]
    fn a_refusal_names_the_words() {
        let error = "skew 4".parse::<Transform>().expect_err("no skew in the matrix");
        assert!(error.contains("matrix has none yet"), "{error}");
        assert!("".parse::<Transform>().is_err());
    }
}
