// Responsibility: The formatting half of the I18n handle — numbers, dates, durations, lists, order.

// Split from `i18n` because they answer different questions: that file owns the
// locale state and the message chain, this one owns "what do these digits look
// like in this language". Every method here reads the locale at call time, so a
// handle captured in a closure is still correct after a switch.

use std::cmp::Ordering;

use crate::datetime::{duration_parts, DateStyle, Stamp, TimeStyle};
use crate::i18n::{out_of_range, I18n};
use crate::number::{byte_parts, decimal_literal, NumberStyle};
use crate::zone::TimeZone;

impl I18n {
    /// A number in the current locale.
    pub fn number(&self, value: f64, style: NumberStyle) -> String {
        match style {
            NumberStyle::Decimal => self.decimal(value),
            NumberStyle::Bytes => self.bytes(value),
            NumberStyle::Percent => {
                let percent = self.decimal(value * style.scale());
                self.t("percent").arg("value", percent).get()
            }
        }
    }

    /// A byte count, scaled and labelled: `1.4 MB`.
    pub fn bytes(&self, bytes: f64) -> String {
        let (mantissa, unit) = byte_parts(bytes);
        let value = self.decimal(mantissa);
        self.t(unit.key()).arg("value", value).get()
    }

    fn decimal(&self, value: f64) -> String {
        self.inner
            .formats
            .number(&self.locale_value(), &decimal_literal(value))
    }

    /// A date, in the display zone.
    pub fn date(&self, at: i64, style: DateStyle) -> String {
        self.stamp(at, Stamp::Date(style))
    }

    /// A time of day, in the display zone.
    pub fn time(&self, at: i64, style: TimeStyle) -> String {
        self.stamp(at, Stamp::Time(style))
    }

    /// A date and a time together.
    pub fn datetime(&self, at: i64, date: DateStyle, time: TimeStyle) -> String {
        self.stamp(at, Stamp::DateAndTime(date, time))
    }

    /// A time of day in a *given* zone, for a world clock.
    pub fn time_with_zone(&self, at: i64, zone: &TimeZone, style: TimeStyle) -> String {
        let Some(zoned) = zone.zoned(at) else {
            return out_of_range(at);
        };
        self.inner
            .formats
            .stamp(&self.locale_value(), &zoned, Stamp::Time(style))
    }

    /// A duration as its two largest units: `1 h, 2 min`.
    pub fn duration(&self, seconds: i64) -> String {
        let texts: Vec<String> = duration_parts(seconds)
            .iter()
            .map(|(count, unit)| self.t(unit.unit_key()).count(*count).get())
            .collect();
        self.inner.formats.units(&self.locale_value(), &texts)
    }

    /// A conjunction list: `a, b, and c`.
    pub fn list(&self, items: &[String]) -> String {
        self.inner.formats.list(&self.locale_value(), items)
    }

    /// Orders two strings under the current locale's collation, so `Ärger`
    /// files with `A` in German rather than after `Z`.
    pub fn collate(&self, a: &str, b: &str) -> Ordering {
        self.inner.formats.compare(&self.locale_value(), a, b)
    }

    /// Sorts a slice by a string key, under the current collation.
    ///
    /// Reading the locale here is what makes a list re-sort on a language
    /// switch: the sort happens during a build, and the build is what re-runs.
    pub fn sort_by<T>(&self, items: &mut [T], key: impl Fn(&T) -> String) {
        let locale = self.locale_value();
        let formats = &self.inner.formats;
        items.sort_by(|a, b| formats.compare(&locale, &key(a), &key(b)));
    }

    fn stamp(&self, at: i64, stamp: Stamp) -> String {
        let zone = self.zone.get();
        let Some(zoned) = zone.zoned(at) else {
            return out_of_range(at);
        };
        self.inner
            .formats
            .stamp(&self.locale_value(), &zoned, stamp)
    }
}
