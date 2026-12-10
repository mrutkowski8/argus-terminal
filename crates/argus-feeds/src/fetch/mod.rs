use std::time::Duration;

use reqwest::Client;
use reqwest::redirect::Policy;

use crate::news::{FeedError, FetchedNews, NewsFeed};
use crate::sectors::{SectorFeed, SectorQuery, SymbolHistory};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchLimits {
    pub timeout: Duration,
    pub connect_timeout: Duration,
    pub max_body_bytes: usize,
    pub max_redirects: usize,
}

impl Default for FetchLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            connect_timeout: Duration::from_secs(5),
            max_body_bytes: 2 * 1024 * 1024,
            max_redirects: 3,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpFetcher {
    client: Client,
    max_body_bytes: usize,
}

impl HttpFetcher {
    pub fn new(user_agent: &str, limits: FetchLimits) -> Result<Self, FeedError> {
        Self::build(user_agent, limits, true)
    }

    fn build(user_agent: &str, limits: FetchLimits, https_only: bool) -> Result<Self, FeedError> {
        let client = Client::builder()
            .user_agent(user_agent)
            .timeout(limits.timeout)
            .connect_timeout(limits.connect_timeout)
            .redirect(Policy::limited(limits.max_redirects))
            .https_only(https_only)
            .build()
            .map_err(to_feed_error)?;

        Ok(Self {
            client,
            max_body_bytes: limits.max_body_bytes,
        })
    }

    pub async fn fetch(&self, url: &str) -> Result<Vec<u8>, FeedError> {
        let too_large = FeedError::TooLarge {
            limit_bytes: self.max_body_bytes,
        };
        let mut response = self.client.get(url).send().await.map_err(to_feed_error)?;

        let status = response.status();
        if !status.is_success() {
            return Err(FeedError::Status(status.as_u16()));
        }
        if response
            .content_length()
            .is_some_and(|length| length > self.max_body_bytes as u64)
        {
            return Err(too_large);
        }

        // content-length can be missing or wrong, so the cap is enforced while reading
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(to_feed_error)? {
            if body.len() + chunk.len() > self.max_body_bytes {
                return Err(too_large);
            }
            body.extend_from_slice(&chunk);
        }

        Ok(body)
    }

    pub async fn fetch_news(&self, feed: &dyn NewsFeed) -> Result<Vec<FetchedNews>, FeedError> {
        let body = self.fetch(feed.url()).await?;
        feed.parse(&body)
    }

    pub async fn fetch_histories(
        &self,
        feed: &dyn SectorFeed,
        query: &SectorQuery<'_>,
    ) -> Vec<SymbolHistory> {
        let mut bodies = Vec::new();
        // one file at a time is gentle on the source, refreshes run in the background
        for url in feed.urls(query) {
            bodies.push(self.fetch(&url).await);
        }
        feed.parse(query, bodies)
    }
}

fn to_feed_error(error: reqwest::Error) -> FeedError {
    if error.is_timeout() {
        FeedError::Timeout
    } else {
        FeedError::Network(error.to_string())
    }
}

#[cfg(test)]
mod tests;
