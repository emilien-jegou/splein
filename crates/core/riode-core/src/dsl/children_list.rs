// Responsibility: High-level reactive keyed child list generation.

use crate::dsl::children::ChildSegment;
use crate::dsl::element::Element;
use crate::foundation::Key;

pub fn keyed_list<T, F>(
    items: impl IntoIterator<Item = T>,
    key_fn: impl Fn(&T) -> Key,
    row_fn: F,
) -> ChildSegment
where
    F: Fn(T) -> Element + 'static,
    T: 'static,
{
    let elements: Vec<Element> = items
        .into_iter()
        .map(|item| {
            let key = key_fn(&item);
            row_fn(item).with_key(key)
        })
        .collect();
    ChildSegment::Static(elements)
}

pub fn index_keyed_list<T, F>(
    items: impl IntoIterator<Item = T>,
    row_fn: F,
) -> ChildSegment
where
    F: Fn(usize, T) -> Element + 'static,
    T: 'static,
{
    let elements: Vec<Element> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let key = Key::from(format!("index-{i}"));
            row_fn(i, item).with_key(key)
        })
        .collect();
    ChildSegment::Static(elements)
}
