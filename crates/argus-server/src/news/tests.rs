use std::net::TcpListener;

use argus_feeds::{FetchLimits, NewsCategory, RssFeed};
use serde_json::json;

use super::*;

const FED: &str = "Federal Reserve Board";
const BEA: &str = "U.S. Bureau of Economic Analysis";
const SOURCES: [&str; 2] = [FED, BEA];
const T1: &str = "2026-12-09T09:00:00Z";
const FED_PUBLISHED: &str = "2026-12-08T19:00:00Z";

fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn minutes_after_t1(minutes: i64) -> Timestamp {
    timestamp(T1) + SignedDuration::from_mins(minutes)
}

fn release(source: &str, url: &str, published_at: &str) -> FetchedNews {
    FetchedNews {
        url: url.to_string(),
        title: format!("{source} release"),
        source: source.to_string(),
        category: NewsCategory::UsMacro,
        sectors: Vec::new(),
        published_at: timestamp(published_at),
    }
}

fn fed_release() -> FetchedNews {
    release(FED, "https://www.federalreserve.gov/fomc", FED_PUBLISHED)
}

fn bea_release() -> FetchedNews {
    release(
        BEA,
        "https://www.bea.gov/news/2026/gdp",
        "2026-12-08T13:30:00Z",
    )
}

fn success(source: &str, items: Vec<FetchedNews>) -> FeedOutcome {
    FeedOutcome {
        source: source.to_string(),
        result: Ok(items),
    }
}

fn failure(source: &str, error: FeedError) -> FeedOutcome {
    FeedOutcome {
        source: source.to_string(),
        result: Err(error),
    }
}

fn both_succeed() -> [FeedOutcome; 2] {
    [
        success(FED, vec![fed_release()]),
        success(BEA, vec![bea_release()]),
    ]
}

fn memory_db() -> Database {
    Database::open_in_memory().unwrap()
}

fn load(db: &Database, now: Timestamp) -> NewsResponse {
    load_news(db, &SOURCES, 50, now).unwrap()
}

fn refused_https_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}/feed.xml", listener.local_addr().unwrap());
    drop(listener);
    url
}

#[test]
fn fresh_refresh_gives_honest_delayed_meta() {
    let mut db = memory_db();

    assert_eq!(
        store_outcomes(&mut db, &both_succeed(), timestamp(T1)).unwrap(),
        2
    );
    let response = load(&db, minutes_after_t1(10));

    assert_eq!(response.items.len(), 2);
    assert_eq!(
        response.meta,
        DataMeta {
            source: "Federal Reserve Board, U.S. Bureau of Economic Analysis".to_string(),
            mode: DataMode::Delayed,
            frequency: Frequency::Delayed15m,
            observed_at: Some(timestamp(FED_PUBLISHED)),
            received_at: timestamp(T1),
            stale: false,
            source_unavailable: false,
            note: None,
        }
    );
}

#[test]
fn failed_source_keeps_its_cached_news() {
    let mut db = memory_db();
    store_outcomes(&mut db, &both_succeed(), timestamp(T1)).unwrap();
    let later = minutes_after_t1(15);

    let outcomes = [
        success(FED, vec![fed_release()]),
        failure(BEA, FeedError::Status(403)),
    ];
    assert_eq!(store_outcomes(&mut db, &outcomes, later).unwrap(), 0);
    let response = load(&db, later);

    assert_eq!(response.items.len(), 2);
    assert!(response.meta.source_unavailable);
    assert!(!response.meta.stale);
    assert_eq!(response.meta.received_at, later);
    assert_eq!(
        response.meta.note.as_deref(),
        Some(
            "source unavailable: U.S. Bureau of Economic Analysis \
             (server answered with http status 403)"
        )
    );
}

#[test]
fn total_outage_serves_last_snapshot_with_its_dates() {
    let mut db = memory_db();
    store_outcomes(&mut db, &both_succeed(), timestamp(T1)).unwrap();
    let hour_later = minutes_after_t1(60);

    let outcomes = [
        failure(FED, FeedError::Timeout),
        failure(BEA, FeedError::Network("connection refused".to_string())),
    ];
    store_outcomes(&mut db, &outcomes, hour_later).unwrap();
    let response = load(&db, hour_later);

    assert_eq!(response.items.len(), 2);
    assert_eq!(response.meta.observed_at, Some(timestamp(FED_PUBLISHED)));
    assert_eq!(response.meta.received_at, timestamp(T1));
    assert!(response.meta.stale);
    assert!(response.meta.source_unavailable);
}

#[test]
fn outage_with_empty_cache_has_null_observed_at() {
    let mut db = memory_db();
    let outcomes = [
        failure(FED, FeedError::Network("dns error".to_string())),
        failure(BEA, FeedError::Timeout),
    ];

    store_outcomes(&mut db, &outcomes, timestamp(T1)).unwrap();
    let response = load(&db, timestamp(T1));

    assert!(response.items.is_empty());
    assert_eq!(response.meta.observed_at, None);
    assert_eq!(response.meta.received_at, timestamp(T1));
    assert!(response.meta.stale);
    assert!(response.meta.source_unavailable);
    assert_eq!(
        response.meta.note.as_deref(),
        Some(
            "no cached news yet; source unavailable: \
             Federal Reserve Board (network error: dns error); \
             U.S. Bureau of Economic Analysis (request timed out)"
        )
    );
}

#[test]
fn before_first_refresh_nothing_is_claimed() {
    let response = load(&memory_db(), timestamp(T1));

    assert!(response.items.is_empty());
    assert_eq!(response.meta.observed_at, None);
    assert_eq!(response.meta.received_at, timestamp(T1));
    assert!(response.meta.stale);
    assert!(!response.meta.source_unavailable);
    assert_eq!(response.meta.note.as_deref(), Some("no cached news yet"));
}

#[test]
fn stale_only_after_thirty_minutes_without_success() {
    let mut db = memory_db();
    store_outcomes(&mut db, &both_succeed(), timestamp(T1)).unwrap();

    assert!(!load(&db, minutes_after_t1(30)).meta.stale);
    assert!(load(&db, minutes_after_t1(31)).meta.stale);
}

#[test]
fn source_that_never_succeeded_makes_news_stale() {
    let mut db = memory_db();

    store_outcomes(&mut db, &[success(FED, vec![fed_release()])], timestamp(T1)).unwrap();
    let response = load(&db, timestamp(T1));

    assert!(response.meta.stale);
    assert!(!response.meta.source_unavailable);
}

#[test]
fn recovery_clears_unavailable() {
    let mut db = memory_db();
    store_outcomes(&mut db, &both_succeed(), timestamp(T1)).unwrap();
    store_outcomes(
        &mut db,
        &[failure(BEA, FeedError::Timeout)],
        minutes_after_t1(15),
    )
    .unwrap();

    store_outcomes(&mut db, &both_succeed(), minutes_after_t1(30)).unwrap();
    let response = load(&db, minutes_after_t1(30));

    assert!(!response.meta.source_unavailable);
    assert_eq!(response.meta.note, None);
}

#[test]
fn received_at_is_the_newest_success() {
    let mut db = memory_db();

    store_outcomes(&mut db, &[success(FED, vec![fed_release()])], timestamp(T1)).unwrap();
    store_outcomes(
        &mut db,
        &[success(BEA, vec![bea_release()])],
        minutes_after_t1(5),
    )
    .unwrap();

    assert_eq!(
        load(&db, minutes_after_t1(5)).meta.received_at,
        minutes_after_t1(5)
    );
}

#[test]
fn status_of_unconfigured_source_is_ignored() {
    let mut db = memory_db();
    store_outcomes(&mut db, &both_succeed(), timestamp(T1)).unwrap();
    db.record_feed_failure("Retired Feed", "request timed out", timestamp(T1))
        .unwrap();

    let response = load(&db, timestamp(T1));

    assert!(!response.meta.source_unavailable);
    assert_eq!(response.meta.note, None);
}

#[test]
fn response_serializes_to_contract_shape() {
    let mut db = memory_db();
    store_outcomes(&mut db, &[success(FED, vec![fed_release()])], timestamp(T1)).unwrap();

    let response = load_news(&db, &[FED], 50, timestamp(T1)).unwrap();

    assert_eq!(
        serde_json::to_value(response).unwrap(),
        json!({
            "meta": {
                "source": "Federal Reserve Board",
                "mode": "delayed",
                "frequency": "15m_delayed",
                "observed_at": FED_PUBLISHED,
                "received_at": T1,
                "stale": false,
                "source_unavailable": false,
                "note": null
            },
            "items": [{
                "url": "https://www.federalreserve.gov/fomc",
                "title": "Federal Reserve Board release",
                "source": "Federal Reserve Board",
                "category": "us_macro",
                "sectors": [],
                "published_at": FED_PUBLISHED,
                "first_seen_at": T1
            }]
        })
    );
}

#[tokio::test]
async fn fetch_feeds_reports_every_feed_in_order() {
    let feeds = [
        RssFeed::new(FED, &refused_https_url(), NewsCategory::UsMacro),
        RssFeed::new(BEA, &refused_https_url(), NewsCategory::UsMacro),
    ];
    let fetcher = HttpFetcher::new("argus-terminal-test", FetchLimits::default()).unwrap();

    let outcomes = fetch_feeds(&fetcher, &feeds).await;

    let sources: Vec<_> = outcomes
        .iter()
        .map(|outcome| outcome.source.as_str())
        .collect();
    assert_eq!(sources, SOURCES);
    assert!(
        outcomes
            .iter()
            .all(|outcome| matches!(outcome.result, Err(FeedError::Network(_))))
    );
}
