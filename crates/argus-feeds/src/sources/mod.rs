use crate::news::NewsCategory;
use crate::rss_feed::RssFeed;

pub const CONTACT_EMAIL_ENV: &str = "ARGUS_CONTACT_EMAIL";

const PRODUCT: &str = concat!("argus-terminal/", env!("CARGO_PKG_VERSION"));
const MAX_EMAIL_LENGTH: usize = 254;

const FED_SOURCE: &str = "Federal Reserve Board";
const FED_URL: &str = "https://www.federalreserve.gov/feeds/press_all.xml";
const BEA_SOURCE: &str = "U.S. Bureau of Economic Analysis";
const BEA_URL: &str = "https://apps.bea.gov/rss/rss.xml";
const SEC_SOURCE: &str = "U.S. Securities and Exchange Commission";
const SEC_URL: &str = "https://www.sec.gov/news/pressreleases.rss";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactEmail(String);

impl ContactEmail {
    // ends up inside the user-agent header, so only plain ascii without spaces or parentheses
    pub fn parse(raw: &str) -> Option<Self> {
        let email = raw.trim();
        let (local, domain) = email.split_once('@')?;
        let valid = !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.contains('@')
            && email.len() <= MAX_EMAIL_LENGTH
            && email
                .chars()
                .all(|c| c.is_ascii_graphic() && c != '(' && c != ')');

        valid.then(|| Self(email.to_string()))
    }

    pub fn from_env() -> Option<Self> {
        Self::parse(&std::env::var(CONTACT_EMAIL_ENV).ok()?)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub fn user_agent(contact: Option<&ContactEmail>) -> String {
    match contact {
        Some(email) => format!("{PRODUCT} ({})", email.as_str()),
        None => PRODUCT.to_string(),
    }
}

pub fn official_feeds(contact: Option<&ContactEmail>) -> Vec<RssFeed> {
    let mut feeds = vec![
        RssFeed::new(FED_SOURCE, FED_URL, NewsCategory::UsMacro),
        RssFeed::new(BEA_SOURCE, BEA_URL, NewsCategory::UsMacro),
    ];
    if contact.is_some() {
        feeds.push(RssFeed::new(SEC_SOURCE, SEC_URL, NewsCategory::UsMacro));
    }
    feeds
}

#[cfg(test)]
mod tests;
