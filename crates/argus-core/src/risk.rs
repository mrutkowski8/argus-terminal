use std::fmt;

use serde::{Deserialize, Serialize};

const TRADING_DAYS_PER_YEAR: f64 = 252.0;
const RISK_WARNING_PCT: f64 = 2.0;
const LOT_PRECISION: f64 = 1e8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Instrument {
    Us500Cfd,
    Nas100Cfd,
    Es,
    Mes,
    Nq,
    Mnq,
    FxCustom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Long,
    Short,
}

impl Direction {
    fn sign(self) -> f64 {
        match self {
            Self::Long => 1.0,
            Self::Short => -1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopMode {
    ManualPrice,
    AtrMultiple,
    ImpliedVol1d,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RiskInput {
    pub instrument: Instrument,
    pub account_currency: String,
    pub account_balance: f64,
    pub risk_pct: f64,
    pub entry_price: f64,
    pub direction: Direction,
    pub stop_mode: StopMode,
    pub manual_stop_price: Option<f64>,
    pub atr_value: Option<f64>,
    pub stop_multiplier: Option<f64>,
    pub implied_annual_vol_pct: Option<f64>,
    pub point_value_per_unit: f64,
    pub min_lot: f64,
    pub lot_step: f64,
    pub estimated_slippage_points: f64,
    pub commission_per_unit: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskError {
    MissingField(&'static str),
    NotPositive(&'static str),
    Negative(&'static str),
    StopOnWrongSide,
    StopBelowZero,
}

impl RiskError {
    pub fn code(self) -> &'static str {
        match self {
            Self::MissingField(_) => "missing_field",
            Self::NotPositive(_) => "not_positive",
            Self::Negative(_) => "negative",
            Self::StopOnWrongSide => "stop_on_wrong_side",
            Self::StopBelowZero => "stop_below_zero",
        }
    }
}

impl fmt::Display for RiskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField(field) => write!(f, "{field} is required for this stop mode"),
            Self::NotPositive(field) => write!(f, "{field} must be a finite number above zero"),
            Self::Negative(field) => write!(f, "{field} must be a finite number not below zero"),
            Self::StopOnWrongSide => {
                write!(
                    f,
                    "stop must be below entry for long and above entry for short"
                )
            }
            Self::StopBelowZero => {
                write!(f, "stop distance pushes the stop price to zero or below")
            }
        }
    }
}

impl std::error::Error for RiskError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopLevel {
    pub stop_price: f64,
    pub stop_distance_points: f64,
}

pub fn compute_stop(input: &RiskInput) -> Result<StopLevel, RiskError> {
    let entry = positive(input.entry_price, "entry_price")?;
    let multiplier = positive(input.stop_multiplier.unwrap_or(1.0), "stop_multiplier")?;
    let sign = input.direction.sign();

    let distance = match input.stop_mode {
        StopMode::ManualPrice => {
            let stop = required(input.manual_stop_price, "manual_stop_price")?;
            let distance = sign * (entry - positive(stop, "manual_stop_price")?);
            if distance <= 0.0 {
                return Err(RiskError::StopOnWrongSide);
            }
            distance
        }
        StopMode::AtrMultiple => {
            let atr = required(input.atr_value, "atr_value")?;
            positive(atr, "atr_value")? * multiplier
        }
        StopMode::ImpliedVol1d => {
            let iv_pct = required(input.implied_annual_vol_pct, "implied_annual_vol_pct")?;
            let one_day_sigma = entry * positive(iv_pct, "implied_annual_vol_pct")?
                / 100.0
                / TRADING_DAYS_PER_YEAR.sqrt();
            one_day_sigma * multiplier
        }
    };

    let stop_price = entry - sign * distance;
    if stop_price <= 0.0 {
        return Err(RiskError::StopBelowZero);
    }

    Ok(StopLevel {
        stop_price,
        stop_distance_points: distance,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RiskWarning {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RiskOutput {
    pub account_currency: String,
    pub risk_budget: f64,
    pub stop_price: f64,
    pub stop_distance_points: f64,
    pub effective_risk_distance_points: f64,
    pub recommended_units: f64,
    pub actual_risk: f64,
    pub warnings: Vec<RiskWarning>,
}

pub fn calculate(input: &RiskInput) -> Result<RiskOutput, RiskError> {
    let balance = positive(input.account_balance, "account_balance")?;
    let risk_pct = positive(input.risk_pct, "risk_pct")?;
    let point_value = positive(input.point_value_per_unit, "point_value_per_unit")?;
    let min_lot = positive(input.min_lot, "min_lot")?;
    let lot_step = positive(input.lot_step, "lot_step")?;
    let slippage = non_negative(input.estimated_slippage_points, "estimated_slippage_points")?;
    let commission = non_negative(input.commission_per_unit, "commission_per_unit")?;
    let stop = compute_stop(input)?;

    let currency = &input.account_currency;
    let risk_budget = balance * risk_pct / 100.0;
    let effective_risk_distance_points = stop.stop_distance_points + slippage;
    let risk_per_unit = effective_risk_distance_points * point_value + commission;
    let affordable_units = floor_to_step(risk_budget / risk_per_unit, lot_step);

    let mut warnings = Vec::new();
    let recommended_units = if affordable_units >= min_lot {
        affordable_units
    } else {
        warnings.push(RiskWarning {
            code: "below_min_lot",
            message: format!(
                "minimum lot {min_lot} would risk {:.2} {currency}, above the {risk_budget:.2} {currency} budget",
                min_lot * risk_per_unit
            ),
        });
        0.0
    };

    if risk_pct > RISK_WARNING_PCT {
        warnings.push(RiskWarning {
            code: "risk_above_limit",
            message: format!(
                "risk of {risk_pct}% per trade is above the {RISK_WARNING_PCT}% limit"
            ),
        });
    }

    Ok(RiskOutput {
        account_currency: currency.clone(),
        risk_budget,
        stop_price: stop.stop_price,
        stop_distance_points: stop.stop_distance_points,
        effective_risk_distance_points,
        recommended_units,
        actual_risk: recommended_units * risk_per_unit,
        warnings,
    })
}

fn floor_to_step(value: f64, step: f64) -> f64 {
    // tolerance absorbs float noise such as 0.29 / 0.01 = 28.999999999999996
    let whole_steps = (value / step + 1e-9).floor();
    (whole_steps * step * LOT_PRECISION).round() / LOT_PRECISION
}

fn positive(value: f64, field: &'static str) -> Result<f64, RiskError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(RiskError::NotPositive(field))
    }
}

fn non_negative(value: f64, field: &'static str) -> Result<f64, RiskError> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(RiskError::Negative(field))
    }
}

fn required(value: Option<f64>, field: &'static str) -> Result<f64, RiskError> {
    value.ok_or(RiskError::MissingField(field))
}

#[cfg(test)]
mod tests {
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
}
