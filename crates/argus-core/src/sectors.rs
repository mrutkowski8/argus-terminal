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
mod tests {
    use super::*;

    fn closes(start: Date, prices: &[f64]) -> Vec<DailyClose> {
        prices
            .iter()
            .enumerate()
            .map(|(offset, &price)| DailyClose {
                date: start
                    .checked_add(jiff::Span::new().days(offset as i64))
                    .unwrap(),
                close: ScaledPrice::from_f64(price).unwrap(),
            })
            .collect()
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
    }

    fn day(day: i8) -> Date {
        jiff::civil::date(2026, 12, day)
    }

    #[test]
    fn computes_one_and_five_day_returns() {
        let bars = closes(day(1), &[100.0, 101.0, 102.0, 103.0, 104.0, 105.0]);
        let window = SessionWindow::from_benchmark(&bars).unwrap();
        let returns = Returns::in_window(&bars, &window).unwrap();

        assert_close(returns.return_1d_pct, (105.0 / 104.0 - 1.0) * 100.0);
        assert_close(returns.return_5d_pct, 5.0);
    }

    #[test]
    fn relative_returns_are_percentage_point_differences() {
        let sector = Returns {
            return_1d_pct: 1.2,
            return_5d_pct: -0.4,
        };
        let spy = Returns {
            return_1d_pct: 0.5,
            return_5d_pct: 1.1,
        };
        let relative = sector.relative_to(spy);

        assert_close(relative.rel_1d_pp, 0.7);
        assert_close(relative.rel_5d_pp, -1.5);
    }

    #[test]
    fn window_follows_benchmark_dates_in_any_order() {
        let mut bars = closes(day(1), &[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
        bars.reverse();
        let window = SessionWindow::from_benchmark(&bars).unwrap();

        assert_eq!(window.reference, day(7));
        assert_eq!(window.previous, day(6));
        assert_eq!(window.five_back, day(2));
    }

    #[test]
    fn needs_six_benchmark_sessions() {
        let bars = closes(day(1), &[1.0, 1.0, 1.0, 1.0, 1.0]);

        assert_eq!(SessionWindow::from_benchmark(&bars), None);
    }

    #[test]
    fn stale_sector_without_reference_close_is_missing() {
        let spy = closes(day(1), &[100.0; 6]);
        let sector = closes(day(1), &[50.0; 5]);
        let window = SessionWindow::from_benchmark(&spy).unwrap();

        assert_eq!(Returns::in_window(&sector, &window), None);
    }

    #[test]
    fn sector_bars_outside_benchmark_calendar_are_ignored() {
        let spy = closes(day(1), &[100.0; 6]);
        let mut sector = closes(day(1), &[50.0, 50.0, 50.0, 50.0, 50.0, 55.0]);
        sector.push(DailyClose {
            date: day(7),
            close: ScaledPrice::from_f64(999.0).unwrap(),
        });
        let window = SessionWindow::from_benchmark(&spy).unwrap();
        let returns = Returns::in_window(&sector, &window).unwrap();

        assert_close(returns.return_1d_pct, 10.0);
    }

    #[test]
    fn non_positive_base_price_is_missing() {
        let bars = closes(day(1), &[100.0, 100.0, 100.0, 100.0, 0.0, 100.0]);
        let window = SessionWindow::from_benchmark(&bars).unwrap();

        assert_eq!(Returns::in_window(&bars, &window), None);
    }

    #[test]
    fn exact_price_moves_land_exactly_on_thresholds() {
        let price = |value| ScaledPrice::from_f64(value).unwrap();

        assert_eq!(pct_change(price(100.0), price(100.5)), Some(0.5));
        assert_eq!(pct_change(price(100.0), price(99.0)), Some(-1.0));
        assert_eq!(Badge::classify(0.5), Badge::Advancing);
    }

    #[test]
    fn quadrants_match_mockup_corners() {
        assert_eq!(Quadrant::classify(1.89, 5.5), Quadrant::Uptrend);
        assert_eq!(Quadrant::classify(-0.16, 4.2), Quadrant::Cooling);
        assert_eq!(Quadrant::classify(-1.0, -2.0), Quadrant::Downtrend);
        assert_eq!(Quadrant::classify(2.79, -0.5), Quadrant::Relief);
        assert_eq!(Quadrant::classify(0.0, 0.0), Quadrant::Uptrend);
    }

    #[test]
    fn relative_quadrant_can_differ_from_absolute() {
        let sector = Returns {
            return_1d_pct: 0.3,
            return_5d_pct: 2.0,
        };
        let spy = Returns {
            return_1d_pct: 0.5,
            return_5d_pct: 1.0,
        };

        assert_eq!(sector.quadrant(), Quadrant::Uptrend);
        assert_eq!(sector.relative_to(spy).quadrant(), Quadrant::Cooling);
    }

    #[test]
    fn badges_follow_approved_thresholds() {
        let cases = [
            (2.79, Badge::Leading),
            (1.0, Badge::Leading),
            (0.62, Badge::Advancing),
            (0.28, Badge::Flat),
            (-0.16, Badge::Flat),
            (-0.5, Badge::Declining),
            (-0.99, Badge::Declining),
            (-1.0, Badge::Lagging),
            (-3.0, Badge::Lagging),
        ];

        for (return_1d_pct, expected) in cases {
            assert_eq!(Badge::classify(return_1d_pct), expected, "{return_1d_pct}");
        }
    }

    #[test]
    fn labels_serialize_in_upper_case() {
        assert_eq!(serde_json::to_value(Quadrant::Uptrend).unwrap(), "UPTREND");
        assert_eq!(serde_json::to_value(Badge::Declining).unwrap(), "DECLINING");
    }

    fn market(last_closes: &[(&str, f64)]) -> HashMap<String, Vec<DailyClose>> {
        let flat_then = |last| closes(day(1), &[100.0, 100.0, 100.0, 100.0, 100.0, last]);

        let mut market = HashMap::from([(BENCHMARK_SYMBOL.to_string(), flat_then(101.0))]);
        for &(symbol, last) in last_closes {
            market.insert(symbol.to_string(), flat_then(last));
        }
        market
    }

    const MOCKUP_CLOSES: [(&str, f64); 11] = [
        ("XLF", 99.84),
        ("XLP", 100.12),
        ("XLV", 100.15),
        ("XLU", 100.28),
        ("XLRE", 100.62),
        ("XLE", 101.48),
        ("XLC", 101.72),
        ("XLI", 101.75),
        ("XLB", 101.89),
        ("XLY", 101.96),
        ("XLK", 102.79),
    ];

    #[test]
    fn ranks_by_one_day_return_and_counts_breadth() {
        let ranking = rank_sectors(&market(&MOCKUP_CLOSES)).unwrap();
        let order: Vec<&str> = ranking.rows.iter().map(|row| row.symbol).collect();

        assert_eq!(
            order,
            [
                "XLK", "XLY", "XLB", "XLI", "XLC", "XLE", "XLRE", "XLU", "XLV", "XLP", "XLF"
            ]
        );
        assert_eq!(ranking.as_of, day(6));
        assert_close(ranking.benchmark.return_1d_pct, 1.0);
        assert_eq!(ranking.available_count, 11);
        assert_eq!(ranking.breadth_outperforming_spy, 6);
    }

    #[test]
    fn missing_and_stale_sectors_do_not_break_ranking() {
        let mut market = market(&MOCKUP_CLOSES);
        market.remove("XLRE");
        market.get_mut("XLU").unwrap().pop();

        let ranking = rank_sectors(&market).unwrap();
        let tail: Vec<(&str, bool)> = ranking.rows[9..]
            .iter()
            .map(|row| (row.symbol, row.metrics.is_none()))
            .collect();

        assert_eq!(tail, [("XLU", true), ("XLRE", true)]);
        assert_eq!(ranking.available_count, 9);
        assert_eq!(ranking.breadth_outperforming_spy, 6);
    }

    #[test]
    fn ranking_needs_the_benchmark() {
        let mut market = market(&MOCKUP_CLOSES);
        market.remove(BENCHMARK_SYMBOL);

        assert_eq!(rank_sectors(&market), None);
    }

    #[test]
    fn metrics_carry_both_quadrants_and_badge() {
        let ranking = rank_sectors(&market(&[("XLK", 102.79)])).unwrap();
        let xlk = ranking.rows[0].metrics.unwrap();

        assert_close(xlk.relative.rel_1d_pp, 1.79);
        assert_eq!(xlk.quadrant, Quadrant::Uptrend);
        assert_eq!(xlk.rel_quadrant, Quadrant::Uptrend);
        assert_eq!(xlk.badge, Badge::Leading);
    }
}
