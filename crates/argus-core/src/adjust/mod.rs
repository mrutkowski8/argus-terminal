use std::error::Error;
use std::fmt;

use argus_types::{DailyClose, PriceHistory, ScaledPrice};
use jiff::civil::Date;

// a diversified fund never moves this much in one session, so it means a missed split or bad data
const MAX_DAILY_MOVE: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustError {
    DuplicateDate(Date),
    NonPositiveClose(Date),
    NegativeDistribution(Date),
    InvalidSplit(Date),
    ImplausibleMove(Date),
    OutOfRange(Date),
}

impl fmt::Display for AdjustError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateDate(date) => write!(f, "two closes share the date {date}"),
            Self::NonPositiveClose(date) => write!(f, "close on {date} is not positive"),
            Self::NegativeDistribution(date) => {
                write!(f, "distribution with ex-date {date} is negative")
            }
            Self::InvalidSplit(date) => write!(f, "split on {date} has a zero share count"),
            Self::ImplausibleMove(date) => {
                write!(
                    f,
                    "implausible move on {date}, possibly an unrecorded split"
                )
            }
            Self::OutOfRange(date) => write!(f, "adjusted close on {date} is out of range"),
        }
    }
}

impl Error for AdjustError {}

pub fn total_return_closes(history: &PriceHistory) -> Result<Vec<DailyClose>, AdjustError> {
    let mut raw = history.closes.clone();
    raw.sort_by_key(|bar| bar.date);
    validate(&raw, history)?;

    let mut growth = Vec::with_capacity(raw.len());
    for pair in raw.windows(2) {
        let factor = session_growth(pair[0], pair[1], history);
        if (factor - 1.0).abs() > MAX_DAILY_MOVE {
            return Err(AdjustError::ImplausibleMove(pair[1].date));
        }
        growth.push(factor);
    }

    // anchored on the newest raw close, so only earlier closes carry payout and split factors
    let mut adjusted = vec![0.0; raw.len()];
    if let Some(newest) = raw.last() {
        adjusted[raw.len() - 1] = newest.close.to_f64();
    }
    for index in (1..raw.len()).rev() {
        adjusted[index - 1] = adjusted[index] / growth[index - 1];
    }

    raw.iter()
        .zip(adjusted)
        .map(|(bar, value)| {
            ScaledPrice::from_f64(value)
                .map(|close| DailyClose {
                    date: bar.date,
                    close,
                })
                .ok_or(AdjustError::OutOfRange(bar.date))
        })
        .collect()
}

fn validate(raw: &[DailyClose], history: &PriceHistory) -> Result<(), AdjustError> {
    if let Some(pair) = raw.windows(2).find(|pair| pair[0].date == pair[1].date) {
        return Err(AdjustError::DuplicateDate(pair[1].date));
    }
    if let Some(bar) = raw.iter().find(|bar| bar.close.raw() <= 0) {
        return Err(AdjustError::NonPositiveClose(bar.date));
    }
    if let Some(payout) = history
        .distributions
        .iter()
        .find(|payout| payout.amount.raw() < 0)
    {
        return Err(AdjustError::NegativeDistribution(payout.ex_date));
    }
    if let Some(split) = history
        .splits
        .iter()
        .find(|split| split.shares_after == 0 || split.shares_before == 0)
    {
        return Err(AdjustError::InvalidSplit(split.date));
    }
    Ok(())
}

// payouts are reinvested at the ex-date close, splits rescale to the old share count
fn session_growth(previous: DailyClose, current: DailyClose, history: &PriceHistory) -> f64 {
    let in_session = |date: Date| previous.date < date && date <= current.date;

    let paid: f64 = history
        .distributions
        .iter()
        .filter(|payout| in_session(payout.ex_date))
        .map(|payout| payout.amount.to_f64())
        .sum();
    let shares: f64 = history
        .splits
        .iter()
        .filter(|split| in_session(split.date))
        .map(|split| f64::from(split.shares_after) / f64::from(split.shares_before))
        .product();

    (current.close.to_f64() + paid) * shares / previous.close.to_f64()
}

#[cfg(test)]
mod tests;
