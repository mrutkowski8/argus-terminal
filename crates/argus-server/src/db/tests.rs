use std::path::PathBuf;

use serde_json::json;

use super::*;

const T1: &str = "2026-12-07T14:01:12Z";
const T2: &str = "2026-12-07T15:30:00Z";

fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn fetched(url: &str, title: &str, published_at: &str) -> FetchedNews {
    FetchedNews {
        url: url.to_string(),
        title: title.to_string(),
        source: "Federal Reserve Board".to_string(),
        category: NewsCategory::UsMacro,
        sectors: Vec::new(),
        published_at: timestamp(published_at),
    }
}

fn fomc() -> FetchedNews {
    fetched(
        "https://www.federalreserve.gov/fomc",
        "FOMC statement",
        "2026-12-07T14:00:00Z",
    )
}

fn gdp() -> FetchedNews {
    fetched(
        "https://www.bea.gov/news/2026/gdp",
        "GDP, 3rd Quarter 2026",
        "2026-12-02T13:30:00Z",
    )
}

fn memory_db() -> Database {
    Database::open_in_memory().unwrap()
}

fn first_seen(db: &Database, url: &str) -> Timestamp {
    db.recent_news(100)
        .unwrap()
        .into_iter()
        .find(|item| item.url == url)
        .unwrap()
        .first_seen_at
}

fn scratch_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("argus-db-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder
}

#[test]
fn default_path_is_inside_argus_folder() {
    assert_eq!(DEFAULT_DB_PATH, ".argus/terminal.sqlite3");
}

#[test]
fn stores_news_with_first_seen_at() {
    let mut db = memory_db();

    assert_eq!(db.save_news(&[fomc()], timestamp(T1)).unwrap(), 1);
    assert_eq!(
        db.recent_news(10).unwrap(),
        vec![NewsItem {
            url: "https://www.federalreserve.gov/fomc".to_string(),
            title: "FOMC statement".to_string(),
            source: "Federal Reserve Board".to_string(),
            category: NewsCategory::UsMacro,
            sectors: Vec::new(),
            published_at: timestamp("2026-12-07T14:00:00Z"),
            first_seen_at: timestamp(T1),
        }]
    );
}

#[test]
fn refetch_creates_no_duplicates() {
    let mut db = memory_db();

    assert_eq!(db.save_news(&[fomc(), gdp()], timestamp(T1)).unwrap(), 2);
    assert_eq!(db.save_news(&[fomc(), gdp()], timestamp(T2)).unwrap(), 0);
    assert_eq!(db.recent_news(10).unwrap().len(), 2);
}

#[test]
fn refetch_never_overwrites_first_seen_at() {
    let mut db = memory_db();

    db.save_news(&[fomc()], timestamp(T1)).unwrap();
    db.save_news(&[fomc()], timestamp(T2)).unwrap();

    assert_eq!(
        first_seen(&db, "https://www.federalreserve.gov/fomc"),
        timestamp(T1)
    );
}

#[test]
fn first_stored_version_wins() {
    let mut db = memory_db();
    let mut changed = fomc();
    changed.title = "FOMC statement (corrected)".to_string();
    changed.source = "Another Feed".to_string();

    db.save_news(&[fomc()], timestamp(T1)).unwrap();
    db.save_news(&[changed], timestamp(T2)).unwrap();

    let stored = db.recent_news(10).unwrap();
    assert_eq!(stored[0].title, "FOMC statement");
    assert_eq!(stored[0].source, "Federal Reserve Board");
}

#[test]
fn new_items_get_their_own_first_seen_at() {
    let mut db = memory_db();

    db.save_news(&[fomc()], timestamp(T1)).unwrap();
    assert_eq!(db.save_news(&[fomc(), gdp()], timestamp(T2)).unwrap(), 1);

    assert_eq!(
        first_seen(&db, "https://www.federalreserve.gov/fomc"),
        timestamp(T1)
    );
    assert_eq!(
        first_seen(&db, "https://www.bea.gov/news/2026/gdp"),
        timestamp(T2)
    );
}

#[test]
fn url_variants_share_one_row() {
    let mut db = memory_db();
    let variants = [
        fetched("https://WWW.BEA.GOV/news/2026/gdp#top", "GDP", T1),
        fetched(
            "https://www.bea.gov/news/2026/gdp?utm_source=rss",
            "GDP",
            T1,
        ),
    ];

    assert_eq!(db.save_news(&variants, timestamp(T1)).unwrap(), 1);
    assert_eq!(
        db.recent_news(10).unwrap()[0].url,
        "https://www.bea.gov/news/2026/gdp"
    );
}

#[test]
fn skips_urls_that_are_not_https() {
    let mut db = memory_db();
    let items = [
        fetched("http://www.bea.gov/news/2026/gdp", "Plain http", T1),
        fetched("www.bea.gov/news/2026/gdp", "No scheme", T1),
    ];

    assert_eq!(db.save_news(&items, timestamp(T1)).unwrap(), 0);
    assert!(db.recent_news(10).unwrap().is_empty());
}

#[test]
fn duplicate_inside_one_batch_is_stored_once() {
    let mut db = memory_db();
    let mut from_second_feed = fomc();
    from_second_feed.source = "Another Feed".to_string();

    assert_eq!(
        db.save_news(&[fomc(), from_second_feed], timestamp(T1))
            .unwrap(),
        1
    );
    assert_eq!(
        db.recent_news(10).unwrap()[0].source,
        "Federal Reserve Board"
    );
}

#[test]
fn recent_news_is_newest_first_and_limited() {
    let mut db = memory_db();
    let items = [
        fetched("https://example.gov/old", "Old", "2026-12-01T10:00:00Z"),
        fetched("https://example.gov/new", "New", "2026-12-07T10:00:00Z"),
        fetched("https://example.gov/mid", "Mid", "2026-12-04T10:00:00Z"),
    ];
    db.save_news(&items, timestamp(T1)).unwrap();

    let titles: Vec<_> = db
        .recent_news(2)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, ["New", "Mid"]);
}

#[test]
fn equal_publication_times_keep_a_stable_order() {
    let mut db = memory_db();
    let same_time = "2026-12-07T10:00:00Z";
    db.save_news(
        &[fetched("https://example.gov/b", "B", same_time)],
        timestamp(T1),
    )
    .unwrap();
    db.save_news(
        &[
            fetched("https://example.gov/c", "C", same_time),
            fetched("https://example.gov/a", "A", same_time),
        ],
        timestamp(T2),
    )
    .unwrap();

    let titles: Vec<_> = db
        .recent_news(10)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, ["A", "C", "B"]);
}

#[test]
fn sectors_round_trip() {
    let mut db = memory_db();
    let mut tagged = fomc();
    tagged.sectors = vec!["XLK".to_string(), "XLF".to_string()];

    db.save_news(&[tagged], timestamp(T1)).unwrap();

    assert_eq!(db.recent_news(10).unwrap()[0].sectors, ["XLK", "XLF"]);
}

#[test]
fn times_are_stored_as_whole_second_utc_text() {
    let mut db = memory_db();

    db.save_news(&[fomc()], timestamp("2026-12-07T15:01:12.987654+01:00"))
        .unwrap();

    let stored: (String, String) = db
        .conn
        .query_row("SELECT published_at, first_seen_at FROM news", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!(
        stored,
        (
            "2026-12-07T14:00:00Z".to_string(),
            "2026-12-07T14:01:12Z".to_string()
        )
    );
}

#[test]
fn unknown_category_in_database_is_an_error() {
    let mut db = memory_db();
    db.save_news(&[fomc()], timestamp(T1)).unwrap();
    db.conn
        .execute("UPDATE news SET category = 'crypto'", [])
        .unwrap();

    assert!(matches!(
        db.recent_news(10),
        Err(DbError::Sqlite(rusqlite::Error::FromSqlConversionFailure(
            3,
            _,
            _
        )))
    ));
}

#[test]
fn file_database_creates_folders_and_survives_reopen() {
    let folder = scratch_folder("reopen");
    let path = folder.join(".argus").join("terminal.sqlite3");

    let mut db = Database::open(&path).unwrap();
    db.save_news(&[fomc()], timestamp(T1)).unwrap();
    drop(db);

    let mut reopened = Database::open(&path).unwrap();
    assert_eq!(reopened.save_news(&[fomc()], timestamp(T2)).unwrap(), 0);
    assert_eq!(
        first_seen(&reopened, "https://www.federalreserve.gov/fomc"),
        timestamp(T1)
    );

    drop(reopened);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn folder_blocked_by_a_file_is_an_io_error() {
    let folder = scratch_folder("blocked");
    fs::create_dir_all(&folder).unwrap();
    let blocker = folder.join(".argus");
    fs::write(&blocker, b"not a folder").unwrap();

    let result = Database::open(&blocker.join("terminal.sqlite3"));

    assert!(matches!(result, Err(DbError::Io(_))));
    assert!(
        result
            .err()
            .unwrap()
            .to_string()
            .starts_with("could not create database folder: ")
    );
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn item_serializes_to_contract_shape() {
    let item = NewsItem {
        url: "https://www.federalreserve.gov/fomc".to_string(),
        title: "FOMC statement".to_string(),
        source: "Federal Reserve Board".to_string(),
        category: NewsCategory::UsMacro,
        sectors: vec!["XLK".to_string()],
        published_at: timestamp("2026-12-07T14:00:00Z"),
        first_seen_at: timestamp(T1),
    };

    assert_eq!(
        serde_json::to_value(item).unwrap(),
        json!({
            "url": "https://www.federalreserve.gov/fomc",
            "title": "FOMC statement",
            "source": "Federal Reserve Board",
            "category": "us_macro",
            "sectors": ["XLK"],
            "published_at": "2026-12-07T14:00:00Z",
            "first_seen_at": "2026-12-07T14:01:12Z"
        })
    );
}

const FED: &str = "Federal Reserve Board";
const BEA: &str = "U.S. Bureau of Economic Analysis";
const FORBIDDEN: &str = "server answered with http status 403";

fn status_of(db: &Database, source: &str) -> FeedStatus {
    db.feed_statuses()
        .unwrap()
        .into_iter()
        .find(|status| status.source == source)
        .unwrap()
}

#[test]
fn feeds_without_attempts_have_no_status() {
    assert!(memory_db().feed_statuses().unwrap().is_empty());
}

#[test]
fn success_records_attempt_and_success_time() {
    let db = memory_db();

    db.record_feed_success(FED, timestamp(T1)).unwrap();

    assert_eq!(
        db.feed_statuses().unwrap(),
        vec![FeedStatus {
            source: FED.to_string(),
            last_attempt_at: timestamp(T1),
            last_success_at: Some(timestamp(T1)),
            last_error: None,
        }]
    );
}

#[test]
fn failure_keeps_the_last_success() {
    let db = memory_db();

    db.record_feed_success(FED, timestamp(T1)).unwrap();
    db.record_feed_failure(FED, FORBIDDEN, timestamp(T2))
        .unwrap();

    assert_eq!(
        status_of(&db, FED),
        FeedStatus {
            source: FED.to_string(),
            last_attempt_at: timestamp(T2),
            last_success_at: Some(timestamp(T1)),
            last_error: Some(FORBIDDEN.to_string()),
        }
    );
}

#[test]
fn failure_before_any_success_has_no_success_time() {
    let db = memory_db();

    db.record_feed_failure(BEA, FORBIDDEN, timestamp(T1))
        .unwrap();

    let status = status_of(&db, BEA);
    assert_eq!(status.last_success_at, None);
    assert_eq!(status.last_error.as_deref(), Some(FORBIDDEN));
}

#[test]
fn success_after_failure_clears_the_error() {
    let db = memory_db();

    db.record_feed_failure(FED, FORBIDDEN, timestamp(T1))
        .unwrap();
    db.record_feed_success(FED, timestamp(T2)).unwrap();

    let status = status_of(&db, FED);
    assert_eq!(status.last_success_at, Some(timestamp(T2)));
    assert_eq!(status.last_error, None);
}

#[test]
fn statuses_are_kept_per_source_in_name_order() {
    let db = memory_db();

    db.record_feed_success(BEA, timestamp(T1)).unwrap();
    db.record_feed_failure(FED, FORBIDDEN, timestamp(T1))
        .unwrap();

    let sources: Vec<_> = db
        .feed_statuses()
        .unwrap()
        .into_iter()
        .map(|status| status.source)
        .collect();
    assert_eq!(sources, [FED, BEA]);
}

#[test]
fn feed_status_survives_reopen() {
    let folder = scratch_folder("status");
    let path = folder.join("terminal.sqlite3");

    let db = Database::open(&path).unwrap();
    db.record_feed_success(FED, timestamp(T1)).unwrap();
    db.record_feed_failure(FED, FORBIDDEN, timestamp(T2))
        .unwrap();
    drop(db);

    let reopened = Database::open(&path).unwrap();
    assert_eq!(
        status_of(&reopened, FED).last_success_at,
        Some(timestamp(T1))
    );

    drop(reopened);
    fs::remove_dir_all(&folder).unwrap();
}
