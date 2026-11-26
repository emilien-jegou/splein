// Responsibility: Unit tests for /proc/self/smaps_rollup parsing.

use super::*;

const ROLLUP: &str = "\
55a0c3f5-0000-0000-0000-000000000000:
Rss:              102400 kB
Pss:               76800 kB
Shared_Clean:      20480 kB
Shared_Dirty:          0 kB
Private_Clean:      4096 kB
Private_Dirty:     51200 kB
";

#[test]
fn parses_rss_pss_and_private_pages_from_rollup() {
    let sample = parse_smaps_rollup(ROLLUP).unwrap();
    assert_eq!(sample.resident_bytes, 100 * 1024 * 1024);
    assert_eq!(sample.proportional_bytes, 75 * 1024 * 1024);
    assert_eq!(sample.unique_bytes, 55_296 * 1024);
    assert_eq!(sample.shared_bytes, 20 * 1024 * 1024);
}

#[test]
fn missing_private_lines_still_yield_uss_zero() {
    let sample = parse_smaps_rollup("Rss: 100 kB\nPss: 50 kB\n").unwrap();
    assert_eq!(sample.unique_bytes, 0);
    assert_eq!(sample.proportional_bytes, 51_200);
}

#[test]
fn absent_fields_are_not_a_sample() {
    assert!(parse_smaps_rollup("Private_Dirty: 10 kB\n").is_none());
}

#[test]
fn private_pages_never_exceed_resident_pages() {
    let sample = parse_smaps_rollup(ROLLUP).unwrap();
    assert!(sample.unique_bytes <= sample.resident_bytes);
}
