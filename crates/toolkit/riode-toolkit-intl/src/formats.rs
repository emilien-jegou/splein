// Responsibility: The per-locale ICU formatters, built once and cached.

// Building an ICU formatter loads CLDR data, so a bar that formats forty numbers
// per frame must build forty nothings. Each is created on first use for a locale
// and kept until the runtime dies; a locale switch adds one entry, it does not
// invalidate the old one (a settings pane that toggles back and forth pays
// twice, once).

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use icu_collator::options::CollatorOptions;
use icu_collator::CollatorBorrowed;
use icu_datetime::{fieldsets, DateTimeFormatter};
use icu_decimal::input::Decimal;
use icu_decimal::options::DecimalFormatterOptions;
use icu_decimal::DecimalFormatter;
use icu_list::options::{ListFormatterOptions, ListLength};
use icu_list::ListFormatter;
use icu_locale::Locale as IcuLocale;
use unic_langid::LanguageIdentifier;
use writeable::Writeable;

use crate::datetime::Stamp;
use crate::locale::Locale;

/// A date renderer with its field set erased, so one map holds every style.
type Renderer = Rc<dyn Fn(&jiff::Zoned) -> String>;

/// The formatter cache. One per runtime, reachable from every [`crate::I18n`].
#[derive(Default)]
pub(crate) struct Formats {
    decimals: RefCell<HashMap<LanguageIdentifier, Option<Rc<DecimalFormatter>>>>,
    lists: RefCell<HashMap<LanguageIdentifier, Option<Rc<ListFormatter>>>>,
    units: RefCell<HashMap<LanguageIdentifier, Option<Rc<ListFormatter>>>>,
    collators: RefCell<HashMap<LanguageIdentifier, Option<Rc<CollatorBorrowed<'static>>>>>,
    stamps: RefCell<HashMap<(LanguageIdentifier, Stamp), Option<Renderer>>>,
}

impl Formats {
    /// An empty cache.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A decimal number in `locale`'s digits and separators.
    ///
    /// `literal` is locale-neutral (see [`crate::number::decimal_literal`]);
    /// a value ICU cannot parse is returned unformatted rather than dropped.
    pub(crate) fn number(&self, locale: &Locale, literal: &str) -> String {
        let Some(formatter) = self.decimal_formatter(locale) else {
            return literal.to_string();
        };
        let Ok(decimal) = literal.parse::<Decimal>() else {
            return literal.to_string();
        };
        formatter.format(&decimal).write_to_string().into_owned()
    }

    /// A conjunction list ("a, b, and c") in `locale`'s pattern, which decides
    /// both the separators and whether a serial comma appears.
    pub(crate) fn list(&self, locale: &Locale, items: &[String]) -> String {
        if items.is_empty() {
            return String::new();
        }
        let Some(formatter) = self.list_formatter(locale) else {
            return items.join(", ");
        };
        formatter
            .format(items.iter().map(String::as_str))
            .write_to_string()
            .into_owned()
    }

    /// A quantity list ("1 h, 2 min"): the unit pattern, which joins with a
    /// comma where the conjunction pattern joins with "and".
    ///
    /// A duration reads as a measurement, not as a sentence, so "1 h and 2 min"
    /// would be the wrong register.
    pub(crate) fn units(&self, locale: &Locale, items: &[String]) -> String {
        if items.is_empty() {
            return String::new();
        }
        let Some(formatter) = self.unit_formatter(locale) else {
            return items.join(", ");
        };
        formatter
            .format(items.iter().map(String::as_str))
            .write_to_string()
            .into_owned()
    }

    /// `a` against `b` under `locale`'s collation, so `Ärger` sorts with `A` in
    /// German instead of after `Z`.
    pub(crate) fn compare(&self, locale: &Locale, a: &str, b: &str) -> Ordering {
        match self.collator(locale) {
            Some(collator) => collator.compare(a, b),
            None => a.cmp(b),
        }
    }

    /// Formats `zoned` as a date, a time, or both.
    ///
    /// A locale whose formatter could not be built renders as ISO-8601 and
    /// reports: a blank slot is indistinguishable from a layout bug, the same
    /// rule the message chain follows.
    pub(crate) fn stamp(&self, locale: &Locale, zoned: &jiff::Zoned, stamp: Stamp) -> String {
        let Some(renderer) = self.stamp_renderer(locale, stamp) else {
            tracing::warn!(
                target: "riode::toolkit",
                locale = locale.tag().as_str(),
                ?stamp,
                "intl: no date formatter; rendering ISO-8601"
            );
            return zoned.to_string();
        };
        renderer(zoned)
    }

    fn decimal_formatter(&self, locale: &Locale) -> Option<Rc<DecimalFormatter>> {
        if let Some(found) = self.decimals.borrow().get(locale.key()) {
            return found.clone();
        }
        let built = icu(locale)
            .and_then(|icu| {
                DecimalFormatter::try_new(icu.into(), DecimalFormatterOptions::default()).ok()
            })
            .map(Rc::new);
        self.decimals.borrow_mut().insert(locale.key().clone(), built.clone());
        built
    }

    fn list_formatter(&self, locale: &Locale) -> Option<Rc<ListFormatter>> {
        if let Some(found) = self.lists.borrow().get(locale.key()) {
            return found.clone();
        }
        let options = ListFormatterOptions::default().with_length(ListLength::Wide);
        let built = icu(locale)
            .and_then(|icu| ListFormatter::try_new_and(icu.into(), options).ok())
            .map(Rc::new);
        self.lists.borrow_mut().insert(locale.key().clone(), built.clone());
        built
    }

    fn unit_formatter(&self, locale: &Locale) -> Option<Rc<ListFormatter>> {
        if let Some(found) = self.units.borrow().get(locale.key()) {
            return found.clone();
        }
        let options = ListFormatterOptions::default().with_length(ListLength::Wide);
        let built = icu(locale)
            .and_then(|icu| ListFormatter::try_new_unit(icu.into(), options).ok())
            .map(Rc::new);
        self.units.borrow_mut().insert(locale.key().clone(), built.clone());
        built
    }

    fn collator(&self, locale: &Locale) -> Option<Rc<CollatorBorrowed<'static>>> {
        if let Some(found) = self.collators.borrow().get(locale.key()) {
            return found.clone();
        }
        let built = icu(locale)
            .and_then(|icu| CollatorBorrowed::try_new(icu.into(), CollatorOptions::default()).ok())
            .map(Rc::new);
        self.collators.borrow_mut().insert(locale.key().clone(), built.clone());
        built
    }

    fn stamp_renderer(&self, locale: &Locale, stamp: Stamp) -> Option<Renderer> {
        let key = (locale.key().clone(), stamp);
        if let Some(found) = self.stamps.borrow().get(&key) {
            return found.clone();
        }
        let built = icu(locale).and_then(|icu| build_renderer(icu, stamp));
        self.stamps.borrow_mut().insert(key, built.clone());
        built
    }
}

/// The locale as ICU4X wants it. `None` when the tag is one BCP-47 rejects,
/// which `Locale::parse` has already screened.
fn icu(locale: &Locale) -> Option<IcuLocale> {
    IcuLocale::try_from_str(&locale.tag()).ok()
}

/// Chooses the field set for a style and boxes its formatter.
///
/// The field set is a *type* in ICU4X — that is how unneeded data gets dropped
/// from the binary — so the style is matched here, once, rather than carried
/// around as a value and resolved per format call.
fn build_renderer(locale: IcuLocale, stamp: Stamp) -> Option<Renderer> {
    match stamp {
        Stamp::Date(style) => {
            let field_set = date_field_set(style);
            let formatter = DateTimeFormatter::try_new(locale.into(), field_set).ok()?;
            Some(Rc::new(move |zoned: &jiff::Zoned| {
                formatter.format(zoned).write_to_string().into_owned()
            }))
        }
        Stamp::Time(style) => {
            let field_set = time_field_set(style);
            let formatter = DateTimeFormatter::try_new(locale.into(), field_set).ok()?;
            Some(Rc::new(move |zoned: &jiff::Zoned| {
                formatter.format(zoned).write_to_string().into_owned()
            }))
        }
        Stamp::DateAndTime(date, time) => {
            let field_set = match time {
                crate::datetime::TimeStyle::Short => date_field_set(date).with_time_hm(),
                crate::datetime::TimeStyle::Medium => date_field_set(date).with_time_hms(),
            };
            let formatter = DateTimeFormatter::try_new(locale.into(), field_set).ok()?;
            Some(Rc::new(move |zoned: &jiff::Zoned| {
                formatter.format(zoned).write_to_string().into_owned()
            }))
        }
    }
}

fn date_field_set(style: crate::datetime::DateStyle) -> fieldsets::YMD {
    match style {
        crate::datetime::DateStyle::Short => fieldsets::YMD::short(),
        crate::datetime::DateStyle::Medium => fieldsets::YMD::medium(),
        crate::datetime::DateStyle::Long => fieldsets::YMD::long(),
    }
}

fn time_field_set(style: crate::datetime::TimeStyle) -> fieldsets::T {
    match style {
        crate::datetime::TimeStyle::Short => fieldsets::T::short(),
        crate::datetime::TimeStyle::Medium => fieldsets::T::medium(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datetime::{DateStyle, TimeStyle};

    /// Mock-first: a `jiff::Zoned` built by hand, no daemon, no system zone.
    fn noon() -> jiff::Zoned {
        jiff::Timestamp::from_second(1_796_040_000)
            .expect("valid")
            .to_zoned(jiff::tz::TimeZone::UTC)
    }

    #[test]
    fn a_stamp_never_renders_blank_for_the_builtin_locales() {
        let formats = Formats::new();
        for tag in ["en", "fr", "fr-CA", "de", "ar", "ja"] {
            let Some(locale) = Locale::parse(tag) else {
                continue;
            };
            for stamp in [
                Stamp::Date(DateStyle::Short),
                Stamp::Date(DateStyle::Medium),
                Stamp::Time(TimeStyle::Short),
                Stamp::DateAndTime(DateStyle::Medium, TimeStyle::Short),
            ] {
                let text = formats.stamp(&locale, &noon(), stamp);
                assert!(!text.trim().is_empty(), "{tag}/{stamp:?} rendered blank");
            }
        }
    }
}
