// Responsibility: The I18n handle — locale state, message lookup, and the chain a render walks.

use fluent_bundle::FluentArgs;
use riode_core::reactive::computed::Computed;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::Shared;

use crate::catalog::Catalog;
use crate::datetime::{age_between, now_unix, Age};
use crate::defaults;
use crate::formats::Formats;
use crate::locale::{Direction, Locale};
use crate::text::Text;
use crate::zone::TimeZone;

/// Everything an [`I18n`] owns.
///
/// Per *runtime*, not per call site: two components that both call `use_i18n`
/// must agree on the language, so the signals live here rather than in the
/// handle. The first `call()` decides the catalog; a second one with different
/// sources logs and is ignored, because one shell speaks one language.
pub(crate) struct I18nInner {
    pub(crate) catalog: Catalog,
    pub(crate) defaults: Catalog,
    pub(crate) formats: Formats,
    pub(crate) locale: Signal<Locale>,
    pub(crate) zone: Signal<TimeZone>,
    pub(crate) tick: Signal<u64>,
}

/// The handle a view formats through.
///
/// Cheap to clone and safe to hold in a closure: it is an `Rc` of the catalogs
/// plus three signals. Every method reads the *current* locale, so a handle
/// captured once is correct after a language switch — the re-render is the
/// reactive read's job, not the handle's.
#[derive(Clone)]
pub struct I18n {
    pub(crate) inner: Shared<I18nInner>,
    pub(crate) locale: Signal<Locale>,
    pub(crate) zone: Signal<TimeZone>,
    pub(crate) direction: Computed<Direction>,
    pub(crate) tick: Signal<u64>,
}

impl I18n {
    pub(crate) fn new(inner: Shared<I18nInner>) -> Self {
        let locale = inner.locale;
        let zone = inner.zone;
        let tick = inner.tick;
        let direction = Computed::new(locale.runtime(), move || locale().direction());
        Self {
            inner,
            locale,
            zone,
            direction,
            tick,
        }
    }

    /// The locale as a signal, for a layout that must re-read it.
    pub fn locale_signal(&self) -> Signal<Locale> {
        self.locale
    }

    /// The locale right now.
    pub fn locale_value(&self) -> Locale {
        self.locale.get()
    }

    /// Switches language. Every `t()` and every formatted value that reads the
    /// locale re-evaluates; nothing has to be told to refresh.
    pub fn set_locale(&self, locale: Locale) {
        self.locale.set(locale);
    }

    /// Every locale the app compiled in.
    pub fn locales(&self) -> Vec<Locale> {
        self.inner.catalog.locales()
    }

    /// Reading direction of the current locale, derived rather than stored.
    pub fn direction(&self) -> Computed<Direction> {
        self.direction.clone()
    }

    /// Reading direction right now.
    pub fn direction_value(&self) -> Direction {
        self.direction.get()
    }

    /// The zone dates are formatted in.
    pub fn zone(&self) -> Signal<TimeZone> {
        self.zone
    }

    /// Replaces the display zone — a settings pane's "use this zone" path.
    pub fn set_time_zone(&self, zone: TimeZone) {
        self.zone.set(zone);
    }

    /// A message, rendered when it is read.
    pub fn t(&self, key: impl Into<String>) -> Text {
        Text::new(self.clone(), key)
    }

    /// A relative time that keeps itself current.
    ///
    /// One ticker per runtime drives every `relative` in the app, so fifty
    /// timestamps cost one interval, not fifty. The bucket decides the wording,
    /// so a value that reads "3 minutes ago" changes when the minute does.
    pub fn relative(&self, at: Signal<i64>) -> Computed<String> {
        let this = self.clone();
        Computed::new(at.runtime(), move || {
            let _tick = this.tick.get();
            this.relative_at(at())
        })
    }

    /// A relative time, once.
    pub fn relative_at(&self, at: i64) -> String {
        let age = age_between(now_unix(), at);
        self.age_text(age)
    }

    /// The words for a computed [`Age`].
    pub fn age_text(&self, age: Age) -> String {
        if age.is_now() {
            return self.t("time.now").get();
        }
        self.t(age.key()).count(age.count).get()
    }

    /// The message for `key`, falling back to the built-in English defaults.
    pub(crate) fn render(
        &self,
        locale: &Locale,
        key: &str,
        attribute: Option<&str>,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<String> {
        self.inner
            .catalog
            .format()
            .locale(locale)
            .key(key)
            .maybe_attribute(attribute)
            .maybe_args(args)
            .call()
            .or_else(|| {
                self.inner
                    .defaults
                    .format()
                    .locale(locale)
                    .key(key)
                    .maybe_attribute(attribute)
                    .maybe_args(args)
                    .call()
            })
    }

    /// The catalog used when an app declares no messages, exposed so a test can
    /// assert on the built-ins.
    pub fn builtin_catalog() -> Catalog {
        defaults::catalog()
    }
}

/// A timestamp outside the calendar's range renders as itself, reported: a blank
/// slot is indistinguishable from a layout bug.
pub(crate) fn out_of_range(at: i64) -> String {
    tracing::warn!(
        target: "riode::toolkit",
        at = at,
        "intl: timestamp outside the calendar range"
    );
    at.to_string()
}
