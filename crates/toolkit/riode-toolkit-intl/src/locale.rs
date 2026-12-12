// Responsibility: Locale identity, negotiation, direction, and detection from the environment.

// `unic-langid` owns the tag grammar (subtags, canonicalization, matching) and
// `sys-locale` owns the platform's idea of the user's language, so nothing here
// parses a locale string by hand — the two places that get it wrong are
// `pt_BR.UTF-8` (POSIX, not BCP-47) and `zh-Hans-CN` (script, not region).

use std::str::FromStr;

use tracing::instrument;
use unic_langid::{CharacterDirection, LanguageIdentifier};

/// The language, region and script a shell renders in.
///
/// A newtype over [`LanguageIdentifier`] rather than a bare `String`, because
/// every question asked of a locale (which catalog? which plural rule? which
/// separator?) goes through the parsed form, and the display form is only ever
/// needed for logging.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Locale {
    id: LanguageIdentifier,
}

impl Locale {
    /// Parses a BCP-47 tag (`fr-CA`, `zh-Hans-CN`).
    ///
    /// Returns `None` for anything the grammar rejects, so a corrupt setting is
    /// a fallback rather than a panic.
    pub fn parse(tag: &str) -> Option<Self> {
        let cleaned = normalize(tag);
        LanguageIdentifier::from_str(&cleaned).ok().map(|id| Self { id })
    }

    /// The same locale, or `Self` when the tag is unusable.
    pub fn from_tag_or(tag: &str, fallback: Locale) -> Self {
        Self::parse(tag).unwrap_or(fallback)
    }

    /// English, the last resort of every catalog chain.
    pub fn en() -> Self {
        Self::constant("en")
    }

    /// French.
    pub fn fr() -> Self {
        Self::constant("fr")
    }

    /// A tag that is known to be valid, so the parse cannot fail in practice;
    /// the fallback keeps this infallible without an unwrap.
    fn constant(tag: &str) -> Self {
        let id = LanguageIdentifier::from_str(tag).unwrap_or_default();
        Self { id }
    }

    /// The canonical tag (`fr-CA`, not `fr_CA`).
    ///
    /// Allocates, and is meant to: this is the display and logging form. A formatter cache must key on
    /// [`Locale::key`] instead, which is the parsed identity and needs no allocation.
    pub fn tag(&self) -> String {
        self.id.to_string()
    }

    /// The parsed identity, for a cache key.
    ///
    /// A `unic_langid::LanguageIdentifier` is a handful of interned subtags: hashing and cloning it are
    /// constant work and no heap allocation, where [`Locale::tag`] allocates a `String` on every call. A
    /// table of formatted numbers per frame is a `tag()` per cell, which is exactly the allocation this
    /// exists to remove.
    pub fn key(&self) -> &LanguageIdentifier {
        &self.id
    }

    /// The primary subtag, which is what a catalog chain narrows to.
    pub fn language(&self) -> String {
        self.id.language.as_str().to_string()
    }

    /// The script subtag (`Hans`, `Hant`), when the tag declares one.
    pub fn script(&self) -> Option<String> {
        self.id.script.map(|script| script.as_str().to_string())
    }

    /// Reading direction, from the tag's script when it has one and its
    /// language table otherwise. `unic-langid` carries the table.
    pub fn direction(&self) -> Direction {
        match self.id.character_direction() {
            CharacterDirection::RTL => Direction::Rtl,
            // Neither a vertical-tab stop nor a column is a thing this shell
            // lays out, so TTB reads as LTR.
            CharacterDirection::LTR | CharacterDirection::TTB => Direction::Ltr,
        }
    }

    /// The parsed identifier, for the crates that take one (`fluent-bundle`).
    pub fn identifier(&self) -> &LanguageIdentifier {
        &self.id
    }

    /// The locale to start in: the platform's preference, then the devshell's
    /// `LANG`, then English.
    ///
    /// `sys-locale` reads the OS setting and caches it; the environment is read
    /// afterwards because a shell run out of a terminal inherits a `LANG` the
    /// desktop setting does not know about.
    #[instrument(skip_all)]
    pub fn detect() -> Self {
        for candidate in sys_locale::get_locale().into_iter().chain(env_chain()) {
            if let Some(locale) = Self::parse(&candidate) {
                tracing::debug!(
                    target: "riode::toolkit",
                    locale = locale.tag().as_str(),
                    "intl: detected locale"
                );
                return locale;
            }
        }
        Self::en()
    }

    /// The best catalog for this locale out of `available`.
    ///
    /// Exact tag, then the same language, then the fallback. Asking for `fr-CA`
    /// with only `fr` compiled in must find `fr`: a regional variant is a
    /// refinement, not a different language.
    pub fn negotiate<'a>(&self, available: impl IntoIterator<Item = &'a Locale>) -> Option<Locale> {
        let candidates: Vec<&Locale> = available.into_iter().collect();
        if let Some(exact) = candidates.iter().find(|candidate| candidate.id == self.id) {
            return Some((*exact).clone());
        }
        // Same language, same script: `zh-Hans` requesting must not land on
        // `zh-Hant` (mutually unreadable scripts match worse than the
        // fallback chain). Bare-language candidates only match a request
        // without a script.
        if let Some(script) = self.id.script {
            if let Some(same) = candidates.iter().find(|candidate| {
                // Subtags, not `String`s: negotiation runs on every catalog lookup, and two allocations per
                // candidate to answer a question about interned subtags is the cost this avoids.
                candidate.id.language == self.id.language
                    && candidate.id.script == Some(script)
            }) {
                return Some((*same).clone());
            }
            return None;
        }
        if let Some(same) = candidates
            .iter()
            .find(|candidate| candidate.id.language == self.id.language)
        {
            return Some((*same).clone());
        }
        None
    }
}

/// Text direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left.
    Rtl,
}

impl Direction {
    /// Whether layout mirrors around this direction.
    pub fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }

    /// The direction for a boolean, for a setting stored as a flag.
    pub fn from_rtl(rtl: bool) -> Self {
        if rtl {
            Self::Rtl
        } else {
            Self::Ltr
        }
    }
}

/// POSIX gives `fr_CA.UTF-8`, `C`, and `en_US@euro`; BCP-47 accepts none of
/// them. Strip the codeset and modifier, then swap the separator.
fn normalize(tag: &str) -> String {
    let base = tag.split(['.', '@']).next().unwrap_or_default();
    let base = base.replace('_', "-");
    if base.is_empty() || base == "C" || base == "POSIX" {
        return "en".to_string();
    }
    base
}

/// `LANGUAGE`, then `LC_ALL`, `LC_MESSAGES`, `LANG` — libc's order, so a shell
/// agrees with everything else on the machine. `LANGUAGE` is a colon-separated
/// preference list.
fn env_chain() -> Vec<String> {
    let mut chain = Vec::new();
    for variable in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(variable) else {
            continue;
        };
        chain.extend(value.split(':').map(str::to_string));
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_tags_become_bcp47() {
        let locale = Locale::parse("pt_BR.UTF-8").expect("parse");
        assert_eq!(locale.tag(), "pt-BR");
        assert_eq!(locale.language(), "pt");
    }

    #[test]
    fn direction_comes_from_the_tag() {
        assert!(Locale::parse("ar").expect("parse").direction().is_rtl());
        assert!(!Locale::parse("fr-CA").expect("parse").direction().is_rtl());
    }

    #[test]
    fn negotiation_falls_back_to_the_language() {
        let fr = Locale::parse("fr").expect("parse");
        let wanted = Locale::parse("fr-CA").expect("parse");
        assert_eq!(wanted.negotiate([&fr]).map(|found| found.tag()), Some("fr".into()));
    }
}
