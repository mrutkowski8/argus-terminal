use super::*;
use serde_json::json;

fn sample_meta() -> DataMeta {
    DataMeta {
        source: "Federal Reserve Board".to_string(),
        mode: DataMode::Delayed,
        frequency: Frequency::Delayed15m,
        observed_at: Some("2026-12-07T14:30:00Z".parse().unwrap()),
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
fn observed_at_is_null_when_nothing_was_observed() {
    let meta = DataMeta {
        observed_at: None,
        source_unavailable: true,
        ..sample_meta()
    };

    let value = serde_json::to_value(&meta).unwrap();

    assert_eq!(value["observed_at"], json!(null));
    assert_eq!(serde_json::from_value::<DataMeta>(value).unwrap(), meta);
}

#[test]
fn rejects_unknown_mode() {
    let text = serde_json::to_string(&sample_meta())
        .unwrap()
        .replace("\"delayed\"", "\"realtime-ish\"");

    assert!(serde_json::from_str::<DataMeta>(&text).is_err());
}
