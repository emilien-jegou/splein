// Responsibility: Child segment representation, flat segment concatenation, and collection iterators.

use super::element::Element;
use super::super::reactive::scope_identity::{KeyId, ScopeIdentity, ScopeKey};
use std::rc::Rc;

/// The key a row has when the list is keyed by position.
///
/// A type of its own rather than a bare `usize`: an index-keyed list and a list
/// keyed by an integer id would otherwise be one scope per number, and the two
/// lists would share rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct IndexKey(pub(crate) usize);

#[derive(Clone)]
pub enum ChildSegment {
    Static(Vec<Element>),
    Dynamic(Rc<dyn Fn() -> Vec<Element>>),
}

impl ChildSegment {
    /// Builds a dynamic keyed list. Each item's identity scopes component
    /// hooks independently of its current position in the list.
    pub fn keyed<S, R, K, KeyFn, F>(items: R, key_fn: KeyFn, row: F) -> Self
    where
        R: IntoItems<S> + 'static,
        S: 'static,
        K: ScopeKey,
        KeyFn: Fn(&S) -> K + 'static,
        F: Fn(usize, S) -> Vec<ChildSegment> + 'static,
    {
        Self::Dynamic(Rc::new(move || {
            items
                .into_items()
                .enumerate()
                .flat_map(|(i, item)| {
                    // The key is the item's identity, not its rendering: the key
                    // type travels with the value, so two keys that read alike
                    // are still two rows.
                    let identity = KeyId::new(key_fn(&item));
                    let (scope, produced) = match crate::reactive::Cx::current() {
                        Some(cx) => {
                            let (scope, produced) =
                                cx.enter_keyed_scoped(identity.clone(), || row(i, item));
                            (Some(scope), produced)
                        }
                        None => (None, row(i, item)),
                    };
                    row_children(produced, scope.as_ref(), Some(&identity))
                })
                .collect()
        }))
    }

    pub fn keyed_index<S, R, F>(items: R, row: F) -> Self
    where
        R: IntoItems<S> + 'static,
        S: 'static,
        F: Fn(usize, S) -> Vec<ChildSegment> + 'static,
    {
        Self::Dynamic(Rc::new(move || {
            items
                .into_items()
                .enumerate()
                .flat_map(|(i, s)| {
                    let (scope, produced) = match crate::reactive::Cx::current() {
                        Some(cx) => {
                            let (scope, produced) = cx.enter_keyed_scoped(IndexKey(i), || row(i, s));
                            (Some(scope), produced)
                        }
                        None => (None, row(i, s)),
                    };
                    row_children(produced, scope.as_ref(), None)
                })
                .collect()
        }))
    }
}

/// Flattens one row into the elements it contributed, naming the scope that owns them.
///
/// Two things happen here and they happen late, on purpose: they are properties of *the row*, not
/// of any element the row's author wrote.
///
/// - **The child key is namespaced** under the row's item identity, so two rows of one list cannot
///   land on one element key.
/// - **The row's hook scope is stamped on every element it produced**, so a removal can find the
///   state the row filed. The list is the only place that knows these elements are one row, which
///   is why the stamp cannot live in the elements themselves.
fn row_children(
    produced: Vec<ChildSegment>,
    scope: Option<&ScopeIdentity>,
    identity: Option<&KeyId>,
) -> Vec<Element> {
    flatten_segments(&produced)
        .into_iter()
        .enumerate()
        .map(|(child_index, child)| {
            let child = match identity {
                Some(identity) => {
                    let child_key = child
                        .key()
                        .map(|key| key.as_str().to_string())
                        .unwrap_or_else(|| child_index.to_string());
                    child.with_key(format!("{identity}:child:{child_key}"))
                }
                None => child,
            };
            match scope {
                Some(scope) => child.with_owner_scope(scope.clone()),
                None => child,
            }
        })
        .collect()
}

pub fn flatten_segments(segments: &[ChildSegment]) -> Vec<Element> {
    let mut out = Vec::new();
    for seg in segments {
        match seg {
            ChildSegment::Static(els) => out.extend(els.clone()),
            ChildSegment::Dynamic(f) => out.extend(f()),
        }
    }
    out
}

pub trait IntoItems<T> {
    type Iter: Iterator<Item = T>;
    #[allow(clippy::wrong_self_convention)]
    fn into_items(&self) -> Self::Iter;
}

impl<Idx: Clone> IntoItems<Idx> for std::ops::Range<Idx>
where
    std::ops::Range<Idx>: Iterator<Item = Idx> + Clone,
{
    type Iter = std::ops::Range<Idx>;
    fn into_items(&self) -> Self::Iter {
        self.clone()
    }
}

impl<Idx: Clone> IntoItems<Idx> for std::ops::RangeInclusive<Idx>
where
    std::ops::RangeInclusive<Idx>: Iterator<Item = Idx> + Clone,
{
    type Iter = std::ops::RangeInclusive<Idx>;
    fn into_items(&self) -> Self::Iter {
        self.clone()
    }
}

impl<T: Clone> IntoItems<T> for Vec<T> {
    type Iter = std::vec::IntoIter<T>;
    fn into_items(&self) -> Self::Iter {
        self.clone().into_iter()
    }
}

impl<T: Clone, const N: usize> IntoItems<T> for [T; N] {
    type Iter = std::array::IntoIter<T, N>;
    fn into_items(&self) -> Self::Iter {
        self.clone().into_iter()
    }
}

impl<T: Clone + 'static> IntoItems<T> for crate::reactive::Signal<Vec<T>> {
    type Iter = std::vec::IntoIter<T>;
    fn into_items(&self) -> Self::Iter {
        self.get().into_iter()
    }
}

impl<T: Clone + 'static> IntoItems<T> for crate::reactive::Computed<Vec<T>> {
    type Iter = std::vec::IntoIter<T>;
    fn into_items(&self) -> Self::Iter {
        self.get().into_iter()
    }
}

#[cfg(test)]
#[path = "children_keyed_tests.rs"]
mod keyed_tests;
