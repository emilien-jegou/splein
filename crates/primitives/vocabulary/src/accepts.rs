// Responsibility: One answer to "does this tag take this name", and the sentence both readers print.

//! The macro's refusal and the editor's card are two voices of one judgement, so the judgement is
//! here and each voice adds only what belongs to it: the macro prefixes `view!: `, the editor wraps
//! the sentence in a card.
//!
//! The scope is honest rather than total. What this answers is the *ownership* question the tables
//! can settle — the flow vocabulary belongs to a tag that states an axis, and an axis keyword belongs
//! to a tag, not to a group that is not one — because that is the family that drifted: the server
//! decided it once in a copy of its own, and the copy was wrong for a whole release.
//!
//! It deliberately does not try to be a validator. A name this crate's tables do not carry may be a
//! component's argument, an event (`on:click`), an element's own field (`<img src>`), or a typo, and
//! only the last of those is a mistake — so [`Verdict::Unknown`] is what the editor may one day
//! diagnose, never what the macro refuses on.

use crate::props;
use crate::tags;

/// Which way a name belongs to a different tag than the one it was written on.
///
/// Three cases because there are three sentences, and each says something the author can act on:
/// move it to a tag with an axis, drop it because the tag already states its axis, or write the axis
/// as the tag instead of as an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// A flow property (`gap`, `justify`, `items`, `place`, …) on a group that states no axis.
    FlowNeedsAnAxisTag,
    /// An axis keyword (`col`, `row`) on a tag that already presets its main axis.
    AxisAlreadyStated,
    /// An axis keyword on something that is not a group at all: the axis is the tag, not a property.
    AxisNeedsAnAxisTag,
}

impl Mismatch {
    /// The sentence a reader is shown — the macro's error body, the editor's card.
    ///
    /// One string, so the two cannot disagree about the same mistake, and neither can be a paraphrase
    /// of a rule the other does not enforce.
    #[must_use]
    pub fn reason(self, tag: &str, name: &str) -> String {
        match self {
            Self::FlowNeedsAnAxisTag => format!(
                "`{name}` states how a container's children flow, so it belongs to `<col>`/`<row>`, \
                 not `<{tag}>`"
            ),
            Self::AxisAlreadyStated => {
                format!("`<{tag}>` already states its main axis; drop `{name}`")
            }
            Self::AxisNeedsAnAxisTag => {
                format!("`{name}` is not an attribute: state the axis with `<col>` or `<row>`")
            }
        }
    }
}

/// What this crate can say about `name` on `tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Either the tag takes the name, or the tables have no opinion — a component's argument, an
    /// event, a name an element owns itself. Neither reader refuses on this.
    Accepted,
    /// The name is one of the flow family's, and the tag it was written on is not the tag it belongs
    /// to.
    Elsewhere(Mismatch),
    /// A builtin tag, and a plain name its tables do not carry. Not a refusal: the editor may report
    /// it, and the macro's own setter lookup is what refuses an unknown name at compile time.
    Unknown,
}

/// Whether `tag` takes `name`, and if not, why.
///
/// The order matters and it is the axis family's: an axis keyword is checked first, because `col` is
/// also how a container flows its children and only the first reading is the one that can be moved.
#[must_use]
pub fn accepts(tag: &str, name: &str) -> Verdict {
    let name = name.strip_suffix('?').unwrap_or(name);
    if props::axis(name) {
        return if tags::axis_preset_tag(tag) {
            Verdict::Elsewhere(Mismatch::AxisAlreadyStated)
        } else {
            Verdict::Elsewhere(Mismatch::AxisNeedsAnAxisTag)
        };
    }
    if props::flow(name) && tags::axisless_group_tag(tag) {
        return Verdict::Elsewhere(Mismatch::FlowNeedsAnAxisTag);
    }
    // A qualified name (`text:fs`, `on:click`) belongs to a namespace, and a name the element owns is
    // not the table's to give away — both are outside what this can judge.
    let qualified = name.contains(':');
    if qualified || props::declares(name) || props::leaf_owned(tag, name) {
        return Verdict::Accepted;
    }
    if tags::tag(tag).is_some() {
        Verdict::Unknown
    } else {
        // A component: its arguments live in the app's crate, so silence is the only honest answer.
        Verdict::Accepted
    }
}

#[cfg(test)]
#[path = "accepts_tests.rs"]
mod accepts_tests;
