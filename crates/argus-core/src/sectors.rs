use argus_types::{DailyClose, ScaledPrice};
use jiff::civil::Date;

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
}

fn pct_change(from: ScaledPrice, to: ScaledPrice) -> Option<f64> {
    if from.raw() <= 0 {
        return None;
    }

    Some((to.raw() as f64 / from.raw() as f64 - 1.0) * 100.0)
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
}
