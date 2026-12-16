// Responsibility: The icon directory as a catalog — the names it holds, the file a name means, and
// the sentence a miss deserves.

use std::path::PathBuf;

/// What the set is, said once, so every message agrees.
const SET: &str = "`@hugeicons/static` 0.1.5";

/// The names shipped, sorted, and where they came from.
pub(crate) struct Catalog {
    names: Vec<String>,
    root: PathBuf,
}

impl Catalog {
    /// Reads the directory once.
    ///
    /// A missing directory is not this pass's error: it means an icon crate whose assets did not ship,
    /// and the caller's own read will say so with the file it wanted.
    pub(crate) fn load(root: &str) -> Self {
        let root = PathBuf::from(root);
        let mut names: Vec<String> = std::fs::read_dir(&root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let stem = path.file_stem()?.to_str()?.to_owned();
                (path.extension()? == "svg").then_some(stem)
            })
            .collect();
        names.sort();
        Self { names, root }
    }

    /// The name, when the set has exactly that one.
    pub(crate) fn resolve(&self, name: &str) -> Option<String> {
        self.names
            .binary_search_by(|candidate| candidate.as_str().cmp(name))
            .ok()
            .map(|index| self.names[index].clone())
    }

    /// The file a resolved name lives in.
    pub(crate) fn path(&self, stem: &str) -> PathBuf {
        self.root.join(format!("{stem}.svg"))
    }

    /// How many icons the set holds, for the message that says what a miss is a miss of.
    pub(crate) fn len(&self) -> usize {
        self.names.len()
    }

    /// The compile error for `query`, with the spelling a caller most likely meant.
    ///
    /// Three sentences of increasing specificity: what was written, what the set probably has instead,
    /// and what the set is — because a name that is not near any icon is usually a sign the author
    /// expected a different set, not a different word.
    pub(crate) fn refusal(&self, query: &str) -> String {
        if query.trim().is_empty() {
            return format!(
                "the icon name is empty — write the file stem of the icon, e.g. `i=\"minus-sign\"` \
                 ({} names ship, from {SET})",
                self.len()
            );
        }
        let mut message = format!("`{query}` is not an icon in this set");
        // A spelling that only differs by case, `_` or the extension is the commonest miss, and it has
        // exactly one answer: say the word to write.
        if let Some(spelling) = self.exact_spelling_of(query) {
            message.push_str(&format!(
                "\n\nnote: write `i=\"{spelling}\"` — names are kebab-case file stems, with no \
                 `.svg` extension"
            ));
        }
        let suggestions = crate::lookup::suggest(query, &self.names, crate::lookup::LIMIT);
        if !suggestions.is_empty() {
            let quoted: Vec<String> = suggestions.iter().map(|name| format!("`{name}`")).collect();
            message.push_str(&format!("\n\nhelp: did you mean {}?", quoted.join(", ")));
        } else {
            message.push_str(&format!(
                "\n\nnote: the {} names are file stems from {SET}, e.g. `minus-sign`, \
                 `delete-02`, `center-focus`",
                self.len()
            ));
        }
        message
    }

    /// The exact name whose *normalized* form is `query` — `Minus_Sign`, `minus sign`, `minus-sign.svg`.
    fn exact_spelling_of(&self, query: &str) -> Option<&str> {
        let wanted = normalize(query);
        self.names
            .binary_search_by(|candidate| normalize(candidate).cmp(&wanted))
            .ok()
            .map(|index| self.names[index].as_str())
    }

    /// Whether the file a name resolves to is where the catalog says it is. Used by the crate's own
    /// gate, which re-reads every icon so a shipped set is a set that is complete.
    #[cfg(test)]
    pub(crate) fn missing(&self) -> Vec<&str> {
        self.names
            .iter()
            .filter(|name| !self.path(name).is_file())
            .map(String::as_str)
            .collect()
    }
}

/// A name as a reader might have written it: lower case, one separator, no extension.
fn normalize(query: &str) -> String {
    let stem = query.trim().trim_end_matches(".svg");
    let mut out = String::with_capacity(stem.len());
    let mut last_dash = false;
    for letter in stem.chars() {
        let ch = letter.to_ascii_lowercase();
        let ch = if ch == '_' || ch == ' ' { '-' } else { ch };
        if ch == '-' {
            if last_dash {
                continue;
            }
            last_dash = true;
        } else {
            last_dash = false;
        }
        out.push(ch);
    }
    out.trim_matches('-').to_string()
}

#[cfg(test)]
impl std::ops::Deref for Catalog {
    type Target = [String];
    fn deref(&self) -> &Self::Target {
        &self.names
    }
}
