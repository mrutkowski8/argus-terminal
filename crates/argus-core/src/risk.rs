use std::fmt;

use serde::Deserialize;

const TRADING_DAYS_PER_YEAR: f64 = 252.0;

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
    StopOnWrongSide,
    StopBelowZero,
}

impl RiskError {
    pub fn code(self) -> &'static str {
        match self {
            Self::MissingField(_) => "missing_field",
            Self::NotPositive(_) => "not_positive",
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

fn positive(value: f64, field: &'static str) -> Result<f64, RiskError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(RiskError::NotPositive(field))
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
}
