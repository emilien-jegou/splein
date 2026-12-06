// Responsibility: The intl hooks inside a real component scope — locale, catalogs, formats, zones.

// Unit tests cover the parts (a locale tag, a bucket, a literal). These cover the
// *hook*: that `use_i18n` allocates on a scope, that one runtime has one
// language, and that what a translator writes is what a view reads.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_intl::{
    use_i18n, use_time_zone, DateStyle, Locale, NumberStyle, TimeStyle, TimeZone,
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

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// 2026-11-30T12:00:00Z, so a date assertion has one right answer.
const NOON: i64 = 1_796_040_000;

#[test]
fn a_message_renders_in_the_declared_locale() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || {
        use_i18n()
            .catalog(Locale::en(), EN)
            .catalog(Locale::fr(), FR)
            .default_locale(Locale::fr())
            .call()
    });

    assert_eq!(i18n.locale_value().tag(), "fr");
    assert_eq!(
        i18n.t("greeting").arg("name", "Ada").get(),
        "Bonjour, Ada"
    );
}

#[test]
fn switching_the_locale_re_renders_the_same_handle() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || {
        use_i18n()
            .catalog(Locale::en(), EN)
            .catalog(Locale::fr(), FR)
            .default_locale(Locale::en())
            .call()
    });

    let greeting = i18n.t("greeting").arg("name", "Ada");
    assert_eq!(greeting.get(), "Hello, Ada");

    // The handle was built before the switch, and is still correct after it.
    i18n.set_locale(Locale::fr());
    assert_eq!(greeting.get(), "Bonjour, Ada");
}

#[test]
fn plurals_come_from_the_catalog_not_from_a_suffix_convention() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || {
        use_i18n()
            .catalog(Locale::en(), EN)
            .catalog(Locale::fr(), FR)
            .default_locale(Locale::en())
            .call()
    });

    assert_eq!(i18n.t("mail-unread").count(1).get(), "1 unread message");
    assert_eq!(i18n.t("mail-unread").count(3).get(), "3 unread messages");

    i18n.set_locale(Locale::fr());
    assert_eq!(i18n.t("mail-unread").count(1).get(), "1 message non lu");
    assert_eq!(i18n.t("mail-unread").count(3).get(), "3 messages non lus");
}

#[test]
fn a_missing_key_renders_as_the_key() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().catalog(Locale::en(), EN).call());

    assert_eq!(i18n.t("mail.bogus").get(), "mail.bogus");
    assert!(i18n.t("mail.bogus").is_missing());
    assert!(!i18n.t("greeting").is_missing());
}

#[test]
fn one_runtime_speaks_one_language() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let first = cx.enter_keyed("bar", || {
        use_i18n()
            .catalog(Locale::en(), EN)
            .catalog(Locale::fr(), FR)
            .default_locale(Locale::en())
            .call()
    });
    let second = cx.enter_keyed("panel", || use_i18n().default_locale(Locale::en()).call());

    first.set_locale(Locale::fr());
    assert_eq!(second.locale_value().tag(), "fr");
}

#[test]
fn numbers_are_grouped_by_locale() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());

    i18n.set_locale(Locale::en());
    assert_eq!(i18n.number(1234.5, NumberStyle::Decimal), "1,234.5");
    assert_eq!(i18n.number(0.42, NumberStyle::Percent), "42%");

    // French groups with a space and separates with a comma; the exact space is
    // CLDR's business (it is a narrow no-break space in current data).
    i18n.set_locale(Locale::fr());
    let grouped = i18n.number(1234.5, NumberStyle::Decimal);
    assert!(grouped.contains(','), "{grouped} should use a decimal comma");
    assert!(!grouped.contains('.'), "{grouped} should not use a point");
}

#[test]
fn bytes_climb_the_ladder_and_take_their_label_from_the_catalog() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());

    i18n.set_locale(Locale::en());
    assert_eq!(i18n.bytes(512.0), "512 B");
    assert_eq!(i18n.bytes(1_468_006.0), "1.4 MB");
}

#[test]
fn a_duration_keeps_two_units_and_joins_like_a_measurement() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());

    i18n.set_locale(Locale::en());
    assert_eq!(i18n.duration(3_725), "1 h, 2 min");
}

#[test]
fn dates_and_times_follow_the_locale() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());
    i18n.set_time_zone(TimeZone::utc());

    i18n.set_locale(Locale::en());
    let english = i18n.date(NOON, DateStyle::Medium);
    let english_time = i18n.time(NOON, TimeStyle::Short);
    assert!(english.contains("Nov"), "{english}");
    assert!(english.contains("2026"), "{english}");
    assert!(english_time.contains("12"), "{english_time}");

    i18n.set_locale(Locale::fr());
    let french = i18n.date(NOON, DateStyle::Medium);
    assert_ne!(french, english);
    assert!(french.contains("2026"), "{french}");
}

#[test]
fn relative_time_words_itself_and_switches_direction() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());
    i18n.set_locale(Locale::en());

    let now = riode_toolkit_intl::datetime::now_unix();
    assert_eq!(i18n.relative_at(now - 90), "1 minute ago");
    assert_eq!(i18n.relative_at(now - 2), "just now");
    assert_eq!(i18n.relative_at(now + 90), "in 1 minute");
}

#[test]
fn collation_orders_case_insensitively_where_byte_order_would_not() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());
    i18n.set_locale(Locale::en());

    assert_eq!(
        i18n.collate("apple", "Banana"),
        std::cmp::Ordering::Less,
        "a collator compares case-insensitively; `str::cmp` would not"
    );

    let mut names = vec!["Zimmer".to_string(), "Ärger".to_string()];
    i18n.sort_by(&mut names, |name| name.clone());
    assert_eq!(names, vec!["Ärger".to_string(), "Zimmer".to_string()]);
}

#[test]
fn direction_comes_from_the_locale() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());

    i18n.set_locale(Locale::parse("ar").expect("parse"));
    assert!(i18n.direction_value().is_rtl());
    i18n.set_locale(Locale::en());
    assert!(!i18n.direction_value().is_rtl());
}

#[test]
fn the_zone_signal_answers_dst_correctly_for_the_date_asked() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let zone = cx.enter_keyed("status", use_time_zone);
    zone.set(TimeZone::named("Europe/Paris").expect("tzdb"));

    let summer = zone.get();
    // 2026-07-01T12:00:00Z (CEST, +2) and 2026-01-15T12:00:00Z (CET, +1).
    assert_eq!(summer.offset_at(1_782_907_200), 7_200);
    assert!(summer.is_dst_at(1_782_907_200));
    assert_eq!(summer.offset_at(1_768_478_400), 3_600);
    assert!(!summer.is_dst_at(1_768_478_400));
}

#[test]
fn a_rebound_argument_keeps_the_last_value_and_one_slot() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || {
        use_i18n().catalog(Locale::en(), EN).call()
    });
    i18n.set_locale(Locale::en());

    // Two bindings of one name: the later one wins, and the earlier one is not
    // still sitting in the argument list — the render and the `Debug` view have
    // to agree about that, or the next reader debugs a value nothing uses.
    let text = i18n
        .t("greeting")
        .arg("name", "Ada")
        .arg("name", "Grace");
    assert_eq!(text.get(), "Hello, Grace");
    assert_eq!(format!("{text:?}").matches("Ada").count(), 0, "{text:?}");
    assert_eq!(format!("{text:?}").matches("Grace").count(), 1, "{text:?}");

    // Both binding orders, for the name `count` is a coincidence of: `count`
    // sets `$count`, so whichever of the two ran last is the value.
    assert_eq!(
        i18n.t("mail-unread").count(1).arg("count", 3).get(),
        "3 unread messages"
    );
    assert_eq!(
        i18n.t("mail-unread").arg("count", 3).count(1).get(),
        "1 unread message"
    );
}

#[test]
fn an_out_of_range_timestamp_renders_instead_of_panicking() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let i18n = cx.enter_keyed("status", || use_i18n().detect().call());
    i18n.set_locale(Locale::en());

    // `now - i64::MIN` overflows an `i64`: a bare subtraction panics in debug and
    // wraps to a negative number in release, which reads as a future timestamp.
    let ancient = i18n.relative_at(i64::MIN);
    assert!(ancient.contains("ago"), "{ancient}");
    // And a timestamp past the end of the range is a long way off, not a crash.
    let distant = i18n.relative_at(i64::MAX);
    assert!(distant.contains("in "), "{distant}");
}
