// Main-axis direction, distribution, and cross-axis alignment models.

use super::track_list::{Track, TrackList};
use crate::foundation::spacing::Gap;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    Horizontal,
    Vertical,
}

/// Where a child sits on the cross axis.
///
/// Five positions and two of them are typographic: [`Alignment::Baseline`] and
/// [`Alignment::BaselineLast`] do not align boxes, they align the *type* inside boxes, which is why
/// they are the only two that need a measurement the box itself cannot answer. A row of `14` and
/// `24` runs centred on its boxes has two different descents below the centre line; on one baseline
/// the smaller run's type sits where a reader expects it.
///
/// The fallback is a rule, not an accident: a box that publishes nothing sits on its **trailing**
/// margin edge, which is what CSS synthesises a baseline from for a replaced or empty box.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
    Stretch,
    /// The box's first typographic baseline.
    Baseline,
    /// The box's last typographic baseline — for a title that wraps beside a one-line caption.
    BaselineLast,
}

impl Alignment {
    /// Whether this alignment places a baseline rather than an edge.
    ///
    /// The question the placement loops ask before they gather a baseline group: two boxes align on a
    /// baseline only if both of them asked to, and everything else in the line keeps its own rule.
    pub fn is_baseline(self) -> bool {
        matches!(self, Self::Baseline | Self::BaselineLast)
    }

    /// The two baselines a box publishes, before anything measures one.
    ///
    /// `true` reads the last one: a container that states `baseline(last)` wants the *trailing* line
    /// of each child, which for a single-line run is the same baseline and for a wrapped title is the
    /// one under its final line.
    pub fn wants_last_baseline(self) -> bool {
        self == Self::BaselineLast
    }
}

/// The two typographic baselines a box can publish, in its own content-box coordinates.
///
/// A leaf answers this from its shaped content (`Primitive::baseline`), and both numbers are what a
/// line of mixed sizes needs: `first` puts a run on a shared line, `last` does the same for a run
/// that wraps. Two and not one because a paragraph has one baseline per line and the interesting ones
/// are its ends.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct Baseline {
    /// The first line's baseline, measured from the content box's top edge.
    pub first: f32,
    /// The last line's baseline, on the same origin.
    pub last: f32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Distribution {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    /// Equal gaps between children, half-gaps at the ends (CSS `space-around`).
    Around,
    /// Equal gaps between children and at the ends (CSS `space-evenly`).
    Evenly,
}

/// Main-axis wrapping policy: does a full line start another one?
///
/// `None` (the default) keeps a single line: overflow shrinks towards the content floors, or
/// overflows. `Auto` buckets children into lines against the available main-axis space; the lines
/// stack along the cross axis separated by the cross gap, and cross-axis `Alignment` applies
/// *within* each line band, whose height is its tallest child.
///
/// This is the mechanism a track list replaces rather than joins: `wrap` partitions by *measured*
/// size and a track list by *stated* count, so `roadmap/layout-dsl.md` makes them exclusive.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Wrap {
    #[default]
    None,
    Auto,
}

/// Where a container puts the next item once its tracks are known.
///
/// `Sequential` — the default — is the reading every layout above shares: the next item goes in the
/// next cell, in order, and a full track line continues on the next one. `Masonry` keeps the lanes
/// and drops the rows: each item lands in the lane that is currently shortest, so a collection of
/// cards of unequal height interlocks instead of leaving holes.
///
/// `Dense` is the third word and the second half of the first: cells are still filled in reading
/// order, but the cursor restarts at the first cell for every item, so a hole left by a wide item is
/// filled by the next narrow one. It changes nothing about *which* cell an item fits in — only about
/// whether a skipped cell stays skipped.
///
/// Independent of *sizing*: the lanes are the resolved main-axis tracks, whatever sized them.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Pack {
    #[default]
    Sequential,
    Dense,
    Masonry,
}

impl Pack {
    /// Whether the placement cursor restarts for every item, which is the whole of `dense`.
    ///
    /// Read by [`crate::layout::grid::plan`] — a grid packs densely by forgetting where the last
    /// item ended, so the answer is one comparison rather than a second placement algorithm.
    pub fn is_dense(self) -> bool {
        self == Self::Dense
    }
}

/// A container's own flow, alignment and track declaration.
///
/// `Clone` and not `Copy`: [`TrackList`] is a shared slice. Every node's style is written from its
/// definition on each reconcile, so a list that cloned its tracks there would allocate per
/// container per frame; a shared slice makes the read a refcount bump.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutConfig {
    pub direction: Direction,
    pub gap: Gap,
    pub alignment: Alignment,
    pub distribution: Distribution,
    pub wrap: Wrap,
    /// Physical horizontal spacing (`gap_x`), overriding the main/cross split
    /// on the x axis in every direction (T5.5). `None` — nothing declared it.
    ///
    /// A [`Length`], not a number: the unit an author wrote survives to the fold below, so a
    /// physical axis can state a device pixel and be resolved with everything else.
    pub gap_x: Option<super::units::Length>,
    /// Physical vertical spacing (`gap_y`), same rule on the y axis.
    pub gap_y: Option<super::units::Length>,
    /// The horizontal tracks (`cols=`) (T4.3). `None` — the flow partitions by content instead.
    pub cols: Option<TrackList>,
    /// The vertical tracks (`rows=`), on the same vocabulary. On a `<col>` they partition the
    /// children into bands, exactly as `cols` does on a `<row>`; on a `<row>` they state the
    /// cross-axis tracks, which the band pass resolves against its own bands' heights.
    pub rows: Option<TrackList>,
    /// The horizontal *implicit* tracks (`auto-cols=`): the width of every track past the stated
    /// list. `None` — implicit tracks are content-sized, which is the default for every list.
    pub auto_cols: Option<Track>,
    /// The vertical implicit tracks (`auto-rows=`), on the same rule and the same one-track
    /// vocabulary. Both are physical, like `gap_x`/`gap_y`: `auto-rows` states vertical tracks
    /// whatever the tag's axis, so on a `<row>` it sizes the bands and on a `<col>` it sizes the
    /// rows the columns are made of.
    pub auto_rows: Option<Track>,
    /// Where the next item goes once the tracks are known (`pack=`): `Sequential` fills the cells in
    /// order, `Masonry` drops each item into the shortest lane.
    pub pack: Pack,
    /// How the wrapped line bands themselves distribute along the cross
    /// axis when the container is taller than its bands — CSS `align-content`
    /// (T3.6). `None` — bands stack from the cross start.
    pub content: Option<Distribution>,
    /// An arrangement the **app** owns, which replaces the flow entirely.
    ///
    /// `Some` means every field above is ignored for placement — the rule decides where each child
    /// goes, and the container's own sizing, padding, clipping and paint still apply
    /// ([`Arranger`](super::arranger::Arranger)). Static only: an arranger is compared by identity, so
    /// a different rule is a different layout and there is nothing for a live prop to re-read.
    pub arranger: Option<super::arranger::ArrangerRef>,
}

impl LayoutConfig {
    /// The narrowest constructor: no distribution, no wrapping.
    pub const fn new(direction: Direction, gap: Gap, alignment: Alignment) -> Self {
        Self::with_distribution(direction, gap, alignment, Distribution::Start)
    }

    /// Adds an explicit main-axis distribution; wrapping stays off.
    pub const fn with_distribution(
        direction: Direction,
        gap: Gap,
        alignment: Alignment,
        distribution: Distribution,
    ) -> Self {
        Self::with_wrap(direction, gap, alignment, distribution, Wrap::None)
    }

    /// The one initializer: every field is written here, so a new field cannot leave the
    /// narrower constructors stale.
    pub const fn with_wrap(
        direction: Direction,
        gap: Gap,
        alignment: Alignment,
        distribution: Distribution,
        wrap: Wrap,
    ) -> Self {
        Self {
            direction,
            gap,
            alignment,
            distribution,
            wrap,
            gap_x: None,
            gap_y: None,
            cols: None,
            rows: None,
            auto_cols: None,
            auto_rows: None,
            pack: Pack::Sequential,
            content: None,
            arranger: None,
        }
    }

    /// The flow-relative gap with the physical axes folded in: `gap_x` is the
    /// horizontal spacing and `gap_y` the vertical one, in every direction —
    /// a `col`'s `gap-x=16` spaces its children horizontally, never vertically
    /// (T5.5). An undeclared physical axis falls back to the `gap` value.
    pub fn effective_gap(&self) -> Gap {
        let base = match self.gap {
            Gap::Fixed(v) => Gap::Split {
                vertical: v,
                horizontal: v,
            },
            split => split,
        };
        match (self.gap_x, self.gap_y) {
            // Nothing declarative to override: the `gap` pair stands as written.
            (None, None) => base,
            // A physical axis stated on its own wins over the pair it is part of — the same rank
            // rule `px=` has over `p=`. Direction is not consulted: `gap_x` is horizontal in every
            // container, which is the whole reason it exists.
            (x, y) => Gap::Split {
                horizontal: x.unwrap_or_else(|| base.horizontal()),
                vertical: y.unwrap_or_else(|| base.vertical()),
            },
        }
    }
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self::new(Direction::Horizontal, Gap::default(), Alignment::Start)
    }
}

fn parse_direction(s: &str) -> Option<Direction> {
    match s.trim().to_lowercase().as_str() {
        "horizontal" | "row" | "x" => Some(Direction::Horizontal),
        "vertical" | "column" | "col" | "y" => Some(Direction::Vertical),
        _ => None,
    }
}

/// The `items=` vocabulary: the four alignments, each with the axis word that
/// names it.
///
/// One list, and the widest one: `items="middle"`, `"top"` and `"before"` are the
/// same words `<col items="middle">` accepts, because a grammar with two
/// vocabularies is a grammar with no contract — the `view!` attribute is checked
/// while compiling and this function is what a Rust caller reaches, and the two
/// must accept the same words.
fn parse_alignment(s: &str) -> Option<Alignment> {
    riode_grammar::place::alignment(s).map(alignment_from)
}

/// The `wrap=` vocabulary — `auto` or `none`, and nothing else.
///
/// The retired words (`wrap`, `nowrap`, `no`) are *not* accepted here either: this is the door a
/// theme file and a Rust caller come through, and a value the attribute refuses at compile time must
/// not be a value the run-time reader quietly understands.
fn parse_wrap(s: &str) -> Option<Wrap> {
    match s.trim().to_lowercase().as_str() {
        "auto" => Some(Wrap::Auto),
        "none" => Some(Wrap::None),
        _ => None,
    }
}

/// The `pack=` vocabulary: where the next item goes.
///
/// Two words, and the second is the one a gallery writes. `shortest` was the older name for masonry
/// placement in a plan that never shipped, so it is not an alias — a word nobody could have written
/// in a view is not a spelling to migrate.
fn parse_pack(s: &str) -> Option<Pack> {
    match s.trim().to_lowercase().as_str() {
        "sequential" => Some(Pack::Sequential),
        "dense" => Some(Pack::Dense),
        "masonry" => Some(Pack::Masonry),
        _ => None,
    }
}

/// The `place=` vocabulary: the cross-axis value first, the main-axis value
/// second — `<cross>` or `<cross> <main>` (CSS `place-content` order).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Place {
    pub items: Alignment,
    pub justify: Distribution,
}

impl Place {
    /// One value: both axes share it. A cross-only word (`stretch`) carries
    /// no main-axis meaning and falls back to `Start` there.
    ///
    /// The words are `riode-grammar::place`'s — the tables `place=`, `items=` and `justify=` share.
    pub fn single(value: &str) -> Option<Self> {
        let items = parse_alignment(value)?;
        let justify = parse_justify(value).unwrap_or(Distribution::Start);
        Some(Self { items, justify })
    }

    /// Two values, `<cross> <main>` as in CSS `place-content`.
    pub fn pair(value: &str) -> Option<Self> {
        let (cross, main) = value.split_once(' ')?;
        Some(Self {
            items: parse_alignment(cross)?,
            justify: parse_justify(main)?,
        })
    }
}

impl std::str::FromStr for Place {
    type Err = String;

    /// The `place=` grammar, read as a value — the same parser the attribute uses.
    ///
    /// `From<&str>` used to fall back to `Place::default()` on *any* invalid value, which is the
    /// silent half of the problem: a typo in a theme file laid the children out from the start and
    /// said nothing. Here the rejection is a sentence naming the axis and the words, and `From<&str>`
    /// keeps its policy — loud in debug, the default in release.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_grammar::place::parse(s).map_err(|error| error.to_string())?;
        Ok(Place {
            items: alignment_from(spec.items),
            justify: distribution_from(spec.justify),
        })
    }
}

/// The `Alignment` a grammar word names.
fn alignment_from(alignment: riode_grammar::place::Alignment) -> Alignment {
    match alignment {
        riode_grammar::place::Alignment::Start => Alignment::Start,
        riode_grammar::place::Alignment::Center => Alignment::Center,
        riode_grammar::place::Alignment::End => Alignment::End,
        riode_grammar::place::Alignment::Stretch => Alignment::Stretch,
        riode_grammar::place::Alignment::Baseline => Alignment::Baseline,
        riode_grammar::place::Alignment::BaselineLast => Alignment::BaselineLast,
    }
}

/// The `Distribution` a grammar word names.
fn distribution_from(distribution: riode_grammar::place::Distribution) -> Distribution {
    match distribution {
        riode_grammar::place::Distribution::Start => Distribution::Start,
        riode_grammar::place::Distribution::Center => Distribution::Center,
        riode_grammar::place::Distribution::End => Distribution::End,
        riode_grammar::place::Distribution::SpaceBetween => Distribution::SpaceBetween,
        riode_grammar::place::Distribution::Around => Distribution::Around,
        riode_grammar::place::Distribution::Evenly => Distribution::Evenly,
    }
}

impl From<&str> for Place {
    /// One token sets both axes, two tokens are `<cross> <main>`. A malformed value is a dev
    /// failure: it panics in debug and lays the children out from the start in release.
    fn from(value: &str) -> Self {
        match value.parse::<Self>() {
            Ok(place) => place,
            Err(message) => {
                debug_assert!(false, "invalid place `{value}`: {message}");
                Place::default()
            }
        }
    }
}

/// The `justify=` / `content=` vocabulary.
///
/// This is the one distribution parser — `Distribution::from_str` is wired to it
/// directly, so a word `view!` accepts cannot be one a Rust caller is refused.
fn parse_justify(s: &str) -> Option<Distribution> {
    riode_grammar::place::distribution(s).map(distribution_from)
}

// One parser per enum, one conversion policy for all five: `FromStr` reports the rejected
// spelling, `From<&str>` falls back to that enum's own default. The aliases live in the
// parsers above.
crate::parse_string_enum!(Direction, parse_direction, Direction::Horizontal, "bad direction");
crate::parse_string_enum!(Alignment, parse_alignment, Alignment::Start, "bad alignment");
crate::parse_string_enum!(
    Distribution,
    parse_justify,
    Distribution::Start,
    "bad distribution"
);
crate::parse_string_enum!(Wrap, parse_wrap, Wrap::None, "wrap is `auto` or `none`");
crate::parse_string_enum!(
    Pack,
    parse_pack,
    Pack::Sequential,
    "pack is `sequential`, `dense` or `masonry`"
);

#[cfg(test)]
#[path = "alignment_tests.rs"]
mod alignment_tests;
