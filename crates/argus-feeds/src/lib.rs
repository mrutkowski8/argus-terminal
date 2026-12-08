mod link;
mod news;
mod rss_feed;

pub use link::normalize_url;
pub use news::{FeedError, FetchedNews, NewsCategory, NewsFeed};
pub use rss_feed::RssFeed;
