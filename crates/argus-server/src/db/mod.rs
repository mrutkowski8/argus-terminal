use std::error::Error;
use std::path::Path;
use std::{fmt, fs, io};

use argus_feeds::{FetchedNews, NewsCategory, normalize_url};
use jiff::Timestamp;
use rusqlite::types::Type;
use rusqlite::{Connection, Row, params};
use serde::Serialize;

pub const DEFAULT_DB_PATH: &str = ".argus/terminal.sqlite3";

// fixed width utc text, so sorting the text sorts the time
const TIMESTAMP_FORMAT: &str = "%Y-%m-%dT%H:%M:%SZ";

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS news (
        url TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        source TEXT NOT NULL,
        category TEXT NOT NULL,
        sectors TEXT NOT NULL,
        published_at TEXT NOT NULL,
        first_seen_at TEXT NOT NULL
    ) STRICT;
    CREATE INDEX IF NOT EXISTS news_by_published_at ON news (published_at DESC);
    CREATE TABLE IF NOT EXISTS feed_status (
        source TEXT PRIMARY KEY,
        last_attempt_at TEXT NOT NULL,
        last_success_at TEXT,
        last_error TEXT
    ) STRICT;
";

const INSERT_NEWS: &str = "
    INSERT INTO news (url, title, source, category, sectors, published_at, first_seen_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
    ON CONFLICT (url) DO NOTHING
";

const SELECT_RECENT_NEWS: &str = "
    SELECT url, title, source, category, sectors, published_at, first_seen_at
    FROM news
    ORDER BY published_at DESC, first_seen_at DESC, url
    LIMIT ?1
";

const RECORD_FEED_SUCCESS: &str = "
    INSERT INTO feed_status (source, last_attempt_at, last_success_at, last_error)
    VALUES (?1, ?2, ?2, NULL)
    ON CONFLICT (source) DO UPDATE SET
        last_attempt_at = excluded.last_attempt_at,
        last_success_at = excluded.last_success_at,
        last_error = NULL
";

const RECORD_FEED_FAILURE: &str = "
    INSERT INTO feed_status (source, last_attempt_at, last_success_at, last_error)
    VALUES (?1, ?2, NULL, ?3)
    ON CONFLICT (source) DO UPDATE SET
        last_attempt_at = excluded.last_attempt_at,
        last_error = excluded.last_error
";

const SELECT_FEED_STATUSES: &str = "
    SELECT source, last_attempt_at, last_success_at, last_error
    FROM feed_status
    ORDER BY source
";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NewsItem {
    pub url: String,
    pub title: String,
    pub source: String,
    pub category: NewsCategory,
    pub sectors: Vec<String>,
    pub published_at: Timestamp,
    pub first_seen_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedStatus {
    pub source: String,
    pub last_attempt_at: Timestamp,
    pub last_success_at: Option<Timestamp>,
    pub last_error: Option<String>,
}

#[derive(Debug)]
pub enum DbError {
    Io(io::Error),
    Sqlite(rusqlite::Error),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "could not create database folder: {error}"),
            Self::Sqlite(error) => write!(f, "database error: {error}"),
        }
    }
}

impl Error for DbError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Sqlite(error) => Some(error),
        }
    }
}

impl From<io::Error> for DbError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(folder) = path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            fs::create_dir_all(folder)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, DbError> {
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn save_news(&mut self, items: &[FetchedNews], now: Timestamp) -> Result<usize, DbError> {
        let first_seen_at = timestamp_text(now);
        let transaction = self.conn.transaction()?;
        let mut stored = 0;
        {
            let mut insert = transaction.prepare_cached(INSERT_NEWS)?;
            for item in items {
                let Some(url) = normalize_url(&item.url) else {
                    continue;
                };
                stored += insert.execute(params![
                    url,
                    item.title,
                    item.source,
                    item.category.as_str(),
                    sectors_json(&item.sectors)?,
                    timestamp_text(item.published_at),
                    first_seen_at,
                ])?;
            }
        }
        transaction.commit()?;
        Ok(stored)
    }

    pub fn recent_news(&self, limit: u32) -> Result<Vec<NewsItem>, DbError> {
        let mut select = self.conn.prepare_cached(SELECT_RECENT_NEWS)?;
        let rows = select.query_map([limit], news_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn record_feed_success(&self, source: &str, now: Timestamp) -> Result<(), DbError> {
        self.conn
            .prepare_cached(RECORD_FEED_SUCCESS)?
            .execute(params![source, timestamp_text(now)])?;
        Ok(())
    }

    pub fn record_feed_failure(
        &self,
        source: &str,
        error: &str,
        now: Timestamp,
    ) -> Result<(), DbError> {
        self.conn
            .prepare_cached(RECORD_FEED_FAILURE)?
            .execute(params![source, timestamp_text(now), error])?;
        Ok(())
    }

    pub fn feed_statuses(&self) -> Result<Vec<FeedStatus>, DbError> {
        let mut select = self.conn.prepare_cached(SELECT_FEED_STATUSES)?;
        let rows = select.query_map([], feed_status_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn feed_status_from_row(row: &Row) -> rusqlite::Result<FeedStatus> {
    Ok(FeedStatus {
        source: row.get(0)?,
        last_attempt_at: timestamp_column(row, 1)?,
        last_success_at: optional_timestamp_column(row, 2)?,
        last_error: row.get(3)?,
    })
}

fn news_from_row(row: &Row) -> rusqlite::Result<NewsItem> {
    let category: String = row.get(3)?;
    let sectors: String = row.get(4)?;

    Ok(NewsItem {
        url: row.get(0)?,
        title: row.get(1)?,
        source: row.get(2)?,
        category: NewsCategory::parse(&category)
            .ok_or_else(|| bad_column(3, format!("unknown news category {category}")))?,
        sectors: serde_json::from_str(&sectors).map_err(|error| bad_column(4, error))?,
        published_at: timestamp_column(row, 5)?,
        first_seen_at: timestamp_column(row, 6)?,
    })
}

fn timestamp_text(timestamp: Timestamp) -> String {
    timestamp.strftime(TIMESTAMP_FORMAT).to_string()
}

fn timestamp_column(row: &Row, index: usize) -> rusqlite::Result<Timestamp> {
    parse_timestamp(index, &row.get::<_, String>(index)?)
}

fn optional_timestamp_column(row: &Row, index: usize) -> rusqlite::Result<Option<Timestamp>> {
    let text: Option<String> = row.get(index)?;
    text.map(|text| parse_timestamp(index, &text)).transpose()
}

fn parse_timestamp(index: usize, text: &str) -> rusqlite::Result<Timestamp> {
    text.parse().map_err(|error| bad_column(index, error))
}

fn sectors_json(sectors: &[String]) -> rusqlite::Result<String> {
    serde_json::to_string(sectors)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

fn bad_column(index: usize, reason: impl Into<Box<dyn Error + Send + Sync>>) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, reason.into())
}

#[cfg(test)]
mod tests;
