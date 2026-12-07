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
mod tests;
