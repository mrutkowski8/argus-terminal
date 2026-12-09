use super::*;
use crate::link::normalize_url;
use crate::news::NewsFeed;

fn contact() -> ContactEmail {
    ContactEmail::parse("ops@example.com").unwrap()
}

fn sources(feeds: &[RssFeed]) -> Vec<&str> {
    feeds.iter().map(|feed| feed.source()).collect()
}

#[test]
fn accepts_plain_email_and_trims_it() {
    assert_eq!(
        ContactEmail::parse("  ops@example.com\n").map(|email| email.as_str().to_string()),
        Some("ops@example.com".to_string())
    );
}

#[test]
fn rejects_malformed_emails() {
    for raw in [
        "",
        "   ",
        "ops.example.com",
        "@example.com",
        "ops@",
        "ops@localhost",
        "ops@.example.com",
        "ops@example.com.",
        "ops@two@example.com",
        "ops team@example.com",
        "ops(x)@example.com",
        "ops@example.com\r\nX-Injected: 1",
        "zażółć@example.com",
    ] {
        assert_eq!(ContactEmail::parse(raw), None, "{raw:?}");
    }
}

#[test]
fn rejects_overlong_email() {
    let raw = format!("{}@example.com", "a".repeat(250));

    assert_eq!(ContactEmail::parse(&raw), None);
}

#[test]
fn user_agent_names_product_and_version() {
    assert_eq!(
        user_agent(None),
        format!("argus-terminal/{}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn user_agent_carries_contact_when_given() {
    assert_eq!(
        user_agent(Some(&contact())),
        format!(
            "argus-terminal/{} (ops@example.com)",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn fed_and_bea_run_without_contact() {
    assert_eq!(
        sources(&official_feeds(None)),
        ["Federal Reserve Board", "U.S. Bureau of Economic Analysis"]
    );
}

#[test]
fn sec_joins_only_with_contact() {
    assert_eq!(
        sources(&official_feeds(Some(&contact()))),
        [
            "Federal Reserve Board",
            "U.S. Bureau of Economic Analysis",
            "U.S. Securities and Exchange Commission",
        ]
    );
}

#[test]
fn every_feed_url_is_already_normalized_https() {
    for feed in official_feeds(Some(&contact())) {
        assert_eq!(normalize_url(feed.url()).as_deref(), Some(feed.url()));
    }
}
