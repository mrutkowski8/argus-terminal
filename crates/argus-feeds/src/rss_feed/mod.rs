use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimeParser;
use rss::{Channel, Item};

use crate::link::normalize_url;
use crate::news::{FeedError, FetchedNews, NewsCategory, NewsFeed};

// some feeds print a wrong weekday, the numeric date wins
static DATE_PARSER: DateTimeParser = DateTimeParser::new().relaxed_weekday(true);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssFeed {
    source: String,
    url: String,
    category: NewsCategory,
}

impl RssFeed {
    pub fn new(source: &str, url: &str, category: NewsCategory) -> Self {
        Self {
            source: source.to_string(),
            url: url.to_string(),
            category,
        }
    }

    fn to_news(&self, item: &Item) -> Option<FetchedNews> {
        let url = normalize_url(item.link()?)?;
        let title = collapse_whitespace(item.title()?);
        if title.is_empty() {
            return None;
        }

        Some(FetchedNews {
            url,
            title,
            source: self.source.clone(),
            category: self.category,
            sectors: Vec::new(),
            published_at: parse_pub_date(item.pub_date()?)?,
        })
    }
}

impl NewsFeed for RssFeed {
    fn source(&self) -> &str {
        &self.source
    }

    fn url(&self) -> &str {
        &self.url
    }

    fn parse(&self, body: &[u8]) -> Result<Vec<FetchedNews>, FeedError> {
        let channel =
            Channel::read_from(body).map_err(|error| FeedError::Parse(error.to_string()))?;

        Ok(channel
            .items()
            .iter()
            .filter_map(|item| self.to_news(item))
            .collect())
    }
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_pub_date(raw: &str) -> Option<Timestamp> {
    DATE_PARSER.parse_timestamp(raw.trim()).ok()
}

#[cfg(test)]
mod tests;
