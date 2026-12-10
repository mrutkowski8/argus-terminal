mod fetch;
mod link;
mod news;
mod rss_feed;
mod sources;
pub mod xlsx;

pub use fetch::{FetchLimits, HttpFetcher};
pub use link::normalize_url;
pub use news::{FeedError, FetchedNews, NewsCategory, NewsFeed};
pub use rss_feed::RssFeed;
pub use sources::{CONTACT_EMAIL_ENV, ContactEmail, official_feeds, user_agent};
