// Responsibility: Facade of riode-toolkit-intl — locale, messages, formatting, zones.

//! Every string in a shell is hardcoded English today, and `riode-toolkit-io`'s
//! wall clock reads UTC and says so. Both holes are one problem: a date is
//! formatted in a locale *and* a zone, and splitting them produces two
//! conventions.
//!
//! ```text
//! let i18n = use_i18n()
//!     .catalog(Locale::en(), include_str!("../locales/en.ftl"))
//!     .catalog(Locale::fr(), include_str!("../locales/fr.ftl"))
//!     .fallback(Locale::en())
//!     .call();
//!
//! i18n.t("mail.unread").count(unread.get()).get();   // "3 unread"
//! i18n.number(1234.5, NumberStyle::Decimal);         // "1,234.5" / "1 234,5"
//! i18n.date(updated_at, DateStyle::Medium);          // "Nov 30, 2026"
//! i18n.relative(signal).get();                       // "3 minutes ago", and it ages
//! use_time_zone().get().offset_at(now);              // DST-correct seconds
//! ```
//!
//! The locale is a signal rather than a global, so `i18n.set_locale(..)`
//! re-evaluates every message and every formatted value that read it. There is
//! no `changeLanguage` re-render sweep: reading is what subscribes.
//!
//! # What each question is delegated to
//!
//! | Question | Crate | Why not here |
//! | :--- | :--- | :--- |
//! | Tag grammar, subtags, script direction | `unic-langid` | CLDR subtag tables |
//! | The OS's language | `sys-locale` | per-platform APIs |
//! | Messages, plurals, genders, selectors | `fluent-bundle` | FTL grammar is the point |
//! | Digit grouping, separators, numbering systems | `icu_decimal` | CLDR numbering data |
//! | Date and time patterns | `icu_datetime` | CLDR skeleton data |
//! | Conjunction lists | `icu_list` | CLDR list patterns |
//! | Collation | `icu_collator` | UCA + per-language tailoring |
//! | Calendar math and time zone rules | `jiff` | tz database, POSIX `TZ` |
//!
//! What is *not* delegated, and is deliberately this crate's: the style
//! vocabulary (`NumberStyle`, `DateStyle`), the bucket a relative time falls
//! into, the 1024 ladder, the missing-key rule, and the built-in English
//! defaults in [`defaults`]. Those are policy, and a policy chosen by a
//! dependency is a policy nobody can change.
//!
//! # Missing messages
//!
//! A key no catalog defines renders as the key (`"mail.unread"`), never as an
//! empty string and never as a panic: a blank label is indistinguishable from a
//! layout bug, and a missing translation must not take down a bar.
//!
//! # Deferred, named so it is not assumed
//!
//! Compact/currency notation (`icu_experimental`), a message-extraction script,
//! compile-time `t!()` codegen (it bakes the locale into the binary and blocks
//! runtime switching), and per-zone *names* ("Pacific Time") rather than offsets.

pub mod catalog;
pub mod datetime;
pub mod defaults;
pub mod formats;
mod formatting;
pub mod i18n;
pub mod locale;
pub mod number;
pub mod text;
pub mod use_i18n;
pub mod zone;

pub use catalog::{Catalog, CatalogBuilder};
pub use datetime::{Age, AgeUnit, DateStyle, TimeStyle};
pub use defaults::BUILTIN;
pub use i18n::I18n;
pub use locale::{Direction, Locale};
pub use number::{byte_parts, decimal_literal, ByteUnit, NumberStyle};
pub use text::{ArgValue, Text};
pub use use_i18n::{use_i18n, I18nBuilder};
pub use zone::{time_zone_signal, use_time_zone, TimeZone};
