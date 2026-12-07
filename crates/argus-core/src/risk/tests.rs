use super::*;

fn contract_input() -> RiskInput {
    serde_json::from_value(serde_json::json!({
        "instrument": "US500_CFD",
        "account_currency": "USD",
        "account_balance": 10000.0,
        "risk_pct": 0.5,
        "entry_price": 6050.0,
        "direction": "long",
        "stop_mode": "atr_multiple",
        "manual_stop_price": null,
        "atr_value": 42.0,
        "stop_multiplier": 0.5,
        "implied_annual_vol_pct": null,
        "point_value_per_unit": 1.0,
        "min_lot": 0.01,
        "lot_step": 0.01,
        "estimated_slippage_points": 0.5,
        "commission_per_unit": 0.0
    }))
    .unwrap()
}

fn assert_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[test]
fn parses_contract_example() {
    let input = contract_input();

    assert_eq!(input.instrument, Instrument::Us500Cfd);
    assert_eq!(input.direction, Direction::Long);
    assert_eq!(input.stop_mode, StopMode::AtrMultiple);
}

#[test]
fn parses_every_instrument_name() {
    let names = [
        "US500_CFD",
        "NAS100_CFD",
        "ES",
        "MES",
        "NQ",
        "MNQ",
        "FX_CUSTOM",
    ];

    for name in names {
        assert!(
            serde_json::from_value::<Instrument>(name.into()).is_ok(),
            "{name}"
        );
    }
}

#[test]
fn atr_stop_sits_below_long_and_above_short() {
    let mut input = contract_input();
    let long = compute_stop(&input).unwrap();

    input.direction = Direction::Short;
    let short = compute_stop(&input).unwrap();

    assert_close(long.stop_distance_points, 21.0);
    assert_close(long.stop_price, 6029.0);
    assert_close(short.stop_price, 6071.0);
}

#[test]
fn implied_vol_stop_uses_one_day_sigma_in_percent() {
    let mut input = contract_input();
    input.stop_mode = StopMode::ImpliedVol1d;
    input.implied_annual_vol_pct = Some(16.0);
    input.stop_multiplier = None;

    let sigma = 6050.0 * 0.16 / 252.0_f64.sqrt();
    let stop = compute_stop(&input).unwrap();

    assert_close(stop.stop_distance_points, sigma);
    assert_close(stop.stop_price, 6050.0 - sigma);
}

#[test]
fn manual_stop_must_be_on_the_losing_side() {
    let mut input = contract_input();
    input.stop_mode = StopMode::ManualPrice;

    input.manual_stop_price = Some(6020.0);
    assert_close(compute_stop(&input).unwrap().stop_distance_points, 30.0);

    for wrong in [6050.0, 6080.0] {
        input.manual_stop_price = Some(wrong);
        assert_eq!(compute_stop(&input), Err(RiskError::StopOnWrongSide));
    }

    input.direction = Direction::Short;
    input.manual_stop_price = Some(6020.0);
    assert_eq!(compute_stop(&input), Err(RiskError::StopOnWrongSide));
}

#[test]
fn mode_specific_fields_are_required_and_positive() {
    let mut input = contract_input();

    input.atr_value = None;
    assert_eq!(
        compute_stop(&input),
        Err(RiskError::MissingField("atr_value"))
    );

    input.atr_value = Some(-3.0);
    assert_eq!(
        compute_stop(&input),
        Err(RiskError::NotPositive("atr_value"))
    );

    input.atr_value = Some(42.0);
    input.entry_price = f64::NAN;
    assert_eq!(
        compute_stop(&input),
        Err(RiskError::NotPositive("entry_price"))
    );
}

#[test]
fn long_stop_cannot_reach_zero() {
    let mut input = contract_input();
    input.atr_value = Some(20000.0);

    assert_eq!(compute_stop(&input), Err(RiskError::StopBelowZero));
}

#[test]
fn errors_expose_code_and_message() {
    let error = RiskError::MissingField("atr_value");

    assert_eq!(error.code(), "missing_field");
    assert_eq!(
        error.to_string(),
        "atr_value is required for this stop mode"
    );
}

fn es_input(balance: f64, risk_pct: f64) -> RiskInput {
    let mut input = contract_input();
    input.instrument = Instrument::Es;
    input.account_balance = balance;
    input.risk_pct = risk_pct;
    input.stop_mode = StopMode::ManualPrice;
    input.manual_stop_price = Some(6048.0);
    input.point_value_per_unit = 50.0;
    input.min_lot = 1.0;
    input.lot_step = 1.0;
    input.estimated_slippage_points = 0.25;
    input.commission_per_unit = 4.5;
    input
}

#[test]
fn sizes_contract_example_down_to_lot_step() {
    let output = calculate(&contract_input()).unwrap();

    assert_close(output.risk_budget, 50.0);
    assert_close(output.effective_risk_distance_points, 21.5);
    assert_eq!(output.recommended_units, 2.32);
    assert_close(output.actual_risk, 2.32 * 21.5);
    assert!(output.warnings.is_empty());
}

#[test]
fn commission_is_part_of_the_budget() {
    let output = calculate(&es_input(15000.0, 1.5)).unwrap();

    assert_close(output.risk_budget, 225.0);
    assert_eq!(output.recommended_units, 1.0);
    assert_close(output.actual_risk, 2.25 * 50.0 + 4.5);
    assert!(output.actual_risk <= output.risk_budget);
}

#[test]
fn floors_to_step_without_float_noise() {
    assert_eq!(floor_to_step(0.29, 0.01), 0.29);
    assert_eq!(floor_to_step(0.299, 0.01), 0.29);
    assert_eq!(floor_to_step(0.3, 0.1), 0.3);
    assert_eq!(floor_to_step(2.999, 1.0), 2.0);
}

#[test]
fn never_rounds_up_to_min_lot() {
    let output = calculate(&es_input(10000.0, 1.0)).unwrap();

    assert_eq!(output.recommended_units, 0.0);
    assert_eq!(output.actual_risk, 0.0);
    assert_eq!(output.warnings[0].code, "below_min_lot");
    assert_eq!(
        output.warnings[0].message,
        "minimum lot 1 would risk 117.00 USD, above the 100.00 USD budget"
    );
}

#[test]
fn warns_when_risk_is_above_two_percent() {
    let output = calculate(&es_input(10000.0, 2.5)).unwrap();
    let codes: Vec<&str> = output.warnings.iter().map(|w| w.code).collect();

    assert_eq!(output.recommended_units, 2.0);
    assert_eq!(codes, ["risk_above_limit"]);
}

#[test]
fn rejects_invalid_account_and_cost_inputs() {
    let mut input = contract_input();
    input.commission_per_unit = -1.0;
    assert_eq!(
        calculate(&input),
        Err(RiskError::Negative("commission_per_unit"))
    );

    input.commission_per_unit = 0.0;
    input.account_balance = 0.0;
    assert_eq!(
        calculate(&input),
        Err(RiskError::NotPositive("account_balance"))
    );
}

#[test]
fn output_uses_account_currency_field_names() {
    let json = serde_json::to_value(calculate(&contract_input()).unwrap()).unwrap();

    assert_eq!(json["account_currency"], "USD");
    assert!(json.get("risk_budget").is_some());
    assert!(json.get("actual_risk").is_some());
    assert!(json.get("risk_budget_usd").is_none());
}
