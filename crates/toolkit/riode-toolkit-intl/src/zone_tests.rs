// Responsibility: That a zone read as a bare offset keeps its offset and does not claim a name it does not
// have.

use super::*;

#[test]
fn a_zone_with_no_name_says_local_and_keeps_its_offset() {
    // What `TZ=UTC-3` and a host with no tz database produce: +02:00, and nothing to call it.
    let zone = TimeZone::fixed(7_200).expect("two hours east is a representable offset");
    assert_eq!(zone.name(), None, "there is no IANA name to report");
    assert_eq!(zone.label(), "local", "and the label says exactly that");
    assert_eq!(zone.offset_at(0), 7_200, "the offset is still exact");
    assert!(!zone.is_dst_at(0), "a fixed offset has no rules");
}

#[test]
fn a_named_zone_reports_its_name_and_its_label_alike() {
    let utc = TimeZone::utc();
    assert_eq!(utc.name(), Some("Etc/UTC"));
    assert_eq!(utc.label(), "Etc/UTC");

    let paris = TimeZone::named("Europe/Paris").expect("the tz database is present");
    assert_eq!(paris.name(), Some("Europe/Paris"));
    assert_eq!(paris.label(), "Europe/Paris");
    // Summer time in Paris is +02:00; the point is that the rules, not the label, answer this.
    assert_eq!(paris.offset_at(1_720_000_000), 7_200);
}

#[test]
fn the_system_zone_never_invents_a_name() {
    let zone = TimeZone::system();
    match zone.name() {
        // A host with a tz database: whatever it says is a name jiff can read back.
        Some(name) => assert!(TimeZone::named(name).is_some(), "{name} must round-trip"),
        // A bare offset: the honest answer, and never the `Etc/UTC` this used to say.
        None => assert_eq!(zone.label(), "local"),
    }
}
