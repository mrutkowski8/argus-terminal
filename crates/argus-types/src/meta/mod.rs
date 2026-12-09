use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataMode {
    Live,
    Delayed,
    Eod,
    Weekly,
    Monthly,
    Mock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Realtime,
    #[serde(rename = "15m_delayed")]
    Delayed15m,
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataMeta {
    pub source: String,
    pub mode: DataMode,
    pub frequency: Frequency,
    pub observed_at: Option<Timestamp>,
    pub received_at: Timestamp,
    pub stale: bool,
    pub source_unavailable: bool,
    pub note: Option<String>,
}

#[cfg(test)]
mod tests;
