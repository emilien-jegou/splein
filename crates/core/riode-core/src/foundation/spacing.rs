// Single responsibility: External margin, internal padding, and inter-element gap spatial models.

use super::units::{Length, Px};
use super::Finite;
use riode_grammar::box_spacing::Side;

// ── Precedence, not "last non-zero" ─────────────────────────────────────────
//
// A side carries *how* it was declared, because zero is a value: `p=16 px=0` is a box with 16
// vertical and no horizontal padding, and the old "a zero means unset" rule could not express it —
// it kept the 16 and let write order decide the rest. The rank is CSS's own precedence, `all` <
// `px`/`py` < `pt`/..., with declaration order breaking ties. `UNSET` is a side nothing wrote, and
// it never wins.
const UNSET: u8 = 0;
const ALL: u8 = 1;
const AXIS: u8 = 2;
const SIDE: u8 = 3;

/// Which written form produced a box spacing — the precedence rank it carries.
///
/// The rank is CSS's own: a one-value form is the weakest, a vertical/horizontal pair beats it, and a
/// side named on its own beats both. It is here rather than inside a constructor because one
/// declaration may state some sides and *leave* others (`p=(8, _, _, 36)`), and the rank belongs to
/// the form, not to how many sides happen to be filled.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BoxForm {
    /// One value: every side, the weakest rank.
    One,
    /// A vertical/horizontal pair.
    Axis,
    /// Three or four values: sides named on their own, which outrank both forms above.
    Sides,
}

/// One side of a box spacing: a distance, or a share of the box that contains it.
///
/// The two are different *kinds* of answer, and each becomes a number in exactly one place,
/// [`Self::resolve`]. That is why the type carries the distinction instead of storing a flag beside a
/// value: a padding of `10%` is not a padding of some number of points nobody has found yet.
///
/// The distance half is [`Length`], so a side honours `pt` and `px` exactly as a stroke does — the
/// device-pixel rule is written once, in [`Length::resolve`], and a padding cannot disagree with the
/// gap beside it about what `1px` means.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Inset {
    /// A distance — points, or device pixels.
    Distance(Length),
    /// A fraction of the containing block's inline size: `10%` is `0.1`.
    Ratio(Finite),
}

impl Default for Inset {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Inset {
    /// No inset.
    pub const ZERO: Self = Self::Distance(Length::ZERO);

    /// The inset in points, against the inline size it is a share of.
    ///
    /// A share of an *indefinite* size is zero rather than a guess, which is CSS's own rule for a
    /// percentage against an auto-sized containing block: a percentage never contributes to
    /// determining the size it is measured against.
    ///
    /// A device distance reads the ambient scale factor, the same number paint uses: `1px` is one
    /// pixel of the surface, so it is `1 / scale` points. The engine publishes that number before any
    /// layout runs and republishes it on a scale change, which is why this is a read rather than a
    /// parameter — a padding has no engine handle, and threading one down would be the worse
    /// inversion (`foundation::platform`'s own note).
    pub fn resolve(self, against: Option<f32>) -> Px {
        match self {
            Self::Distance(distance) => distance.resolve(),
            // An indefinite size is `None` *or* an infinite one, which is how an unconstrained axis
            // arrives: both mean there is no width to take a share of, so the share is zero.
            Self::Ratio(ratio) => match against {
                Some(size) if size.is_finite() => Px::from(ratio.get() * size.max(0.0)),
                _ => Px::ZERO,
            },
        }
    }

    /// A distance in logical points, saturated so a non-length never becomes one.
    ///
    /// The doors the generated attribute code takes: a literal from `p="12pt"` is a distance, and one
    /// from `p="10%"` is a share — the two spellings are different *kinds*, so they get different
    /// constructors rather than one float and a flag.
    pub const fn distance(points: f32) -> Self {
        Self::Distance(Length::trusted(points))
    }

    /// A share of the containing block's inline size, `10%` stated as `0.1`.
    pub fn share(ratio: f32) -> Self {
        Self::Ratio(Finite::new(ratio).unwrap_or(Finite::constant(0.0)))
    }

    /// A distance in device pixels, resolved against the surface's scale when it is needed.
    pub fn pixel(pixels: f32) -> Self {
        Self::Distance(Length::pixels(pixels))
    }

    /// The distance this side states, for a side that is already resolved.
    ///
    /// A share with no box to take it of is nothing, which is the answer [`Self::resolve`] gives
    /// too — this is the same statement without a containing block to pass.
    pub const fn points(self) -> Px {
        match self {
            Self::Distance(Length::Points(points)) => Px::saturating(points.get()),
            Self::Distance(Length::Pixel(_)) | Self::Ratio(_) => Px::ZERO,
        }
    }

    /// Whether this inset states anything at all.
    pub fn is_zero(self) -> bool {
        match self {
            Self::Distance(distance) => distance.is_zero(),
            Self::Ratio(ratio) => ratio.get() == 0.0,
        }
    }
}

/// The grammar's spelling of a side, saturated into the type the layout runs on: a number that is not
/// a length is not representable here.
impl From<Side> for Inset {
    fn from(side: Side) -> Self {
        match side {
            Side::Points(points) => Self::Distance(Length::points(points)),
            Side::Percent(ratio) => {
                Self::Ratio(Finite::new(ratio).unwrap_or(Finite::constant(0.0)))
            }
            Side::Pixels(pixels) => Self::Distance(Length::pixels(pixels)),
        }
    }
}

/// A computed number is points: a device pixel is a spelling an author writes, never a value a
/// program produces.
impl From<f32> for Inset {
    fn from(value: f32) -> Self {
        Self::Distance(Length::points(value))
    }
}

/// One side's winner: the incoming value when it was declared at least as specifically as the one
/// already there.
const fn pick(mine: Inset, my_rank: u8, theirs: Inset, their_rank: u8) -> Inset {
    if their_rank >= my_rank && their_rank > UNSET {
        theirs
    } else {
        mine
    }
}

macro_rules! four_sided {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        ///
        /// The four sides are [`Inset`]s, so an inset that is `NaN` or negative is not
        /// representable: the constructors saturate, and the entry points a view reaches (`p=`,
        /// `px=`, a theme string, a stored preference) all come through them. What the layout passes
        /// consume is [`Self::horizontal`] and [`Self::vertical`], which take the containing block's
        /// inline size — the one number a percentage needs, and the only reason an inset is not
        /// already a float.
        #[derive(Copy, Clone, Debug, Default)]
        pub struct $name {
            pub top: Inset,
            pub right: Inset,
            pub bottom: Inset,
            pub left: Inset,
            /// How each side was declared, top/right/bottom/left. Deliberately outside equality:
            /// re-declaring the same geometry must not read as a change.
            rank: [u8; 4],
        }

        #[bon::bon]
        impl $name {
            pub const ZERO: Self = Self {
                top: Inset::ZERO,
                right: Inset::ZERO,
                bottom: Inset::ZERO,
                left: Inset::ZERO,
                rank: [UNSET; 4],
            };

            /// The four sides, each stated or not, at the rank the written form carries.
            ///
            /// `None` is a side the author wrote `_` for: it is *unstated* rather than zero, so
            /// whatever else declares it wins and this value stays out of the way.
            pub const fn of(form: BoxForm, sides: [Option<Inset>; 4]) -> Self {
                const fn rank(form: BoxForm) -> u8 {
                    match form {
                        BoxForm::One => ALL,
                        BoxForm::Axis => AXIS,
                        BoxForm::Sides => SIDE,
                    }
                }
                const fn side(value: Option<Inset>) -> Inset {
                    match value {
                        Some(value) => value,
                        None => Inset::ZERO,
                    }
                }
                const fn declared(value: Option<Inset>, rank: u8) -> u8 {
                    match value {
                        Some(_) => rank,
                        None => UNSET,
                    }
                }
                Self {
                    top: side(sides[0]),
                    right: side(sides[1]),
                    bottom: side(sides[2]),
                    left: side(sides[3]),
                    rank: [
                        declared(sides[0], rank(form)),
                        declared(sides[1], rank(form)),
                        declared(sides[2], rank(form)),
                        declared(sides[3], rank(form)),
                    ],
                }
            }

            /// The same points on every side.
            ///
            /// Every `f32` constructor saturates through [`Px`], so a number that is not a length
            /// never becomes one: these are the doors a view, a theme or a stored preference reaches.
            pub const fn all(val: f32) -> Self {
                let val = Inset::distance(val);
                Self {
                    top: val,
                    right: val,
                    bottom: val,
                    left: val,
                    rank: [ALL; 4],
                }
            }

            pub const fn symmetric(y: f32, x: f32) -> Self {
                let (y, x) = (Inset::distance(y), Inset::distance(x));
                Self {
                    top: y,
                    right: x,
                    bottom: y,
                    left: x,
                    rank: [AXIS; 4],
                }
            }

            pub const fn xy(x: f32, y: f32) -> Self {
                Self::symmetric(y, x)
            }

            pub const fn x(val: f32) -> Self {
                let val = Inset::distance(val);
                Self {
                    top: Inset::ZERO,
                    right: val,
                    bottom: Inset::ZERO,
                    left: val,
                    rank: [UNSET, AXIS, UNSET, AXIS],
                }
            }

            pub const fn y(val: f32) -> Self {
                let val = Inset::distance(val);
                Self {
                    top: val,
                    right: Inset::ZERO,
                    bottom: val,
                    left: Inset::ZERO,
                    rank: [AXIS, UNSET, AXIS, UNSET],
                }
            }

            pub const fn top(val: f32) -> Self {
                Self {
                    top: Inset::distance(val),
                    ..Self::ZERO
                }
                .with_rank(0)
            }

            pub const fn right(val: f32) -> Self {
                Self {
                    right: Inset::distance(val),
                    ..Self::ZERO
                }
                .with_rank(1)
            }

            pub const fn bottom(val: f32) -> Self {
                Self {
                    bottom: Inset::distance(val),
                    ..Self::ZERO
                }
                .with_rank(2)
            }

            pub const fn left(val: f32) -> Self {
                Self {
                    left: Inset::distance(val),
                    ..Self::ZERO
                }
                .with_rank(3)
            }

            const fn with_rank(mut self, side: usize) -> Self {
                self.rank[side] = SIDE;
                self
            }

            #[builder]
            pub const fn sides(top: f32, right: f32, bottom: f32, left: f32) -> Self {
                Self {
                    top: Inset::distance(top),
                    right: Inset::distance(right),
                    bottom: Inset::distance(bottom),
                    left: Inset::distance(left),
                    rank: [SIDE; 4],
                }
            }

            /// One side as the author wrote it — points, device pixels, or a share of the block.
            ///
            /// The side setters (`pl="10%"`, `px="1px"`) reach these; the `f32` constructors above
            /// stay because a computed number is always points, and a `const` cannot ask the display.
            pub fn x_inset(val: Inset) -> Self {
                Self {
                    right: val,
                    left: val,
                    ..Self::ZERO
                }
                .with_ranks([UNSET, AXIS, UNSET, AXIS])
            }

            pub fn y_inset(val: Inset) -> Self {
                Self {
                    top: val,
                    bottom: val,
                    ..Self::ZERO
                }
                .with_ranks([AXIS, UNSET, AXIS, UNSET])
            }

            pub fn top_inset(val: Inset) -> Self {
                Self {
                    top: val,
                    ..Self::ZERO
                }
                .with_ranks([SIDE, UNSET, UNSET, UNSET])
            }

            pub fn right_inset(val: Inset) -> Self {
                Self {
                    right: val,
                    ..Self::ZERO
                }
                .with_ranks([UNSET, SIDE, UNSET, UNSET])
            }

            pub fn bottom_inset(val: Inset) -> Self {
                Self {
                    bottom: val,
                    ..Self::ZERO
                }
                .with_ranks([UNSET, UNSET, SIDE, UNSET])
            }

            pub fn left_inset(val: Inset) -> Self {
                Self {
                    left: val,
                    ..Self::ZERO
                }
                .with_ranks([UNSET, UNSET, UNSET, SIDE])
            }

            /// The ranks a declaration carries, top-first.
            ///
            /// An axis states two sides and marks exactly those two — marking the wrong pair is a
            /// silent merge bug rather than a type error, which is why the pair is written at the
            /// constructor that knows which axis it is.
            const fn with_ranks(mut self, rank: [u8; 4]) -> Self {
                self.rank = rank;
                self
            }

            /// The four sides as the grammar wrote them.
            pub const fn insets(&self) -> [Inset; 4] {
                [self.top, self.right, self.bottom, self.left]
            }

            /// Whether this spacing states nothing at all.
            pub fn is_zero(&self) -> bool {
                self.insets().iter().all(|side| side.is_zero())
            }

            /// The same four sides with every share resolved, against the inline size they are a
            /// share of — for the passes that read a whole box more than once.
            pub fn resolved(&self, against: Option<f32>) -> Self {
                let side = |value: Inset| {
                    Inset::Distance(super::units::Length::from(value.resolve(against)))
                };
                Self {
                    top: side(self.top),
                    right: side(self.right),
                    bottom: side(self.bottom),
                    left: side(self.left),
                    rank: self.rank,
                }
            }

            /// Overlays `over` on `self` by precedence: a more specific declaration wins whatever
            /// the write order, and an equal one wins because it was written later.
            pub const fn merged(self, over: Self) -> Self {
                Self {
                    top: pick(self.top, self.rank[0], over.top, over.rank[0]),
                    right: pick(self.right, self.rank[1], over.right, over.rank[1]),
                    bottom: pick(self.bottom, self.rank[2], over.bottom, over.rank[2]),
                    left: pick(self.left, self.rank[3], over.left, over.rank[3]),
                    rank: [
                        if over.rank[0] >= self.rank[0] && over.rank[0] > UNSET {
                            over.rank[0]
                        } else {
                            self.rank[0]
                        },
                        if over.rank[1] >= self.rank[1] && over.rank[1] > UNSET {
                            over.rank[1]
                        } else {
                            self.rank[1]
                        },
                        if over.rank[2] >= self.rank[2] && over.rank[2] > UNSET {
                            over.rank[2]
                        } else {
                            self.rank[2]
                        },
                        if over.rank[3] >= self.rank[3] && over.rank[3] > UNSET {
                            over.rank[3]
                        } else {
                            self.rank[3]
                        },
                    ],
                }
            }

            /// The inline insets, in points, against the containing block's inline size.
            ///
            /// Both horizontal sides are shares of the **inline** size, as CSS resolves
            /// `padding: 10%` — the same number for a left and a right inset, not one for each axis.
            pub fn horizontal(&self, against: Option<f32>) -> f32 {
                self.left.resolve(against).get() + self.right.resolve(against).get()
            }

            /// The block insets, in points, against the same inline size.
            ///
            /// CSS resolves a percentage *top* and *bottom* against the containing block's **width**
            /// too, which is why a padding of `10%` is a square on a tall box. That is surprising
            /// enough to say twice: `against` is always the inline size.
            pub fn vertical(&self, against: Option<f32>) -> f32 {
                self.top.resolve(against).get() + self.bottom.resolve(against).get()
            }

            /// The four sides as the floats layout arithmetic runs on, share and all resolved
            /// against `against` — top, right, bottom, left.
            pub fn to_array(&self, against: Option<f32>) -> [f32; 4] {
                [
                    self.top.resolve(against).get(),
                    self.right.resolve(against).get(),
                    self.bottom.resolve(against).get(),
                    self.left.resolve(against).get(),
                ]
            }
        }

        impl PartialEq for $name {
            /// Equality is over the sides *as written*: `10%` and `10pt` are different spacings, so
            /// they cannot collapse into one number here.
            fn eq(&self, other: &Self) -> bool {
                self.insets() == other.insets()
            }
        }
    };
}

four_sided!(
    Margin,
    "External spacing offset applied around element bounding boxes."
);
four_sided!(
    Padding,
    "Internal spacing inset applied inside an element's bounding box."
);

impl From<Margin> for Padding {
    fn from(m: Margin) -> Self {
        Self {
            top: m.top,
            right: m.right,
            bottom: m.bottom,
            left: m.left,
            rank: m.rank,
        }
    }
}

crate::impl_value_from_number!(Padding, Padding::all);

/// The space between a container's children.
///
/// **Physical, in CSS's order**: `gap="8pt 16pt"` is eight points between rows and sixteen between
/// columns — `row-gap` then `column-gap` — in every container, whatever `direction` its children
/// flow in. That is what `gap: 8px 16px` means in CSS and what `p="10pt 20pt"` means one prop over, so
/// an author who has learned one has learned all of them.
///
/// It used to be *logical* (`main`, `cross`), which read the same string as vertical-then-horizontal
/// in a `<col>` and horizontal-then-vertical in a `<row>`: the only spacing prop in the family whose
/// numbers changed meaning with the container. [`LayoutConfig::effective_gap`] resolves the two
/// axes against the direction once, so the layout passes ask for main/cross and never have to know.
///
/// [`LayoutConfig::effective_gap`]: crate::foundation::LayoutConfig::effective_gap
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Gap {
    /// The same space in both directions.
    Fixed(Length),
    /// Rows then columns — CSS's `<row-gap> <column-gap>`.
    Split {
        vertical: Length,
        horizontal: Length,
    },
}

impl Gap {
    /// The same gap along both axes.
    pub fn both(distance: impl Into<Length>) -> Self {
        Gap::Fixed(distance.into())
    }

    /// The rows' gap as written — a `pt` or a `px`, still unresolved.
    pub const fn vertical(self) -> Length {
        match self {
            Gap::Fixed(distance) => distance,
            Gap::Split { vertical, .. } => vertical,
        }
    }

    /// The columns' gap as written, same rule.
    pub const fn horizontal(self) -> Length {
        match self {
            Gap::Fixed(distance) => distance,
            Gap::Split { horizontal, .. } => horizontal,
        }
    }

    /// The gap between rows, in logical px.
    pub fn vertical_px(self) -> f32 {
        self.vertical().resolve().get()
    }

    /// The gap between columns, in logical px.
    pub fn horizontal_px(self) -> f32 {
        self.horizontal().resolve().get()
    }

    /// The gap as the layout passes want it — `(main, cross)` for a flow in `direction`.
    ///
    /// The one place the physical pair becomes a flow-relative one, so the two axes cannot be
    /// swapped in one pass and not the other.
    pub fn along(self, direction: super::alignment::Direction) -> (f32, f32) {
        match direction {
            super::alignment::Direction::Horizontal => (self.horizontal_px(), self.vertical_px()),
            super::alignment::Direction::Vertical => (self.vertical_px(), self.horizontal_px()),
        }
    }
}

impl Default for Gap {
    fn default() -> Self {
        Self::Fixed(Length::ZERO)
    }
}
crate::impl_value_from_number!(Gap, Gap::both);

impl From<&str> for Gap {
    /// The run-time twin of `gap="…"`, parsed by the same function the attribute
    /// uses — `riode_grammar::gap::parse` — so the two cannot accept different
    /// inputs.
    ///
    /// It does not panic. This is the path for a string that only exists at run
    /// time (a config value, a stored preference), and a gap is not worth
    /// taking the process down for: an unparseable value logs once and becomes
    /// the closed gap, which is what the old implementation answered for
    /// everything it could not read anyway.
    fn from(s: &str) -> Self {
        match riode_grammar::gap::parse(s) {
            Ok(spec) => match spec.horizontal {
                None => Gap::both(spec.vertical),
                Some(horizontal) => Gap::Split {
                    vertical: spec.vertical.into(),
                    horizontal: horizontal.into(),
                },
            },
            Err(error) => {
                crate::foundation::conversions::warn_refused("gap", s, &error);
                Gap::default()
            }
        }
    }
}

crate::impl_from_string_via_str!(Gap);

/// The run-time twin of `p=`/`m=` — one to four values, the same parser the attribute uses.
///
/// This used to take one value and answer `ZERO` for anything else, so `p="10pt 20pt"` compiled and
/// `Padding::from("10pt 20pt")` silently lost the inset. The arity decides which constructor runs,
/// because that is what carries the per-side precedence rank (`all` < axis < side) — the same rule
/// that lets `p="10pt 20pt"` and `px={4}` disagree in a defined way.
macro_rules! box_spacing_from_str {
    ($name:ident) => {
        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                match riode_grammar::box_spacing::parse(s) {
                    // One lowering for both spellings and for every form: the sides as written, and
                    // the form, which is what carries the rank.
                    Ok(spec) => $name::of(
                        match spec.arity {
                            riode_grammar::box_spacing::Arity::All => BoxForm::One,
                            riode_grammar::box_spacing::Arity::Axis => BoxForm::Axis,
                            riode_grammar::box_spacing::Arity::Sides => BoxForm::Sides,
                        },
                        spec.sides().map(|side| side.map(Inset::from)),
                    ),
                    Err(error) => {
                        crate::foundation::conversions::warn_refused("box spacing", s, &error);
                        $name::ZERO
                    }
                }
            }
        }
    };
}

box_spacing_from_str!(Margin);
box_spacing_from_str!(Padding);
// The number/`String` sides are separate: `Padding`'s `f32`/`i32`/`u32` conversions are declared
// where the type is, and re-emitting them here would be a second implementation of the same impl.
crate::impl_value_from_number!(Margin, Margin::all);
crate::impl_from_string_via_str!(Margin);
crate::impl_from_string_via_str!(Padding);

#[cfg(test)]
#[path = "spacing_grammar_tests.rs"]
mod box_spacing_tests;

#[cfg(test)]
mod gap_grammar_tests {
    use super::*;

    /// The inputs both entry points must read the same way. One parser now, so the fixture is
    /// short — but it still proves the divergence is gone, and the refusals prove the two rules a
    /// written length obeys hold on this path as well as at the attribute.
    #[test]
    fn the_run_time_twin_reads_what_the_attribute_reads() {
        assert_eq!(Gap::from("8pt"), Gap::both(8.0));
        // A device unit is one of the two a gap takes, and it arrives still a pixel: half of a gap
        // that is resolved here and half there would be two rules.
        assert_eq!(Gap::from("8px"), Gap::both(Length::pixels(8.0)));
        let pair = Gap::Split {
            vertical: Length::from(8.0),
            horizontal: Length::from(16.0),
        };
        assert_eq!(Gap::from("8pt 16pt"), pair);
    }

    /// A value that arrives at run time degrades instead of taking the process
    /// down — that is the whole difference between this path and the attribute,
    /// which cannot receive a bad value at all. A written length that states no unit joins the
    /// list: `gap=8` is the short form, `"8"` is not a gap.
    #[test]
    fn an_unreadable_value_degrades_instead_of_panicking() {
        assert_eq!(Gap::from("wide"), Gap::default());
        // A share is the one spelling this path refuses on purpose — see the grammar's sentence.
        assert_eq!(Gap::from("5%"), Gap::default());
        assert_eq!(Gap::from("8"), Gap::default());
        assert_eq!(Gap::from("8 16"), Gap::default());
        assert_eq!(Gap::from("8pt 16pt 24pt"), Gap::default());
        // `_` is a box's word, and a gap says so rather than reading it as a distance.
        assert_eq!(Gap::from("8pt _"), Gap::default());
        assert_eq!(Gap::from(""), Gap::default());
    }
}

#[cfg(test)]
mod precedence_tests {
    use super::*;

    /// The gate for declared zero beating a wider declaration: `p=16 px=0` is a box with no
    /// horizontal padding.
    #[test]
    fn a_declared_zero_beats_a_wider_declaration() {
        let padding = Padding::ZERO
            .merged(Padding::all(16.0))
            .merged(Padding::x(0.0));
        assert_eq!(padding.horizontal(None), 0.0, "px=0 is a value");
        assert_eq!(padding.vertical(None), 32.0, "the p=16 sides are untouched");
    }

    /// And precedence does not depend on the order the author wrote them in: a side beats an axis
    /// beats `all`, whenever each was written.
    #[test]
    fn a_side_wins_whatever_the_write_order() {
        let written_first = Padding::ZERO
            .merged(Padding::top(4.0))
            .merged(Padding::all(16.0));
        assert_eq!(
            written_first.top.resolve(None).get(),
            4.0,
            "an `all` written later cannot reach a side"
        );
        let written_last = Padding::ZERO
            .merged(Padding::all(16.0))
            .merged(Padding::top(4.0));
        assert_eq!(written_last.top.resolve(None).get(), 4.0);
    }

    #[test]
    fn two_of_the_same_rank_keep_the_later() {
        let padding = Padding::ZERO
            .merged(Padding::x(8.0))
            .merged(Padding::x(0.0));
        assert_eq!(padding.right.resolve(None).get(), 0.0);
    }

    /// Equality is geometry, not provenance: re-declaring the same box must not read as a change.
    #[test]
    fn rank_is_not_part_of_equality() {
        let declared = Padding::ZERO.merged(Padding::all(0.0));
        assert_eq!(declared, Padding::ZERO);
        let other = Margin::ZERO.merged(
            Margin::sides()
                .top(1.0)
                .right(2.0)
                .bottom(3.0)
                .left(4.0)
                .call(),
        );
        assert_eq!(other.to_array(None), [1.0, 2.0, 3.0, 4.0]);
    }
}
