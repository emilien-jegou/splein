// Responsibility: use_i18n — the builder that decides a locale and a catalog, and call it.

// The chain exists because the decision is per-runtime, not per call site: a
// builder collects what the *app* declares (which `.ftl` files, which fallback),
// and `call()` creates the one catalog that every component then shares.

use std::path::PathBuf;

use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{use_runtime, Shared};

use crate::catalog::Catalog;
use crate::defaults;
use crate::formats::Formats;
use crate::i18n::{I18n, I18nInner};
use crate::locale::Locale;
use crate::zone::time_zone_signal;

/// Starts the hook: `use_i18n().catalog(..).call()`.
pub fn use_i18n() -> I18nBuilder {
    I18nBuilder::new()
}

/// Collects the app's language decisions.
pub struct I18nBuilder {
    chosen: Option<Locale>,
    fallback: Locale,
    sources: Vec<(Locale, &'static str)>,
    paths: Vec<(Locale, PathBuf)>,
}

impl I18nBuilder {
    fn new() -> Self {
        Self {
            chosen: None,
            fallback: Locale::en(),
            sources: Vec::new(),
            paths: Vec::new(),
        }
    }

    /// The language to start in, ignoring detection.
    ///
    /// What a shell passes when the user picked a language in a settings pane,
    /// or when it reads one back from `tk-store` — a stored choice beats the
    /// compositor's `LANG`, because the user who picked it meant it.
    pub fn default_locale(mut self, locale: Locale) -> Self {
        self.chosen = Some(locale);
        self
    }

    /// Ask the environment (`sys-locale`, then `LANGUAGE`/`LC_ALL`/`LANG`).
    ///
    /// The default when no `default_locale` is declared; calling it explicitly
    /// makes the intent readable at the call site.
    pub fn detect(mut self) -> Self {
        self.chosen = None;
        self
    }

    /// The locale every miss lands on. English unless declared.
    pub fn fallback(mut self, locale: Locale) -> Self {
        self.fallback = locale;
        self
    }

    /// Adds one locale's messages, usually `include_str!`d.
    ///
    /// The locale is explicit because FTL has no way to declare one: inferring
    /// it from a filename is a convention that fails the first time a file is
    /// renamed.
    pub fn catalog(mut self, locale: Locale, source: &'static str) -> Self {
        self.sources.push((locale, source));
        self
    }

    /// Adds one locale's messages from a file, for a language loaded at runtime
    /// out of a data directory.
    pub fn catalog_path(mut self, locale: Locale, path: impl Into<PathBuf>) -> Self {
        self.paths.push((locale, path.into()));
        self
    }

    /// Builds the handle. Cheap on rebuild: the catalogs are parsed once per
    /// runtime, not once per call.
    pub fn call(self) -> I18n {
        let runtime = use_runtime();
        let seed = runtime.clone();
        let inner = Shared::with(&runtime, move || self.build_inner(&seed));
        // One ticker per *call site*, armed once — not one per rebuild, and not
        // one per relative timestamp. The tick itself is shared, so every
        // `relative()` in the app wakes from the same counter; fifty timestamps
        // cost one interval.
        //
        // The arm call is unconditional on purpose: a conditional hook call
        // would shift every later slot in the caller's body.
        let tick = inner.tick;
        riode_toolkit_common::use_interval_once(1.0, move || {
            tick.update(|count| *count = count.wrapping_add(1));
        });
        I18n::new(inner.clone())
    }

    fn build_inner(self, runtime: &riode_toolkit_common::Runtime) -> I18nInner {
        let fallback = self.fallback.clone();
        let mut catalog = Catalog::builder(fallback);
        for (locale, source) in self.sources {
            catalog = catalog.add(locale, source);
        }
        for (locale, path) in self.paths {
            catalog = catalog.add_path(locale, path);
        }
        let catalog = catalog.build();
        if catalog.locales().is_empty() {
            tracing::warn!(
                target: "riode::toolkit",
                "intl: no catalog declared; only the built-in messages will render"
            );
        }
        let initial = self.chosen.unwrap_or_else(Locale::detect);
        I18nInner {
            catalog,
            defaults: defaults::catalog(),
            formats: Formats::new(),
            locale: Signal::new(runtime.clone(), initial),
            zone: time_zone_signal(runtime),
            tick: Signal::new(runtime.clone(), 0u64),
        }
    }
}
