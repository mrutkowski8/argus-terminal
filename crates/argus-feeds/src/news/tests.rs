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
fn errors_explain_the_reason() {
    let messages = [
        FeedError::Network("connection refused".to_string()),
        FeedError::Timeout,
        FeedError::Status(403),
        FeedError::TooLarge {
            limit_bytes: 2_097_152,
        },
        FeedError::Parse("missing channel".to_string()),
    ]
    .map(|error| error.to_string());

    assert_eq!(
        messages,
        [
            "network error: connection refused",
            "request timed out",
            "server answered with http status 403",
            "response is larger than 2097152 bytes",
            "feed could not be parsed: missing channel",
        ]
    );
}
