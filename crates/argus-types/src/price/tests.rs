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
