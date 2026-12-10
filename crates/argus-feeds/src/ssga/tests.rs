use jiff::civil::date;

use super::*;
use crate::xlsx::tests::workbook;

const DISTRIBUTION_HEADER: [&str; 10] = [
    "FUND NAME",
    "TICKER",
    "CUSIP",
    "EX-DATE",
    "RECORD DATE",
    "PAYABLE DATE",
    "DIVIDEND ($)",
    "SHORT TERM CAPITAL GAIN ($)",
    "LONG TERM CAPITAL GAIN ($)",
    "FREQUENCY",
];

const TWO_SESSIONS: [[&str; 3]; 2] = [
    ["08-Dec-2026", "101.5", "1.2E8"],
    ["07-Dec-2026", "100.25", "1.2E8"],
];

fn nav_file(ticker: &str, rows: &[[&str; 3]]) -> Vec<u8> {
    let mut sheet = vec![
        vec![
            "Fund Name:",
            "State Street® Example Select Sector SPDR® ETF",
        ],
        vec![TICKER_LABEL, ticker],
        vec![DATE_HEADER, NAV_HEADER, SHARES_HEADER, "Total Net Assets"],
    ];
    sheet.extend(rows.iter().map(|row| row.to_vec()));
    sheet.push(vec!["Before investing in a fund, consider its objectives."]);
    body(&sheet)
}

// ticker, ex-date, dividend, short term gain, long term gain
fn distributions_file(rows: &[[&str; 5]]) -> Vec<u8> {
    let mut sheet = vec![DISTRIBUTION_HEADER.to_vec()];
    sheet.extend(rows.iter().map(|[ticker, ex_date, dividend, short, long]| {
        vec![
            "Example Fund",
            ticker,
            "00000X000",
            ex_date,
            ex_date,
            ex_date,
            dividend,
            short,
            long,
            "Quarterly",
        ]
    }));
    sheet.push(vec![
        "The ETFs listed above have historically paid dividends.",
    ]);
    body(&sheet)
}

fn body(sheet: &[Vec<&str>]) -> Vec<u8> {
    let rows: Vec<&[&str]> = sheet.iter().map(Vec::as_slice).collect();
    workbook(&rows)
}

fn no_distributions() -> Result<Vec<u8>, FeedError> {
    Ok(distributions_file(&[]))
}

fn parse(
    symbols: &[&str],
    sessions: usize,
    bodies: Vec<Result<Vec<u8>, FeedError>>,
) -> Vec<SymbolHistory> {
    SsgaFeed.parse(&SectorQuery { symbols, sessions }, bodies)
}

fn history_of(symbol: &str, sessions: usize, nav: &[[&str; 3]]) -> PriceHistory {
    parse(
        &[symbol],
        sessions,
        vec![no_distributions(), Ok(nav_file(symbol, nav))],
    )
    .remove(0)
    .history
    .unwrap()
}

fn error_of(history: &SymbolHistory) -> String {
    history.history.as_ref().unwrap_err().to_string()
}

fn price(text: &str) -> ScaledPrice {
    ScaledPrice::parse(text).unwrap()
}

fn close(day: Date, nav: &str) -> DailyClose {
    DailyClose {
        date: day,
        close: price(nav),
    }
}

fn payout(day: Date, amount: &str) -> Distribution {
    Distribution {
        ex_date: day,
        amount: price(amount),
    }
}

#[test]
fn urls_list_the_distributions_file_then_one_nav_file_per_symbol() {
    let urls = SsgaFeed.urls(&SectorQuery {
        symbols: &["SPY", "XLRE"],
        sessions: 30,
    });

    assert_eq!(
        urls,
        [
            "https://www.ssga.com/library-content/products/fund-data/etfs/us/spdr-etf-historical-distributions.xlsx",
            "https://www.ssga.com/library-content/products/fund-data/etfs/us/navhist-us-en-spy.xlsx",
            "https://www.ssga.com/library-content/products/fund-data/etfs/us/navhist-us-en-xlre.xlsx",
        ]
    );
}

#[test]
fn keeps_the_newest_sessions_oldest_first() {
    let history = history_of(
        "SPY",
        3,
        &[
            ["08-Dec-2026", "724.538531", "1.061332116E9"],
            ["07-Dec-2026", "721.086874", "1.066532116E9"],
            ["04-Dec-2026", "728.44983", "1.062732116E9"],
            ["03-Dec-2026", "725.1", "1.06E9"],
        ],
    );

    assert_eq!(
        history,
        PriceHistory {
            closes: vec![
                close(date(2026, 12, 4), "728.44983"),
                close(date(2026, 12, 7), "721.086874"),
                close(date(2026, 12, 8), "724.538531"),
            ],
            distributions: Vec::new(),
            splits: Vec::new(),
        }
    );
}

#[test]
fn row_order_in_the_file_does_not_matter() {
    let newest_first = [
        ["08-Dec-2026", "3", "1E8"],
        ["07-Dec-2026", "2", "1E8"],
        ["04-Dec-2026", "1", "1E8"],
    ];
    let mut oldest_first = newest_first;
    oldest_first.reverse();

    assert_eq!(
        history_of("XLK", 2, &oldest_first),
        history_of("XLK", 2, &newest_first)
    );
    assert_eq!(
        history_of("XLK", 2, &oldest_first).closes,
        [close(date(2026, 12, 7), "2"), close(date(2026, 12, 8), "3")]
    );
}

#[test]
fn payouts_add_dividend_and_capital_gains() {
    let distributions = distributions_file(&[
        ["XLRE", "12/08/2026", " 0.300376 ", "", ""],
        ["XLRE", "12/08/2026", "0.1", "0.020000", "0.003"],
        ["XLU", "12/08/2026", "0.7", "", ""],
    ]);

    let history = parse(
        &["XLRE"],
        30,
        vec![Ok(distributions), Ok(nav_file("XLRE", &TWO_SESSIONS))],
    )
    .remove(0)
    .history
    .unwrap();

    assert_eq!(
        history.distributions,
        [
            payout(date(2026, 12, 8), "0.300376"),
            payout(date(2026, 12, 8), "0.123"),
        ]
    );
}

#[test]
fn payouts_up_to_the_oldest_close_are_skipped_without_parsing() {
    let distributions = distributions_file(&[
        ["XLRE", "12/07/2026", "0.5", "", ""],
        ["XLRE", "06/22/2026", "not a number", "", ""],
        ["XLRE", "12/21/2026", "", "", ""],
    ]);

    let history = parse(
        &["XLRE"],
        30,
        vec![Ok(distributions), Ok(nav_file("XLRE", &TWO_SESSIONS))],
    )
    .remove(0)
    .history
    .unwrap();

    assert_eq!(history.distributions, []);
}

#[test]
fn real_splits_of_december_2025_are_detected() {
    let cases = [
        (
            "XLK",
            "291.043301",
            "3.25805897E8",
            "146.61729",
            "6.50611794E8",
        ),
        (
            "XLY",
            "238.183715",
            "1.01703252E8",
            "119.744548",
            "1.98306504E8",
        ),
        (
            "XLU",
            "87.406771",
            "2.4627416E8",
            "43.291728",
            "4.9614832E8",
        ),
    ];

    for (symbol, nav_before, shares_before, nav_after, shares_after) in cases {
        let history = history_of(
            symbol,
            30,
            &[
                ["05-Dec-2025", nav_after, shares_after],
                ["04-Dec-2025", nav_before, shares_before],
            ],
        );

        assert_eq!(
            history.splits,
            [Split {
                date: date(2025, 12, 5),
                shares_after: 2,
                shares_before: 1,
            }],
            "{symbol}"
        );
    }
}

#[test]
fn reverse_split_is_detected() {
    let history = history_of(
        "XLB",
        30,
        &[
            ["05-Dec-2025", "40.4", "2.5E6"],
            ["04-Dec-2025", "10.0", "1E7"],
        ],
    );

    assert_eq!(
        history.splits,
        [Split {
            date: date(2025, 12, 5),
            shares_after: 1,
            shares_before: 4,
        }]
    );
}

#[test]
fn share_jump_without_nav_drop_is_not_a_split() {
    let history = history_of(
        "XLRE",
        30,
        &[
            ["09-Sep-2016", "31.5", "6.9111E7"],
            ["08-Sep-2016", "32.79", "3.0E6"],
        ],
    );

    assert_eq!(history.splits, []);
}

#[test]
fn nav_drop_without_share_jump_is_not_a_split() {
    let history = history_of(
        "XLE",
        30,
        &[
            ["09-Mar-2020", "40.0", "1.05E8"],
            ["06-Mar-2020", "80.0", "1.0E8"],
        ],
    );

    assert_eq!(history.splits, []);
}

#[test]
fn unknown_share_counts_skip_split_detection() {
    let history = history_of(
        "SPY",
        30,
        &[["01-Jun-2006", "63.0", "-"], ["31-May-2006", "126.28", "-"]],
    );

    assert_eq!(history.closes.len(), 2);
    assert_eq!(history.splits, []);
}

#[test]
fn split_ratio_needs_both_signals_near_a_whole_factor() {
    assert_eq!(split_ratio(0.5, 2.0), Some((2, 1)));
    assert_eq!(split_ratio(1.0 / 3.0, 2.9), Some((3, 1)));
    assert_eq!(split_ratio(4.0, 0.25), Some((1, 4)));
    assert_eq!(split_ratio(0.5, 1.6), None);
    assert_eq!(split_ratio(0.6, 1.0), None);
    assert_eq!(split_ratio(1.0, 2.0), None);
    assert_eq!(split_ratio(0.0, 2.0), None);
    assert_eq!(split_ratio(f64::NAN, 2.0), None);
    assert_eq!(split_ratio(0.5, f64::NAN), None);
}

#[test]
fn three_for_two_split_is_left_to_the_move_guard() {
    assert_eq!(split_ratio(2.0 / 3.0, 1.5), None);
}

#[test]
fn nav_failure_fails_only_that_symbol() {
    let histories = parse(
        &["SPY", "XLK"],
        30,
        vec![
            no_distributions(),
            Ok(nav_file("SPY", &TWO_SESSIONS)),
            Err(FeedError::Status(404)),
        ],
    );

    assert!(histories[0].history.is_ok());
    assert_eq!(histories[1].symbol, "XLK");
    assert_eq!(
        error_of(&histories[1]),
        "nav history: server answered with http status 404"
    );
}

#[test]
fn distributions_failure_fails_every_symbol() {
    let histories = parse(
        &["SPY", "XLK"],
        30,
        vec![
            Err(FeedError::Timeout),
            Ok(nav_file("SPY", &TWO_SESSIONS)),
            Ok(nav_file("XLK", &TWO_SESSIONS)),
        ],
    );

    let errors: Vec<_> = histories.iter().map(error_of).collect();
    assert_eq!(
        errors,
        [
            "distributions file: request timed out",
            "distributions file: request timed out",
        ]
    );
}

#[test]
fn missing_responses_are_errors_not_panics() {
    let histories = parse(&["SPY"], 30, Vec::new());

    assert_eq!(
        error_of(&histories[0]),
        "nav history: feed could not be parsed: no response for this file"
    );
}

#[test]
fn file_for_another_fund_is_rejected() {
    let histories = parse(
        &["XLC"],
        30,
        vec![no_distributions(), Ok(nav_file("XLK", &TWO_SESSIONS))],
    );

    assert_eq!(
        error_of(&histories[0]),
        r#"nav history: feed could not be parsed: file is for "XLK", not XLC"#
    );
}

#[test]
fn nav_file_without_expected_layout_is_a_parse_error() {
    let no_ticker = workbook(&[&["Date", "NAV"], &["08-Dec-2026", "1"]]);
    let no_header = workbook(&[&[TICKER_LABEL, "SPY"], &["08-Dec-2026", "1"]]);
    let no_rows = nav_file("SPY", &[]);

    let errors: Vec<_> = [no_ticker, no_header, no_rows]
        .into_iter()
        .map(|nav| error_of(&parse(&["SPY"], 30, vec![no_distributions(), Ok(nav)])[0]))
        .collect();

    assert_eq!(
        errors,
        [
            "nav history: feed could not be parsed: no ticker row",
            "nav history: feed could not be parsed: no header row with Date and NAV",
            "nav history: feed could not be parsed: no dated rows under the header",
        ]
    );
}

#[test]
fn bad_nav_matters_only_inside_the_window() {
    let rows = [
        ["08-Dec-2026", "3", "1E8"],
        ["07-Dec-2026", "2", "1E8"],
        ["04-Dec-2026", "N/A", "1E8"],
    ];
    let read = |sessions| {
        parse(
            &["XLF"],
            sessions,
            vec![no_distributions(), Ok(nav_file("XLF", &rows))],
        )
        .remove(0)
    };

    assert!(read(2).history.is_ok());
    assert_eq!(
        error_of(&read(3)),
        r#"nav history: feed could not be parsed: bad nav "N/A" on 2026-12-04"#
    );
}

#[test]
fn bad_payout_row_fails_only_its_symbol() {
    let distributions = distributions_file(&[
        ["XLK", "12/08/2026", "0.1x", "", ""],
        ["XLF", "2026-12-08", "0.1", "", ""],
    ]);
    let histories = parse(
        &["SPY", "XLK", "XLF"],
        30,
        vec![
            Ok(distributions),
            Ok(nav_file("SPY", &TWO_SESSIONS)),
            Ok(nav_file("XLK", &TWO_SESSIONS)),
            Ok(nav_file("XLF", &TWO_SESSIONS)),
        ],
    );

    assert!(histories[0].history.is_ok());
    assert_eq!(
        error_of(&histories[1]),
        r#"distributions file: feed could not be parsed: bad amount "0.1x" for XLK on 2026-12-08"#
    );
    assert_eq!(
        error_of(&histories[2]),
        r#"distributions file: feed could not be parsed: bad ex-date "2026-12-08" for XLF"#
    );
}

#[test]
fn distributions_file_without_a_gain_column_fails_every_symbol() {
    let distributions = workbook(&[
        &[
            "TICKER",
            "EX-DATE",
            "DIVIDEND ($)",
            "SHORT TERM CAPITAL GAIN ($)",
        ],
        &["XLK", "12/08/2026", "0.1"],
    ]);
    let histories = parse(
        &["XLK"],
        30,
        vec![Ok(distributions), Ok(nav_file("XLK", &TWO_SESSIONS))],
    );

    assert_eq!(
        error_of(&histories[0]),
        "distributions file: feed could not be parsed: no LONG TERM CAPITAL GAIN ($) column"
    );
}
