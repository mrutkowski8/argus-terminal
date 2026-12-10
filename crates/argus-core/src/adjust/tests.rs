use argus_types::{Distribution, Split};

use super::*;

fn day(day: i8) -> Date {
    jiff::civil::date(2026, 9, day)
}

fn price(value: f64) -> ScaledPrice {
    ScaledPrice::from_f64(value).unwrap()
}

fn history(closes: &[(i8, f64)]) -> PriceHistory {
    PriceHistory {
        closes: closes
            .iter()
            .map(|&(date, close)| DailyClose {
                date: day(date),
                close: price(close),
            })
            .collect(),
        ..PriceHistory::default()
    }
}

fn payout(ex_date: i8, amount: f64) -> Distribution {
    Distribution {
        ex_date: day(ex_date),
        amount: price(amount),
    }
}

fn split(date: i8, shares_after: u32, shares_before: u32) -> Split {
    Split {
        date: day(date),
        shares_after,
        shares_before,
    }
}

fn adjusted(history: &PriceHistory) -> Vec<f64> {
    total_return_closes(history)
        .unwrap()
        .iter()
        .map(|bar| bar.close.to_f64())
        .collect()
}

fn pct(from: f64, to: f64) -> f64 {
    (to / from - 1.0) * 100.0
}

fn assert_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-5, "{actual} != {expected}");
}

#[test]
fn without_actions_closes_stay_raw() {
    let raw = history(&[(17, 100.0), (18, 101.5), (21, 99.25)]);

    assert_eq!(total_return_closes(&raw).unwrap(), raw.closes);
}

#[test]
fn dividend_drop_is_not_a_loss() {
    let mut raw = history(&[(18, 100.0), (21, 99.0)]);
    raw.distributions = vec![payout(21, 1.0)];
    let closes = adjusted(&raw);

    assert_close(pct(closes[0], closes[1]), 0.0);
}

#[test]
fn total_return_reinvests_at_ex_date_close() {
    let mut raw = history(&[(18, 100.0), (21, 101.0)]);
    raw.distributions = vec![payout(21, 1.0)];
    let closes = adjusted(&raw);

    assert_close(
        pct(closes[0], closes[1]),
        (101.0 + 1.0) / 100.0 * 100.0 - 100.0,
    );
}

#[test]
fn newest_close_stays_raw() {
    let mut raw = history(&[(17, 100.0), (18, 99.0), (21, 102.0)]);
    raw.distributions = vec![payout(18, 1.0)];
    let closes = adjusted(&raw);

    assert_eq!(closes[2], 102.0);
    assert_close(closes[0], 99.0);
    assert_close(
        pct(closes[0], closes[2]),
        ((99.0 + 1.0) / 100.0 * 102.0 / 99.0 - 1.0) * 100.0,
    );
}

#[test]
fn forward_split_is_not_a_crash() {
    let mut raw = history(&[(4, 291.04), (5, 146.62)]);
    raw.splits = vec![split(5, 2, 1)];
    let closes = adjusted(&raw);

    assert_close(
        pct(closes[0], closes[1]),
        (146.62 * 2.0 / 291.04 - 1.0) * 100.0,
    );
    assert_close(closes[0], 145.52);
}

#[test]
fn reverse_split_is_not_a_rally() {
    let mut raw = history(&[(4, 1.0), (5, 10.1)]);
    raw.splits = vec![split(5, 1, 10)];
    let closes = adjusted(&raw);

    assert_close(pct(closes[0], closes[1]), 1.0);
}

#[test]
fn split_and_dividend_on_one_day_combine() {
    let mut raw = history(&[(4, 200.0), (5, 99.5)]);
    raw.splits = vec![split(5, 2, 1)];
    raw.distributions = vec![payout(5, 0.5)];
    let closes = adjusted(&raw);

    assert_close(pct(closes[0], closes[1]), 0.0);
}

#[test]
fn payout_inside_a_data_gap_lands_on_the_next_close() {
    let mut raw = history(&[(17, 100.0), (22, 99.0)]);
    raw.distributions = vec![payout(18, 1.0)];
    let closes = adjusted(&raw);

    assert_close(pct(closes[0], closes[1]), 0.0);
}

#[test]
fn payouts_on_one_day_add_up() {
    let mut raw = history(&[(18, 100.0), (21, 98.5)]);
    raw.distributions = vec![payout(21, 1.0), payout(21, 0.5)];
    let closes = adjusted(&raw);

    assert_close(pct(closes[0], closes[1]), 0.0);
}

#[test]
fn actions_outside_the_closes_are_ignored() {
    let mut raw = history(&[(17, 100.0), (18, 101.0)]);
    raw.distributions = vec![payout(17, 5.0), payout(21, 5.0), payout(1, 5.0)];
    raw.splits = vec![split(22, 2, 1)];

    assert_eq!(total_return_closes(&raw).unwrap(), raw.closes);
}

#[test]
fn closes_come_back_sorted_by_date() {
    let mut raw = history(&[(21, 103.0), (17, 101.0), (18, 102.0)]);
    raw.distributions = vec![payout(21, 1.0)];
    let dates: Vec<Date> = total_return_closes(&raw)
        .unwrap()
        .iter()
        .map(|bar| bar.date)
        .collect();

    assert_eq!(dates, vec![day(17), day(18), day(21)]);
}

#[test]
fn empty_and_single_histories_pass_through() {
    assert_eq!(
        total_return_closes(&PriceHistory::default()),
        Ok(Vec::new())
    );

    let single = history(&[(18, 42.5)]);
    assert_eq!(total_return_closes(&single).unwrap(), single.closes);
}

#[test]
fn unrecorded_split_is_rejected() {
    let raw = history(&[(4, 291.04), (5, 146.62)]);

    assert_eq!(
        total_return_closes(&raw),
        Err(AdjustError::ImplausibleMove(day(5)))
    );
}

#[test]
fn crash_day_within_limit_is_kept() {
    let raw = history(&[(6, 42.496283), (9, 33.917774)]);

    assert!(total_return_closes(&raw).is_ok());
}

#[test]
fn rejects_inconsistent_input() {
    let duplicate = history(&[(17, 100.0), (17, 101.0)]);
    assert_eq!(
        total_return_closes(&duplicate),
        Err(AdjustError::DuplicateDate(day(17)))
    );

    let zero = history(&[(17, 100.0), (18, 0.0)]);
    assert_eq!(
        total_return_closes(&zero),
        Err(AdjustError::NonPositiveClose(day(18)))
    );

    let mut negative = history(&[(17, 100.0), (18, 101.0)]);
    negative.distributions = vec![payout(18, -1.0)];
    assert_eq!(
        total_return_closes(&negative),
        Err(AdjustError::NegativeDistribution(day(18)))
    );

    let mut broken_split = history(&[(17, 100.0), (18, 50.0)]);
    broken_split.splits = vec![split(18, 2, 0)];
    assert_eq!(
        total_return_closes(&broken_split),
        Err(AdjustError::InvalidSplit(day(18)))
    );
}

#[test]
fn errors_explain_the_date() {
    assert_eq!(
        AdjustError::ImplausibleMove(day(5)).to_string(),
        "implausible move on 2026-09-05, possibly an unrecorded split"
    );
}
