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
fn text_names_match_json_names() {
    for category in NewsCategory::ALL {
        assert_eq!(
            serde_json::to_value(category).unwrap(),
            json!(category.as_str())
        );
    }
}

#[test]
fn parse_reads_back_every_name() {
    for category in NewsCategory::ALL {
        assert_eq!(NewsCategory::parse(category.as_str()), Some(category));
    }
    assert_eq!(NewsCategory::parse("crypto"), None);
    assert_eq!(NewsCategory::parse("US_MACRO"), None);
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
        FeedError::Part {
            name: "distributions file".to_string(),
            error: Box::new(FeedError::Status(503)),
        },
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
            "distributions file: server answered with http status 503",
        ]
    );
}
