// Responsibility: Who shares a box's bands, and the extent list the parent resolved for it.

//! A box that names a sharing group asks its siblings *naming the same group* to agree on where its
//! bands end. It is the one layout fact an author states that another box has to answer: the group
//! name is the author's, and the resolved list is the parent's, so both live here rather than one
//! living in the style and the other nowhere.
//!
//! Two spellings, one per axis, and they are physical: `share-rows="product"` is a box whose
//! children stack into **rows** (a `<col>`), `share-cols="product"` one that stacks into columns
//! (a `<row>`). A box that names the axis it does not stack on has nothing to share, which the
//! layout pass reports rather than guesses.
//!
//! The resolved lists are `TrackList`s because that is exactly what they are: the parent computes
//! `40 | 60 | 24` from the group and hands it to each member as if the author had written `rows=`.
//! Everything downstream — band placement, `items`, `content`, `span` — then runs unchanged.

use crate::foundation::{Direction, TrackList};

/// A box's sharing declarations, and the lists the parent resolved against them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sharing {
    /// The group this box's **rows** are shared with — `share-rows="product"`.
    pub rows: Option<String>,
    /// The group this box's **columns** are shared with — `share-cols="product"`.
    pub cols: Option<String>,
    /// The row extents the parent resolved for [`rows`](Self::rows). Written by the parent's pass,
    /// never by the author: it is the group's answer, not this box's.
    pub shared_rows: Option<TrackList>,
    /// The column extents the parent resolved for [`cols`](Self::cols).
    pub shared_cols: Option<TrackList>,
}

impl Sharing {
    /// Nobody shares anything.
    pub const NONE: Self = Self {
        rows: None,
        cols: None,
        shared_rows: None,
        shared_cols: None,
    };

    /// The group this box names along the axis it stacks into.
    pub fn group(&self, dir: Direction) -> Option<&str> {
        match dir {
            Direction::Vertical => self.rows.as_deref(),
            Direction::Horizontal => self.cols.as_deref(),
        }
    }

    /// The list its parent resolved for that axis.
    pub fn resolved(&self, dir: Direction) -> Option<&TrackList> {
        match dir {
            Direction::Vertical => self.shared_rows.as_ref(),
            Direction::Horizontal => self.shared_cols.as_ref(),
        }
    }

    /// The axis this box names that it does **not** stack into, if it names one.
    ///
    /// A `<col>` that states `share-cols` claims to share the columns its children stack into, and
    /// they stack into rows: the name is refused rather than reinterpreted, because a physical
    /// spelling that silently means the other axis is the one thing this vocabulary does not do.
    pub fn misnamed(&self, dir: Direction) -> Option<&'static str> {
        match dir {
            Direction::Vertical if self.cols.is_some() => Some("share-cols"),
            Direction::Horizontal if self.rows.is_some() => Some("share-rows"),
            _ => None,
        }
    }

    /// Whether anything is stated at all — the cheap check the parent makes per child.
    pub fn is_stated(&self) -> bool {
        self.rows.is_some() || self.cols.is_some()
    }
}
