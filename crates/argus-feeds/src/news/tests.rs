use super::*;
use serde_json::json;

#[test]
fn category_uses_contract_names() {
    let names = [
        NewsCategory::UsMacro,
        NewsCategory::Sector,
        NewsCategory::Global,
    ]
    .map(|category| serde_json::to_value(category).unwrap());

    assert_eq!(names, [json!("us_macro"), json!("sector"), json!("global")]);
}

#[test]
fn unknown_category_is_rejected() {
    assert!(serde_json::from_value::<NewsCategory>(json!("crypto")).is_err());
}

#[test]
fn parse_error_explains_the_reason() {
    let error = FeedError::Parse("missing channel".to_string());

    assert_eq!(
        error.to_string(),
        "feed could not be parsed: missing channel"
    );
}
