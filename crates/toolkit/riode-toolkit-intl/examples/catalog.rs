// Responsibility: Renders messages, numbers, dates and lists from one i18n handle, headlessly.

// `cargo run -p riode-toolkit-intl --example catalog`. Formatting has no universal
// invariant, so this prints every shape rather than asserting a table: what it
// prints is what the tests pin in `tests/hooks.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_intl::{
    use_i18n, DateStyle, Locale, NumberStyle, TimeStyle, TimeZone,
};

const EN: &str = r#"
greeting = Hello, { $name }
mail-unread =
    { $count ->
        [one] { $count } unread message
       *[other] { $count } unread messages
    }
"#;

const FR: &str = r#"
greeting = Bonjour, { $name }
mail-unread =
    { $count ->
        [one] { $count } message non lu
       *[other] { $count } messages non lus
    }
"#;

/// 2026-11-30T12:00:00Z, so a date has one right answer.
const NOON: i64 = 1_796_040_000;

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let i18n = cx.enter_keyed("status", || {
        use_i18n()
            .catalog(Locale::en(), EN)
            .catalog(Locale::fr(), FR)
            .fallback(Locale::en())
            .default_locale(Locale::fr())
            .call()
    });

    println!("locale: {} direction: {:?}", i18n.locale_value().tag(), i18n.direction_value());
    println!("greeting: {}", i18n.t("greeting").arg("name", "Ada").get());
    // Plurals are the catalog's CLDR data, not arithmetic in the shell.
    for count in [0, 1, 5] {
        println!("  {count}: {}", i18n.t("mail-unread").count(count).get());
    }
    // A dotted key a call site would naturally write resolves to the hyphenated id.
    println!("dotted key: {}", i18n.t("mail.unread").count(2).get());
    // A key nobody translated is reported, not silently empty.
    let missing = i18n.t("settings.unknown");
    println!("missing: is_missing={} renders={:?}", missing.is_missing(), missing.get());

    println!("number: {}", i18n.number(1_234.5, NumberStyle::Decimal));
    println!("percent: {}", i18n.number(0.42, NumberStyle::Percent));
    println!("bytes: {} / {}", i18n.bytes(1024.0), i18n.bytes(5_242_880.0));
    println!("date: {}", i18n.date(NOON, DateStyle::Medium));
    println!("datetime: {}", i18n.datetime(NOON, DateStyle::Long, TimeStyle::Short));
    println!("duration: {}", i18n.duration(3_725));
    println!(
        "list: {}",
        i18n.list(&["alpha".to_string(), "beta".to_string(), "gamma".to_string()])
    );
    println!("relative: {}", i18n.relative_at(NOON - 90));

    // One locale at a time: switching is a signal write, so every view re-renders.
    i18n.set_locale(Locale::en());
    println!("after switch: {} / {}", i18n.locale_value().tag(), i18n.t("greeting").arg("name", "Ada").get());
    assert_eq!(i18n.t("greeting").arg("name", "Ada").get(), "Hello, Ada");

    let tokyo = TimeZone::named("Asia/Tokyo").expect("zoneinfo has Tokyo");
    i18n.set_time_zone(tokyo.clone());
    println!(
        "tokyo: {} offset={}s dst={}",
        i18n.time_with_zone(NOON, &tokyo, TimeStyle::Short),
        tokyo.offset_at(NOON),
        tokyo.is_dst_at(NOON)
    );

    // Sorting is the locale's collation, not `str`'s byte order.
    let mut names = vec!["Zoe".to_string(), "ada".to_string(), "Émile".to_string()];
    i18n.sort_by(&mut names, |name| name.clone());
    println!("collated: {names:?}");

    println!("declared locales: {:?}", i18n.locales().iter().map(Locale::tag).collect::<Vec<_>>());
}
