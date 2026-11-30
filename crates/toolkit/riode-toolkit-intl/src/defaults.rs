// Responsibility: The compiled-in English messages a shell needs before any catalog is loaded.

// Relative time, durations, byte sizes and the percent sign are *words*, and a
// toolkit that printed "3m ago" itself would be untranslatable by design. So
// they ship as a Fluent resource, always present, always lowest in the chain:
// an app that adds its own `time-minute-ago` overrides this one, and an app that
// adds only `mail-*` still gets readable timestamps.
//
// This is not an English catalog pretending to be i18n — it is the fallback a
// missing translation lands on, and the file a translator copies.
//
// The ids are hyphenated because FTL forbids a dot in a message id. Callers may
// still ask for `t("time.minute-ago")`: the catalog folds dots to hyphens on the
// second attempt, so a dotted namespace convention survives on the call side.

use crate::catalog::Catalog;
use crate::locale::Locale;

/// The built-in messages.
pub const BUILTIN: &str = r#"
time-now = just now

time-second-ago =
    { $count ->
        [one] { $count } second ago
       *[other] { $count } seconds ago
    }

time-minute-ago =
    { $count ->
        [one] { $count } minute ago
       *[other] { $count } minutes ago
    }

time-hour-ago =
    { $count ->
        [one] { $count } hour ago
       *[other] { $count } hours ago
    }

time-day-ago =
    { $count ->
        [one] { $count } day ago
       *[other] { $count } days ago
    }

time-month-ago =
    { $count ->
        [one] { $count } month ago
       *[other] { $count } months ago
    }

time-year-ago =
    { $count ->
        [one] { $count } year ago
       *[other] { $count } years ago
    }

time-in-second =
    { $count ->
        [one] in { $count } second
       *[other] in { $count } seconds
    }

time-in-minute =
    { $count ->
        [one] in { $count } minute
       *[other] in { $count } minutes
    }

time-in-hour =
    { $count ->
        [one] in { $count } hour
       *[other] in { $count } hours
    }

time-in-day =
    { $count ->
        [one] in { $count } day
       *[other] in { $count } days
    }

time-in-month =
    { $count ->
        [one] in { $count } month
       *[other] in { $count } months
    }

time-in-year =
    { $count ->
        [one] in { $count } year
       *[other] in { $count } years
    }

unit-second =
    { $count ->
        [one] { $count } s
       *[other] { $count } s
    }

unit-minute =
    { $count ->
        [one] { $count } min
       *[other] { $count } min
    }

unit-hour =
    { $count ->
        [one] { $count } h
       *[other] { $count } h
    }

unit-day =
    { $count ->
        [one] { $count } d
       *[other] { $count } d
    }

unit-month =
    { $count ->
        [one] { $count } mo
       *[other] { $count } mo
    }

unit-year =
    { $count ->
        [one] { $count } y
       *[other] { $count } y
    }

byte-b = { $value } B
byte-kib = { $value } KB
byte-mib = { $value } MB
byte-gib = { $value } GB
byte-tib = { $value } TB
byte-pib = { $value } PB

percent = { $value }%
"#;

/// The built-in catalog: one English bundle.
pub fn catalog() -> Catalog {
    Catalog::builder(Locale::en())
        .add(Locale::en(), BUILTIN)
        .build()
}
