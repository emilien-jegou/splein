// Responsibility: The IMF-fixdate grammar's own tests — the dates it accepts, and the malformed
// header it must refuse rather than turn into an arbitrary delay.

use super::*;

#[test]
fn a_date_parses_to_the_instant_it_names() {
    // RFC 9110's own example, which is also the format's canonical spelling.
    let date = "Sun, 06 Nov 1994 08:49:37 GMT".parse::<HttpDate>().expect("a real date");
    assert_eq!(
        date.at(),
        UNIX_EPOCH + Duration::from_secs(784_111_777),
        "the epoch second RFC 9110's example is"
    );
    assert_eq!(date.render(), "Sun, 06 Nov 1994 08:49:37 GMT");
}

#[test]
fn the_parse_is_the_inverse_of_the_render() {
    for epoch in [0u64, 1_445_428_800, 1_700_000_000, 2_147_483_647] {
        let at = UNIX_EPOCH + Duration::from_secs(epoch);
        let spelled = HttpDate { at }.render();
        assert_eq!(
            spelled.as_str().parse::<HttpDate>().map(HttpDate::at),
            Ok(at),
            "{spelled}"
        );
    }
}

#[test]
fn an_impossible_day_of_month_is_rejected() {
    for header in [
        "Sun, 31 Feb 1994 08:49:37 GMT",
        "Sun, 31 Apr 1994 08:49:37 GMT",
        "Sun, 32 Jan 1994 08:49:37 GMT",
        "Sun, 00 Jan 1994 08:49:37 GMT",
    ] {
        assert!(
            header.parse::<HttpDate>().is_err(),
            "`{header}` names a day that month does not have"
        );
    }
    // A leap day exists only in a leap year: the same rule, asked of February.
    assert!("Tue, 29 Feb 1996 00:00:00 GMT".parse::<HttpDate>().is_ok());
    assert!("Tue, 29 Feb 1997 00:00:00 GMT".parse::<HttpDate>().is_err());
}

#[test]
fn a_clock_field_out_of_range_is_rejected() {
    for header in [
        "Sun, 06 Nov 1994 24:00:00 GMT",
        "Sun, 06 Nov 1994 23:60:00 GMT",
        "Sun, 06 Nov 1994 23:59:60 GMT",
        "Sun, 06 Nov 1994 8:49:37 GMT",
        "Sun, 06 Nov 1994 08:49 GMT",
    ] {
        assert!(header.parse::<HttpDate>().is_err(), "`{header}`");
    }
}

#[test]
fn a_trailing_field_is_rejected() {
    let trailing = "Sun, 06 Nov 1994 08:49:37 GMT extra";
    // `GMT` is not the last word, so the suffix check refuses it first.
    assert!(trailing.parse::<HttpDate>().is_err());
    // And with the timezone where the format puts it, a field after the clock is
    // still a field the format does not have.
    assert!("Sun, 06 Nov 1994 08:49:37 x GMT".parse::<HttpDate>().is_err());
    let padded = "Sun, 6 Nov 1994 08:49:37 GMT";
    assert!(padded.parse::<HttpDate>().is_err(), "the day is two digits");
}

#[test]
fn a_refusal_says_what_was_expected() {
    let error = "Sun, 06 Nov 1994 08:49:37".parse::<HttpDate>().expect_err("no timezone");
    assert!(error.to_string().contains("GMT"), "{error}");
    let month = "Sun, 06 Novv 1994 08:49:37 GMT".parse::<HttpDate>().expect_err("bad month");
    assert!(month.to_string().contains("month"), "{month}");
}
