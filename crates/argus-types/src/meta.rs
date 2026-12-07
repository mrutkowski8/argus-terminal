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
    pub observed_at: Timestamp,
    pub received_at: Timestamp,
    pub stale: bool,
    pub source_unavailable: bool,
    pub note: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_meta() -> DataMeta {
        DataMeta {
            source: "Federal Reserve Board".to_string(),
            mode: DataMode::Delayed,
            frequency: Frequency::Delayed15m,
            observed_at: "2026-12-07T14:30:00Z".parse().unwrap(),
            received_at: "2026-12-07T14:30:02Z".parse().unwrap(),
            stale: false,
            source_unavailable: false,
            note: None,
        }
    }

    #[test]
    fn serializes_to_contract_shape() {
        let expected = json!({
            "source": "Federal Reserve Board",
            "mode": "delayed",
            "frequency": "15m_delayed",
            "observed_at": "2026-12-07T14:30:00Z",
            "received_at": "2026-12-07T14:30:02Z",
            "stale": false,
            "source_unavailable": false,
            "note": null
        });

        assert_eq!(serde_json::to_value(sample_meta()).unwrap(), expected);
    }

    #[test]
    fn round_trips_through_json() {
        let meta = sample_meta();
        let text = serde_json::to_string(&meta).unwrap();

        assert_eq!(serde_json::from_str::<DataMeta>(&text).unwrap(), meta);
    }

    #[test]
    fn rejects_unknown_mode() {
        let text = serde_json::to_string(&sample_meta())
            .unwrap()
            .replace("\"delayed\"", "\"realtime-ish\"");

        assert!(serde_json::from_str::<DataMeta>(&text).is_err());
    }
}
