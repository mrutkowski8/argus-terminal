use argus_types::PriceHistory;

use crate::news::FeedError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectorQuery<'a> {
    pub symbols: &'a [&'a str],
    pub sessions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolHistory {
    pub symbol: String,
    pub history: Result<PriceHistory, FeedError>,
}

// adapters return raw prices and corporate actions, argus-core adjusts every source the same way
pub trait SectorFeed: Send + Sync {
    fn source(&self) -> &str;
    fn urls(&self, query: &SectorQuery<'_>) -> Vec<String>;
    // bodies arrive in the order of urls, failed downloads included
    fn parse(
        &self,
        query: &SectorQuery<'_>,
        bodies: Vec<Result<Vec<u8>, FeedError>>,
    ) -> Vec<SymbolHistory>;
}
