// Responsibility: Regression tests for Clippy warning source attribution.

use super::is_skipped;
use crate::Config;
use serde_json::json;

#[test]
fn skip_policy_uses_the_primary_span_not_an_excluded_secondary_span() {
    let warning = json!({
        "spans": [
            {"file_name": "vendor/maio/generated.rs", "is_primary": false},
            {"file_name": "crates/app/src/lib.rs", "is_primary": true}
        ]
    });

    assert!(!is_skipped(&warning, &Config::default()));
}
