use std::collections::HashMap;

use argus_types::{DailyClose, ScaledPrice};
use jiff::civil::Date;
use serde::Serialize;

pub const BENCHMARK_SYMBOL: &str = "SPY";

pub const SECTOR_SYMBOLS: [&str; 11] = [
    "XLK", "XLF", "XLE", "XLV", "XLY", "XLI", "XLC", "XLP", "XLU", "XLRE", "XLB",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionWindow {
    pub reference: Date,
    pub previous: Date,
    pub five_back: Date,
}

impl SessionWindow {
    pub fn from_benchmark(benchmark: &[DailyClose]) -> Option<Self> {
        let mut dates: Vec<Date> = benchmark.iter().map(|bar| bar.date).collect();
        dates.sort_unstable();
        dates.dedup();

        let count = dates.len();
        if count < 6 {
            return None;
        }

        Some(Self {
            reference: dates[count - 1],
            previous: dates[count - 2],
            five_back: dates[count - 6],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Returns {
    pub return_1d_pct: f64,
    pub return_5d_pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelativeReturns {
    pub rel_1d_pp: f64,
    pub rel_5d_pp: f64,
}

impl Returns {
    pub fn in_window(closes: &[DailyClose], window: &SessionWindow) -> Option<Self> {
        let close_on = |date: Date| {
            closes
                .iter()
                .find(|bar| bar.date == date)
                .map(|bar| bar.close)
        };

        let reference = close_on(window.reference)?;
        let previous = close_on(window.previous)?;
        let five_back = close_on(window.five_back)?;

        Some(Self {
            return_1d_pct: pct_change(previous, reference)?,
            return_5d_pct: pct_change(five_back, reference)?,
        })
    }

    pub fn relative_to(self, benchmark: Returns) -> RelativeReturns {
        RelativeReturns {
            rel_1d_pp: self.return_1d_pct - benchmark.return_1d_pct,
            rel_5d_pp: self.return_5d_pct - benchmark.return_5d_pct,
        }
    }

    pub fn quadrant(self) -> Quadrant {
        Quadrant::classify(self.return_1d_pct, self.return_5d_pct)
    }

    pub fn badge(self) -> Badge {
        Badge::classify(self.return_1d_pct)
    }
}

impl RelativeReturns {
    pub fn quadrant(self) -> Quadrant {
        Quadrant::classify(self.rel_1d_pp, self.rel_5d_pp)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Quadrant {
    Uptrend,
    Cooling,
    Downtrend,
    Relief,
}

impl Quadrant {
    pub fn classify(one_day: f64, five_day: f64) -> Self {
        match (one_day >= 0.0, five_day >= 0.0) {
            (true, true) => Self::Uptrend,
            (false, true) => Self::Cooling,
            (false, false) => Self::Downtrend,
            (true, false) => Self::Relief,
        }
    }
}

const BADGE_STRONG_PCT: f64 = 1.0;
const BADGE_MILD_PCT: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Badge {
    Leading,
    Advancing,
    Flat,
    Declining,
    Lagging,
}

impl Badge {
    pub fn classify(return_1d_pct: f64) -> Self {
        if return_1d_pct >= BADGE_STRONG_PCT {
            Self::Leading
        } else if return_1d_pct >= BADGE_MILD_PCT {
            Self::Advancing
        } else if return_1d_pct > -BADGE_MILD_PCT {
            Self::Flat
        } else if return_1d_pct > -BADGE_STRONG_PCT {
            Self::Declining
        } else {
            Self::Lagging
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorMetrics {
    pub returns: Returns,
    pub relative: RelativeReturns,
    pub quadrant: Quadrant,
    pub rel_quadrant: Quadrant,
    pub badge: Badge,
}

impl SectorMetrics {
    fn new(returns: Returns, benchmark: Returns) -> Self {
        let relative = returns.relative_to(benchmark);

        Self {
            returns,
            relative,
            quadrant: returns.quadrant(),
            rel_quadrant: relative.quadrant(),
            badge: returns.badge(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorRow {
    pub symbol: &'static str,
    pub metrics: Option<SectorMetrics>,
}

impl SectorRow {
    fn sort_key(&self) -> f64 {
        self.metrics
            .map_or(f64::NEG_INFINITY, |metrics| metrics.returns.return_1d_pct)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectorRanking {
    pub as_of: Date,
    pub benchmark: Returns,
    pub rows: Vec<SectorRow>,
    pub available_count: usize,
    pub breadth_outperforming_spy: usize,
}

pub fn rank_sectors(closes_by_symbol: &HashMap<String, Vec<DailyClose>>) -> Option<SectorRanking> {
    let spy = closes_by_symbol.get(BENCHMARK_SYMBOL)?;
    let window = SessionWindow::from_benchmark(spy)?;
    let benchmark = Returns::in_window(spy, &window)?;

    let mut rows: Vec<SectorRow> = SECTOR_SYMBOLS
        .iter()
        .map(|&symbol| SectorRow {
            symbol,
            metrics: closes_by_symbol
                .get(symbol)
                .and_then(|closes| Returns::in_window(closes, &window))
                .map(|returns| SectorMetrics::new(returns, benchmark)),
        })
        .collect();

    // stable sort: missing rows sink to the bottom in canonical symbol order
    rows.sort_by(|a, b| b.sort_key().total_cmp(&a.sort_key()));

    let available: Vec<SectorMetrics> = rows.iter().filter_map(|row| row.metrics).collect();
    let breadth_outperforming_spy = available
        .iter()
        .filter(|metrics| metrics.relative.rel_1d_pp > 0.0)
        .count();

    Some(SectorRanking {
        as_of: window.reference,
        benchmark,
        available_count: available.len(),
        breadth_outperforming_spy,
        rows,
    })
}

fn pct_change(from: ScaledPrice, to: ScaledPrice) -> Option<f64> {
    if from.raw() <= 0 {
        return None;
    }

    // a single rounding step keeps exact moves like +0.50% exact at badge thresholds
    let change = (i128::from(to.raw()) - i128::from(from.raw())) * 100;
    Some(change as f64 / from.raw() as f64)
}

#[cfg(test)]
mod tests;
