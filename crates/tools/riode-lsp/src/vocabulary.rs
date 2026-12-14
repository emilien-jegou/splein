// Responsibility: The vocabulary an editor completes against — the DSL's linked tables, with a workspace's own components over them.

//! Everything the server knows about `view!`, and the only module that knows it.
//!
//! The DSL half is *linked*, not copied: the tags, properties, sizes and namespaces are
//! [`riode_vocabulary`]'s tables, so a spelling the macro refuses cannot be offered here and a table
//! that moves is a compile error rather than a stale snapshot. What this module adds is presentation —
//! the sentences a hover card shows — and nothing else.
//!
//! The component half cannot be linked. An app's `#[component]` rows live in the app's crate, so they
//! arrive as a document the app's own build writes (see `overlay.rs`). A workspace that has not opted
//! in declares no components, and a tag in neither table stays silent rather than being diagnosed as
//! unknown: a missing artifact degrades the editor to "the DSL only", not to red squiggles everywhere.

use std::path::PathBuf;

use riode_vocabulary::{namespace, props, sizes, tags};

use crate::overlay;

/// One tag row: its spelling, and the categories the table gives it.
pub(crate) struct Tag {
    /// The name as written, kebab where the tag is kebab.
    pub(crate) name: String,
    /// The table's own words for what this tag is (`group`, `axis-preset`, `component`).
    pub(crate) kinds: Vec<&'static str>,
}

/// One attribute: what a call site may write, and what the editor shows beside it.
#[derive(Clone)]
pub(crate) struct Attribute {
    /// The name as written.
    pub(crate) name: String,
    /// The type or category, shown in the completion list's right column.
    pub(crate) detail: String,
    /// The longer explanation, shown in the hover card and the documentation pane.
    pub(crate) documentation: String,
}

/// A property row, with the one question completion asks of it.
struct Property {
    /// What the editor shows.
    attribute: Attribute,
    /// Whether the row is the flow vocabulary, which only a container that states an axis may speak.
    flow: bool,
}

/// A component the workspace declared: its tag, and the arguments its props record takes.
struct Component {
    /// The tag as written, CamelCase by the `#[component]` macro's convention.
    tag: String,
    /// Every argument except the children slot.
    arguments: Vec<Attribute>,
}

/// The whole vocabulary: the linked tables, and the workspace's own components if it declared any.
pub(crate) struct Vocabulary {
    tags: Vec<Tag>,
    properties: Vec<Property>,
    sizes: Vec<Attribute>,
    namespaces: Vec<(&'static str, Vec<String>)>,
    components: Vec<Component>,
}

impl Vocabulary {
    /// The DSL and nothing else: the tables the `view!` macro lowers through.
    pub(crate) fn builtin() -> Self {
        Self {
            tags: tags::TAGS
                .iter()
                .map(|row| Tag {
                    name: row.name.to_string(),
                    kinds: tags::kinds(row).collect(),
                })
                .collect(),
            properties: props::GROUP_PROPERTIES
                .iter()
                .map(|row| Property {
                    attribute: Attribute {
                        name: row.name.replace('_', "-"),
                        detail: detail(row),
                        documentation: format!("`{}` — lowers to `.set_{}()`.", spelling(row), props::setter(row)),
                    },
                    flow: props::flow(row.name),
                })
                .collect(),
            sizes: sizes::Size::ALL.iter().map(|size| size_attribute(size.name())).collect(),
            namespaces: namespace::NAMESPACES
                .iter()
                .map(|declared| (declared.name, declared.members()))
                .collect(),
            components: Vec::new(),
        }
    }

    /// The DSL, with the components declared in the workspace artifacts at `paths`.
    ///
    /// Artifacts are read in path order and merged, so a later one wins on a tag both declare — which
    /// is what makes a dependency's vocabulary and the app's own compose in one list.
    pub(crate) fn with_artifacts(paths: &[PathBuf]) -> Self {
        let mut vocabulary = Self::builtin();
        vocabulary.declare(overlay::read(paths));
        vocabulary
    }

    /// Adds the components a workspace declared, replacing any earlier row of the same tag.
    pub(crate) fn declare(&mut self, declared: Vec<overlay::Declared>) {
        for component in declared {
            let arguments: Vec<Attribute> = component
                .arguments
                .into_iter()
                .filter(|argument| !argument.children)
                .map(|argument| Attribute {
                    documentation: argument.card(),
                    name: argument.name,
                    detail: argument.ty,
                })
                .collect();
            let tag = component.tag;
            // A component's tag is a tag like any other in the list, so `<Card` completes it and
            // `<Card|` then completes its arguments. A spelling the DSL already ships keeps the
            // table's row and gains the arguments: an app cannot shadow `<row>`.
            if !self.tags.iter().any(|row| row.name == tag) {
                self.tags.push(Tag {
                    kinds: vec!["component"],
                    name: tag.clone(),
                });
            }
            self.components.retain(|row| row.tag != tag);
            self.components.push(Component { tag, arguments });
        }
    }

    /// Every tag the `view!` macro knows, or the workspace declared.
    pub(crate) fn tags(&self) -> impl Iterator<Item = &Tag> {
        self.tags.iter()
    }

    /// The tag a name spells, if the vocabulary has it.
    pub(crate) fn tag(&self, name: &str) -> Option<&Tag> {
        self.tags.iter().find(|tag| tag.name == name)
    }

    /// Every attribute a call site may write on `tag`.
    ///
    /// Three sources, joined here so the editor has one list: the DSL's group properties (shared by
    /// every tag — `w`, `h`, `fill`, `rounded` are not a container's own), the sizes, and a
    /// component's declared arguments. A tag that names a namespace also speaks its members **bare**:
    /// `<text fs=14>` is the run's own typography, where `<g text:fs=14>` needs the prefix because
    /// `<g>` owns no runs.
    ///
    /// The one filter is the axis one: the flow vocabulary on a tag that states no axis is a spelling
    /// the macro refuses, so offering it would be a wrong suggestion rather than an extra one. The
    /// question is the table's — a container that states an axis is a group that is not axisless.
    pub(crate) fn attributes(&self, tag: &str) -> Vec<Attribute> {
        let states_axis = tags::group_tag(tag) && !tags::axisless_group_tag(tag);
        let mut out: Vec<Attribute> = self
            .properties
            .iter()
            .filter(|property| states_axis || !property.flow)
            .map(|property| Attribute {
                name: property.attribute.name.clone(),
                detail: property.attribute.detail.clone(),
                documentation: property.attribute.documentation.clone(),
            })
            .collect();
        out.extend(self.sizes.iter().map(Attribute::clone));
        out.extend(self.members(tag).into_iter().map(|name| Attribute {
            detail: "run".to_string(),
            documentation: format!(
                "`{name}=…` — the run's own typography, written bare on a `<{tag}>` and as `{tag}:{name}` on a box that owns runs."
            ),
            name,
        }));
        if let Some(component) = self.components.iter().find(|row| row.tag == tag) {
            out.extend(component.arguments.iter().map(Attribute::clone));
        }
        // One name, one item. A declared argument may repeat a name the tag already speaks — an app
        // that declares `gap` on its own card means the card's gap — and a list that offered it twice
        // would be an editor filtering a duplicate rather than a vocabulary stating one name. The
        // earlier source wins, which is the DSL's rows over a declaration: the table is the macro's.
        let mut seen = std::collections::HashSet::new();
        out.retain(|attribute| seen.insert(attribute.name.clone()));
        out
    }

    /// The words the grammar behind an attribute accepts, in the order to offer them.
    ///
    /// Empty when the value is a length, a colour or an expression rather than a closed vocabulary —
    /// the grammar's own answer to "is there anything to suggest here", so the server never spells a
    /// keyword a parser would refuse.
    pub(crate) fn words(&self, name: &str) -> Vec<&'static str> {
        riode_vocabulary::words(name)
    }

    /// Every namespace prefix an attribute name may start with, with its members.
    pub(crate) fn namespaces(&self) -> Vec<(&'static str, Vec<String>)> {
        self.namespaces.clone()
    }

    /// One namespace's members, or an empty list when the prefix is unknown.
    pub(crate) fn members(&self, prefix: &str) -> Vec<String> {
        self.namespaces
            .iter()
            .find(|(name, _)| *name == prefix)
            .map(|(_, members)| members.clone())
            .unwrap_or_default()
    }
}

/// One property's spelling on the left of the `=`: kebab, and only the part after the namespace.
fn spelling(row: &riode_vocabulary::GroupProperty) -> String {
    row.name.replace('_', "-")
}

/// The word or words an editor shows beside a property's name.
///
/// The extent leads when there is one, because it is the question an author asks while typing —
/// *may I write `8px` here* — and it is a different axis from the categories that follow: those say
/// who implements the property and how it is written, this says what its value is.
fn detail(row: &riode_vocabulary::GroupProperty) -> String {
    let words = props::kinds(row);
    if row.extent.measures() {
        std::iter::once(row.extent.name())
            .chain(words)
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        words.collect::<Vec<_>>().join(" · ")
    }
}

/// One size attribute's card.
///
/// A size is not a property row: `w`/`h` are spoken by every tag, so the table states them apart.
fn size_attribute(name: &'static str) -> Attribute {
    Attribute {
        name: name.to_string(),
        detail: "size".to_string(),
        documentation: format!(
            "`{name}=…` — a size: logical px, `fit`, `fill`, or a `clamp(…)`, `min(…)` or `max(…)` expression."
        ),
    }
}

#[cfg(test)]
#[path = "vocabulary_tests.rs"]
mod vocabulary_tests;
