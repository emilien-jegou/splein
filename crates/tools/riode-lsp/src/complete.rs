// Responsibility: Turning a cursor position into completion items and hover text, from the vocabulary.

use crate::scan::{context, Context};
use crate::vocabulary::Vocabulary;

/// One completion item, in the shape the protocol wants.
pub(crate) struct Item {
    /// What the editor inserts and lists.
    pub label: String,
    /// The list's right-hand column: `Tag`, `Property`, `Argument`, `Namespace`.
    pub kind: &'static str,
    /// The type or category shown beside the label.
    pub detail: String,
    /// The card shown when the item is highlighted.
    pub documentation: String,
}

/// Every item that belongs at `offset` in `text`.
pub(crate) fn items(vocabulary: &Vocabulary, text: &str, offset: usize) -> Vec<Item> {
    match context(text, offset) {
        Context::None => Vec::new(),
        Context::TagName { prefix } => vocabulary
            .tags()
            .filter(|tag| tag.name.starts_with(&prefix))
            .map(|tag| Item {
                label: tag.name.clone(),
                kind: "Tag",
                detail: tag.kinds.join(" · "),
                documentation: format!("`<{}>` — a {} element.", tag.name, tag.kinds.join(", ")),
            })
            .collect(),
        Context::Attribute { tag, prefix, written } => {
            let mut out: Vec<Item> = vocabulary
                .attributes(&tag)
                .into_iter()
                .filter(|attribute| attribute.name.starts_with(&prefix))
                .filter(|attribute| !written.contains(&attribute.name))
                .map(|attribute| Item {
                    label: attribute.name,
                    kind: "Property",
                    detail: attribute.detail,
                    documentation: attribute.documentation,
                })
                .collect();
            // A namespace is a prefix rather than a name, so it completes to `text:` — the editor then
            // asks again inside the member list.
            out.extend(
                vocabulary
                    .namespaces()
                    .into_iter()
                    .filter(|(namespace, _)| format!("{namespace}:").starts_with(&prefix))
                    .map(|(namespace, members)| Item {
                        label: format!("{namespace}:"),
                        kind: "Namespace",
                        detail: format!("{} member(s)", members.len()),
                        documentation: format!(
                            "`{namespace}:` — {}",
                            members.join(", ")
                        ),
                    }),
            );
            out
        }
        Context::Value { name, prefix, .. } => vocabulary
            .words(&name)
            .into_iter()
            .filter(|word| word.starts_with(&prefix))
            .map(|word| Item {
                label: word.to_string(),
                kind: "Value",
                detail: name.clone(),
                documentation: format!("`{name}=\"{word}\"` — one word of the grammar that reads it."),
            })
            .collect(),
    }
}

/// The hover text at `offset`, or `None` where there is nothing to explain.
///
/// Hover reads the same scan as completion, so what it explains is what completion would have offered:
/// a tag name explains the tag, and an attribute explains the property or argument — including a
/// half-typed one, which is exactly when a reader wants to know what it takes.
pub(crate) fn hover(vocabulary: &Vocabulary, text: &str, offset: usize) -> Option<String> {
    match context(text, offset) {
        Context::None => None,
        Context::TagName { prefix } => {
            let tag = vocabulary.tag(&prefix).or_else(|| unique(vocabulary, &prefix))?;
            Some(format!(
                "```riode\n<{}>\n```\nlowers to `{}` — {}.",
                tag.name,
                tag.name,
                tag.kinds.join(" · ")
            ))
        }
        Context::Value { tag, name, .. } => {
            let attribute = vocabulary
                .attributes(&tag)
                .into_iter()
                .find(|attribute| attribute.name == name)?;
            let words = vocabulary.words(&name);
            let mut card = format!("```riode\n{name}=\"…\"\n```\n{}", attribute.documentation);
            if !words.is_empty() {
                card.push_str(&format!("\n\nOne of: {}.", words.join(", ")));
            }
            Some(card)
        }
        Context::Attribute { tag, prefix, .. } => {
            if prefix.is_empty() {
                return None;
            }
            let candidates = vocabulary.attributes(&tag);
            let found = candidates
                .iter()
                .find(|attribute| attribute.name == prefix)
                .or_else(|| unique_attribute(&candidates, &prefix));
            let Some(attribute) = found else {
                // Not this tag's — say where it belongs, in the vocabulary's own words, so the card
                // and the compile error are one sentence rather than two opinions.
                return match riode_vocabulary::accepts(&tag, &prefix) {
                    riode_vocabulary::Verdict::Elsewhere(mismatch) => Some(format!(
                        "```riode\n{prefix}\n```\n{}",
                        mismatch.reason(&tag, &prefix)
                    )),
                    _ => None,
                };
            };
            Some(format!(
                "```riode\n{}\n```\n{}",
                attribute.name, attribute.documentation
            ))
        }
    }
}

/// The member list of a namespaced attribute name, when the cursor is inside one.
///
/// `text:f|` completes members rather than attributes, so the request is answered from the namespace
/// table instead of the property table — the reason this exists as a separate question rather than a
/// filter on the main list.
pub(crate) fn members(vocabulary: &Vocabulary, text: &str, offset: usize) -> Vec<Item> {
    let Context::Attribute { prefix, .. } = context(text, offset) else {
        return Vec::new();
    };
    let Some((namespace, member)) = prefix.split_once(':') else {
        return Vec::new();
    };
    vocabulary
        .members(namespace)
        .into_iter()
        .filter(|name| name.starts_with(member))
        .map(|name| Item {
            label: name.clone(),
            kind: "Member",
            detail: format!("{namespace}:"),
            documentation: format!("`{namespace}:{name}`"),
        })
        .collect()
}

/// The one tag a half-typed name must be, or `None` when it could be several.
///
/// Hover is asked at a cursor, and a cursor is usually mid-word — `ga` is not a property but `gap` is,
/// and a reader who hovers `ga` wants `gap` explained. Ambiguity answers nothing rather than picking:
/// `co` could be `col` or `content`, and a card that guessed wrong teaches the wrong name.
fn unique<'a>(vocabulary: &'a Vocabulary, prefix: &str) -> Option<&'a crate::vocabulary::Tag> {
    let matches: Vec<_> = vocabulary
        .tags()
        .filter(|tag| tag.name.starts_with(prefix))
        .collect();
    match matches.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// [`unique`], over a tag's attributes.
fn unique_attribute<'a>(
    candidates: &'a [crate::vocabulary::Attribute],
    prefix: &str,
) -> Option<&'a crate::vocabulary::Attribute> {
    let matches: Vec<&crate::vocabulary::Attribute> = candidates
        .iter()
        .filter(|attribute| attribute.name.starts_with(prefix))
        .collect();
    match matches.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

#[cfg(test)]
#[path = "complete_tests.rs"]
mod complete_tests;
