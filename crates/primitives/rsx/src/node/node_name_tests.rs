// Responsibility: Regression tests for template-node name parsing and classification.

use super::NodeName;
use syn::parse_str;

#[test]
fn dashed_name_classification_does_not_assume_the_first_pair_has_punctuation() {
    let plain: NodeName = parse_str("div").unwrap();
    let dashed: NodeName = parse_str("data-value").unwrap();

    assert!(!plain.is_dashed());
    assert!(dashed.is_dashed());
}
