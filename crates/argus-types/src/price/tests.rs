use super::*;

#[test]
fn stores_six_decimals_exactly() {
    let price = ScaledPrice::from_f64(245.67).unwrap();

    assert_eq!(price.raw(), 245_670_000);
    assert_eq!(price.to_f64(), 245.67);
}

#[test]
fn float_noise_collapses_to_same_price() {
    assert_eq!(ScaledPrice::from_f64(0.1 + 0.2), ScaledPrice::from_f64(0.3));
}

#[test]
fn orders_like_numbers() {
    let lower = ScaledPrice::from_f64(-37.63).unwrap();
    let higher = ScaledPrice::from_f64(6050.25).unwrap();

    assert!(lower < higher);
}

#[test]
fn rejects_non_finite_and_out_of_range() {
    assert_eq!(ScaledPrice::from_f64(f64::NAN), None);
    assert_eq!(ScaledPrice::from_f64(f64::INFINITY), None);
    assert_eq!(ScaledPrice::from_f64(1e20), None);
}

#[test]
fn parses_decimal_text_exactly() {
    let parsed = [
        "724.538531",
        " 0.859222 ",
        "108.0408",
        "5",
        ".5",
        "5.",
        "-37.63",
        "+1.5",
    ]
    .map(|text| ScaledPrice::parse(text).map(ScaledPrice::raw));

    assert_eq!(
        parsed,
        [
            Some(724_538_531),
            Some(859_222),
            Some(108_040_800),
            Some(5_000_000),
            Some(500_000),
            Some(5_000_000),
            Some(-37_630_000),
            Some(1_500_000),
        ]
    );
}

#[test]
fn parse_agrees_with_from_f64() {
    assert_eq!(ScaledPrice::parse("245.67"), ScaledPrice::from_f64(245.67));
}

#[test]
fn digits_past_six_decimals_round_half_away_from_zero() {
    let parsed = ["0.0000005", "0.00000049", "-0.0000005", "0.9999995"]
        .map(|text| ScaledPrice::parse(text).map(ScaledPrice::raw));

    assert_eq!(parsed, [Some(1), Some(0), Some(-1), Some(1_000_000)]);
}

#[test]
fn rejects_text_that_is_not_a_plain_decimal() {
    for text in [
        "", " ", "-", ".", "1e9", "1,5", "12a", "--5", "N/A", "1.2.3", "- 5",
    ] {
        assert_eq!(ScaledPrice::parse(text), None, "{text:?}");
    }
}

#[test]
fn parse_rejects_out_of_range() {
    assert!(ScaledPrice::parse("9223372036854").is_some());
    assert_eq!(ScaledPrice::parse("10000000000000"), None);
    assert_eq!(ScaledPrice::parse("99999999999999999999"), None);
}
