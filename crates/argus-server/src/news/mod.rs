use argus_feeds::{FeedError, FetchedNews, HttpFetcher, NewsFeed};
use argus_types::{DataMeta, DataMode, Frequency};
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;

use crate::db::{Database, DbError, FeedStatus, NewsItem};

const STALE_AFTER: SignedDuration = SignedDuration::from_mins(30);

#[derive(Debug, Clone, PartialEq)]
pub struct FeedOutcome {
    pub source: String,
    pub result: Result<Vec<FetchedNews>, FeedError>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NewsResponse {
    pub meta: DataMeta,
    pub items: Vec<NewsItem>,
}

pub async fn fetch_feeds<F: NewsFeed>(fetcher: &HttpFetcher, feeds: &[F]) -> Vec<FeedOutcome> {
    let mut outcomes = Vec::with_capacity(feeds.len());
    for feed in feeds {
        outcomes.push(FeedOutcome {
            source: feed.source().to_string(),
            result: fetcher.fetch_news(feed).await,
        });
    }
    outcomes
}

pub fn store_outcomes(
    db: &mut Database,
    outcomes: &[FeedOutcome],
    now: Timestamp,
) -> Result<usize, DbError> {
    let mut stored = 0;
    for outcome in outcomes {
        match &outcome.result {
            Ok(items) => {
                stored += db.save_news(items, now)?;
                db.record_feed_success(&outcome.source, now)?;
            }
            Err(error) => db.record_feed_failure(&outcome.source, &error.to_string(), now)?,
        }
    }
    Ok(stored)
}

pub fn load_news(
    db: &Database,
    sources: &[&str],
    limit: u32,
    now: Timestamp,
) -> Result<NewsResponse, DbError> {
    let items = db.recent_news(limit)?;
    let statuses = db.feed_statuses()?;
    let newest = items.first().map(|item| item.published_at);

    Ok(NewsResponse {
        meta: news_meta(sources, &statuses, newest, now),
        items,
    })
}

fn news_meta(
    sources: &[&str],
    statuses: &[FeedStatus],
    newest: Option<Timestamp>,
    now: Timestamp,
) -> DataMeta {
    let configured: Vec<Option<&FeedStatus>> = sources
        .iter()
        .map(|source| statuses.iter().find(|status| status.source == *source))
        .collect();
    let last_successes: Vec<Option<Timestamp>> = configured
        .iter()
        .map(|status| status.and_then(|status| status.last_success_at))
        .collect();
    let failures: Vec<String> = configured
        .iter()
        .flatten()
        .filter_map(|status| {
            let error = status.last_error.as_ref()?;
            Some(format!("{} ({error})", status.source))
        })
        .collect();

    DataMeta {
        source: sources.join(", "),
        mode: DataMode::Delayed,
        frequency: Frequency::Delayed15m,
        observed_at: newest,
        received_at: last_successes
            .iter()
            .flatten()
            .max()
            .copied()
            .unwrap_or(now),
        stale: last_successes
            .iter()
            .any(|last_success| is_stale(*last_success, now)),
        source_unavailable: !failures.is_empty(),
        note: news_note(newest.is_none(), &failures),
    }
}

fn is_stale(last_success: Option<Timestamp>, now: Timestamp) -> bool {
    last_success.is_none_or(|at| now.duration_since(at) > STALE_AFTER)
}

fn news_note(no_news: bool, failures: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    if no_news {
        parts.push("no cached news yet".to_string());
    }
    if !failures.is_empty() {
        parts.push(format!("source unavailable: {}", failures.join("; ")));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

#[cfg(test)]
mod tests;
