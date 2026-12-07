mod link;
mod news;

pub use link::normalize_url;
pub use news::{FeedError, FetchedNews, NewsCategory, NewsFeed};
