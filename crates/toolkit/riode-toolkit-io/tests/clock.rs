// Responsibility: Hermetic clock tests — civil-time math, no engine, no waits.

use riode_toolkit_io::WallTime;

#[test]
fn the_epoch_is_1970_01_01() {
    let t = WallTime::from_unix(0);
    assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (1970, 1, 1, 0, 0, 0));
}

#[test]
fn a_known_instant_reads_back_correctly() {
    // 2026-01-15 12:34:56 UTC = 1768480496
    let t = WallTime::from_unix(1_768_480_496);
    assert_eq!((t.year, t.month, t.day), (2026, 1, 15));
    assert_eq!((t.hour, t.minute, t.second), (12, 34, 56));
}

#[test]
fn leap_year_boundaries_roll_over_correctly() {
    // 2024-02-29 23:59:59 UTC = 1709251199; +1s is 2024-03-01
    assert_eq!((WallTime::from_unix(1_709_251_199).month, WallTime::from_unix(1_709_251_199).day), (2, 29));
    let next = WallTime::from_unix(1_709_251_200);
    assert_eq!((next.year, next.month, next.day), (2024, 3, 1));
    assert_eq!((next.hour, next.minute, next.second), (0, 0, 0));
}
