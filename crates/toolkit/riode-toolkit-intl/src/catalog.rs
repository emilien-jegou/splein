// Responsibility: The compiled catalogs — Fluent bundles per locale, and the chain a lookup walks.

// Fluent rather than a JSON key map, for one reason: plurals, genders and
// ordinal selectors are *grammar*. A key map forces `key_one`/`key_other`
// by hand per language, and Arabic (six categories) or Russian (four) then
// silently lose cases the translator wrote. `.ftl` keeps the selector in the
// message, where the translator can see it.

use std::borrow::Borrow;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use tracing::instrument;

use crate::locale::Locale;

/// One locale's parsed messages.
///
/// The bundle is owned, not borrowed, because the catalog outlives any one
/// lookup and is stored on the runtime (see [`crate::use_i18n`]).
pub struct Catalog {
    slots: Vec<Slot>,
    fallback: Locale,
}

struct Slot {
    locale: Locale,
    bundle: FluentBundle<FluentResource>,
}

#[bon::bon]
impl Catalog {
    /// A catalog with no locale yet — every lookup returns `None` until one is
    /// added. Useful as the empty case of a builder.
    pub fn empty(fallback: Locale) -> Self {
        Self {
            slots: Vec::new(),
            fallback,
        }
    }

    /// Starts a catalog. `.catalog()` on [`crate::I18nBuilder`] is the usual
    /// entry point; this is the one for a catalog built before any hook runs.
    pub fn builder(fallback: Locale) -> CatalogBuilder {
        CatalogBuilder {
            slots: Vec::new(),
            fallback,
            failed: 0,
        }
    }

    /// The locale every miss lands on.
    pub fn fallback(&self) -> &Locale {
        &self.fallback
    }

    /// Every locale compiled in, in declaration order.
    pub fn locales(&self) -> Vec<Locale> {
        self.slots.iter().map(|slot| slot.locale.clone()).collect()
    }

    /// Whether a locale has its own messages.
    pub fn has_locale(&self, locale: &Locale) -> bool {
        locale
            .negotiate(self.slots.iter().map(|slot| &slot.locale))
            .is_some()
    }

    /// Renders `key` for `locale`, walking the chain, or `None` when no locale
    /// in the chain defines it.
    ///
    /// `None` is not an error: a missing message is the caller's cue to display
    /// the key, which is visible in a layout and diagnosable, unlike a blank
    /// label.
    #[builder]
    pub fn format(
        &self,
        locale: &Locale,
        key: &str,
        attribute: Option<&str>,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<String> {
        if let Some(text) = self.format_id(locale, key, attribute, args) {
            return Some(text);
        }
        // `mail.unread` is the namespace convention call sites want; FTL ids
        // cannot hold a dot, so the second attempt folds it to a hyphen.
        if key.contains('.') {
            let folded = key.replace('.', "-");
            return self.format_id(locale, &folded, attribute, args);
        }
        None
    }

    /// One id, walking the chain. `None` when no locale defines it.
    fn format_id(
        &self,
        locale: &Locale,
        key: &str,
        attribute: Option<&str>,
        args: Option<&FluentArgs>,
    ) -> Option<String> {
        for slot in self.chain(locale) {
            let Some(message) = slot.bundle.get_message(key) else {
                continue;
            };
            let pattern = match attribute {
                Some(name) => message.get_attribute(name).map(|found| found.value()),
                None => message.value(),
            };
            let Some(pattern) = pattern else {
                continue;
            };
            let mut errors = Vec::new();
            let text = slot.bundle.format_pattern(pattern, args, &mut errors);
            if !errors.is_empty() {
                tracing::warn!(
                    target: "riode::toolkit",
                    key = key,
                    locale = slot.locale.tag().as_str(),
                    "intl: message rendered with errors: {errors:?}"
                );
            }
            return Some(text.into_owned());
        }
        None
    }

    /// The locales a lookup walks, most specific first: the requested tag, the
    /// same language in another region, then the declared fallback.
    fn chain(&self, locale: &Locale) -> Vec<&Slot> {
        let mut chain: Vec<&Slot> = Vec::with_capacity(3);
        for candidate in [locale, &self.fallback] {
            let Some(found) = self.find(candidate) else {
                continue;
            };
            if !chain.iter().any(|slot| slot.locale == found.locale) {
                chain.push(found);
            }
        }
        chain
    }

    fn find(&self, locale: &Locale) -> Option<&Slot> {
        let available = self.slots.iter().map(|slot| &slot.locale);
        let negotiated = locale.negotiate(available)?;
        self.slots.iter().find(|slot| slot.locale == negotiated)
    }
}

/// Collects messages before they are frozen into a [`Catalog`].
pub struct CatalogBuilder {
    slots: Vec<Slot>,
    fallback: Locale,
    failed: usize,
}

impl CatalogBuilder {
    /// Adds one locale's messages from FTL source.
    ///
    /// A source that fails to parse is *partly* kept: Fluent reports per-entry
    /// errors and the entries that did parse still work, so one broken message
    /// costs that message rather than the language. The count is reported when
    /// the catalog is built.
    #[instrument(skip_all, fields(locale = %locale.tag(), bytes = source.borrow().len()))]
    pub fn add(mut self, locale: Locale, source: impl Borrow<str>) -> Self {
        let resource = match FluentResource::try_new(source.borrow().to_string()) {
            Ok(resource) => resource,
            Err((resource, errors)) => {
                self.failed += errors.len();
                tracing::warn!(
                    target: "riode::toolkit",
                    locale = locale.tag().as_str(),
                    "intl: catalog has {} syntax error(s): {errors:?}",
                    errors.len()
                );
                resource
            }
        };
        let mut bundle = FluentBundle::new(vec![locale.identifier().clone()]);
        // Isolating wraps every placeholder in Unicode bidi isolates, which is
        // right for HTML and wrong here: the renderer measures the marks.
        bundle.set_use_isolating(false);
        if let Err(errors) = bundle.add_resource(resource) {
            self.failed += errors.len();
            tracing::warn!(
                target: "riode::toolkit",
                locale = locale.tag().as_str(),
                "intl: catalog has {} resource error(s): {errors:?}",
                errors.len()
            );
        }
        // Keyed by locale, not appended: a second `add` for a locale the builder
        // already holds *replaces* it. Appending made the second bundle dead
        // weight — lookup takes the first match — so an app that shipped a base
        // file and then overrode a few keys got its overrides silently ignored,
        // and nothing in the type said which of the two answers.
        let slot = Slot { locale, bundle };
        match self
            .slots
            .iter_mut()
            .find(|held| held.locale == slot.locale)
        {
            Some(held) => *held = slot,
            None => self.slots.push(slot),
        }
        self
    }

    /// Adds a locale from a `.ftl` file, reporting a read failure rather than
    /// panicking.
    #[instrument(skip_all, fields(locale = %locale.tag()))]
    pub fn add_path(self, locale: Locale, path: impl AsRef<std::path::Path>) -> Self {
        let path = path.as_ref();
        match std::fs::read_to_string(path) {
            Ok(source) => self.add(locale, source),
            Err(error) => {
                tracing::warn!(
                    target: "riode::toolkit",
                    path = %path.display(),
                    "intl: catalog file did not read: {error}"
                );
                self
            }
        }
    }

    /// The number of messages that failed to parse so far.
    pub fn failed(&self) -> usize {
        self.failed
    }

    /// Freezes the catalog.
    pub fn build(self) -> Catalog {
        Catalog {
            slots: self.slots,
            fallback: self.fallback,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = "mail-unread = { $count } unread";

    #[test]
    fn a_second_bundle_for_one_locale_replaces_the_first() {
        let catalog = Catalog::builder(Locale::en())
            .add(Locale::en(), "greeting = Hello")
            .add(Locale::en(), "greeting = Hi there")
            .build();
        assert_eq!(
            catalog
                .format()
                .locale(&Locale::en())
                .key("greeting")
                .maybe_attribute(None)
                .maybe_args(None)
                .call(),
            Some("Hi there".to_string()),
            "the later bundle for a locale wins, instead of being dead weight behind it"
        );
        // One slot, not two: the catalog is keyed by locale.
        assert_eq!(catalog.locales().len(), 1);
    }

    #[test]
    fn a_dotted_key_folds_to_the_ftl_id() {
        let catalog = Catalog::builder(Locale::en()).add(Locale::en(), EN).build();
        let mut args = FluentArgs::new();
        args.set("count", 3);
        assert_eq!(
            catalog
                .format()
                .locale(&Locale::en())
                .key("mail.unread")
                .maybe_attribute(None)
                .maybe_args(Some(&args))
                .call(),
            Some("3 unread".to_string())
        );
        // The id itself still resolves, and a genuinely absent key is None.
        assert_eq!(
            catalog
                .format()
                .locale(&Locale::en())
                .key("mail-unread")
                .maybe_attribute(None)
                .maybe_args(Some(&args))
                .call(),
            Some("3 unread".to_string())
        );
        assert_eq!(
            catalog
                .format()
                .locale(&Locale::en())
                .key("mail.bogus")
                .maybe_attribute(None)
                .maybe_args(None)
                .call(),
            None
        );
    }

    #[test]
    fn a_missing_locale_walks_to_the_fallback() {
        let catalog = Catalog::builder(Locale::en()).add(Locale::en(), EN).build();
        assert_eq!(
            catalog
                .format()
                .locale(&Locale::fr())
                .key("mail-unread")
                .maybe_attribute(None)
                .maybe_args(None)
                .call(),
            Some("{$count} unread".to_string()),
            "an unbound placeholder stays visible rather than blanking"
        );
    }
}
