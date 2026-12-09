use std::fmt;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsCategory {
    UsMacro,
    Sector,
    Global,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FetchedNews {
    pub url: String,
    pub title: String,
    pub source: String,
    pub category: NewsCategory,
    pub sectors: Vec<String>,
    pub published_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedError {
    Network(String),
    Timeout,
    Status(u16),
    TooLarge { limit_bytes: usize },
    Parse(String),
}

impl fmt::Display for FeedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(reason) => write!(f, "network error: {reason}"),
            Self::Timeout => write!(f, "request timed out"),
            Self::Status(code) => write!(f, "server answered with http status {code}"),
            Self::TooLarge { limit_bytes } => {
                write!(f, "response is larger than {limit_bytes} bytes")
            }
            Self::Parse(reason) => write!(f, "feed could not be parsed: {reason}"),
        }
    }
}

impl std::error::Error for FeedError {}

pub trait NewsFeed: Send + Sync {
    fn source(&self) -> &str;
    fn url(&self) -> &str;
    fn parse(&self, body: &[u8]) -> Result<Vec<FetchedNews>, FeedError>;
}

#[cfg(test)]
mod tests;
