use argus_types::{DailyClose, Distribution, PriceHistory, ScaledPrice, Split};
use jiff::civil::Date;

use crate::news::FeedError;
use crate::sectors::{SectorFeed, SectorQuery, SymbolHistory};
use crate::xlsx::{Row, read_first_sheet};

const SOURCE: &str = "State Street Global Advisors";
const FILES_URL: &str = "https://www.ssga.com/library-content/products/fund-data/etfs/us/";
const DISTRIBUTIONS_FILE: &str = "spdr-etf-historical-distributions.xlsx";

const NAV_PART: &str = "nav history";
const DISTRIBUTIONS_PART: &str = "distributions file";

const TICKER_LABEL: &str = "Ticker Symbol:";
const DATE_HEADER: &str = "Date";
const NAV_HEADER: &str = "NAV";
const SHARES_HEADER: &str = "Shares Outstanding";
const NAV_DATE_FORMAT: &str = "%d-%b-%Y";

const TICKER_HEADER: &str = "TICKER";
const EX_DATE_HEADER: &str = "EX-DATE";
const AMOUNT_HEADERS: [&str; 3] = [
    "DIVIDEND ($)",
    "SHORT TERM CAPITAL GAIN ($)",
    "LONG TERM CAPITAL GAIN ($)",
];
const EX_DATE_FORMAT: &str = "%m/%d/%Y";

// a split moves nav and share count on the same day, each within this distance of the exact ratio
const SPLIT_TOLERANCE: f64 = 0.15;
const MAX_SPLIT_RATIO: f64 = 100.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SsgaFeed;

impl SectorFeed for SsgaFeed {
    fn source(&self) -> &str {
        SOURCE
    }

    // the shared distributions file comes first, then one nav file per symbol
    fn urls(&self, query: &SectorQuery<'_>) -> Vec<String> {
        let mut urls = vec![format!("{FILES_URL}{DISTRIBUTIONS_FILE}")];
        urls.extend(query.symbols.iter().map(|symbol| {
            format!(
                "{FILES_URL}navhist-us-en-{}.xlsx",
                symbol.to_ascii_lowercase()
            )
        }));
        urls
    }

    fn parse(
        &self,
        query: &SectorQuery<'_>,
        bodies: Vec<Result<Vec<u8>, FeedError>>,
    ) -> Vec<SymbolHistory> {
        let mut bodies = bodies.into_iter();
        let distributions = next_body(&mut bodies)
            .and_then(|body| DistributionTable::read(&body))
            .map_err(|error| part_error(DISTRIBUTIONS_PART, error));

        query
            .symbols
            .iter()
            .map(|symbol| {
                let nav = next_body(&mut bodies)
                    .and_then(|body| nav_rows(symbol, &body, query.sessions))
                    .map_err(|error| part_error(NAV_PART, error));
                SymbolHistory {
                    symbol: symbol.to_string(),
                    history: history(symbol, nav, &distributions),
                }
            })
            .collect()
    }
}

fn history(
    symbol: &str,
    nav: Result<Vec<NavRow>, FeedError>,
    distributions: &Result<DistributionTable, FeedError>,
) -> Result<PriceHistory, FeedError> {
    let rows = nav?;
    let distributions = distributions.as_ref().map_err(Clone::clone)?;
    let payouts = match rows.first() {
        Some(oldest) => distributions
            .after(symbol, oldest.date)
            .map_err(|error| part_error(DISTRIBUTIONS_PART, error))?,
        None => Vec::new(),
    };

    Ok(PriceHistory {
        closes: rows
            .iter()
            .map(|row| DailyClose {
                date: row.date,
                close: row.nav,
            })
            .collect(),
        distributions: payouts,
        splits: splits(&rows),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct NavRow {
    date: Date,
    nav: ScaledPrice,
    shares: Option<f64>,
}

fn nav_rows(symbol: &str, body: &[u8], sessions: usize) -> Result<Vec<NavRow>, FeedError> {
    let rows = read_first_sheet(body)?;
    check_ticker(symbol, &rows)?;
    let header_index = header_row(&rows, &[DATE_HEADER, NAV_HEADER])?;
    let header = &rows[header_index];
    let date_column = column(header, DATE_HEADER)?;
    let nav_column = column(header, NAV_HEADER)?;
    let shares_column = find_column(header, SHARES_HEADER);

    let mut dated: Vec<(Date, &Row)> = rows[header_index + 1..]
        .iter()
        .map_while(|row| Some((parse_date(cell(row, date_column), NAV_DATE_FORMAT)?, row)))
        .collect();
    if dated.is_empty() {
        return Err(parse_error("no dated rows under the header"));
    }
    // newest first in the file today, but the order is not relied on
    dated.sort_by_key(|(date, _)| *date);
    dated.drain(..dated.len().saturating_sub(sessions));

    dated
        .into_iter()
        .map(|(date, row)| {
            let raw = cell(row, nav_column);
            let nav = ScaledPrice::parse(raw)
                .ok_or_else(|| parse_error(format!("bad nav {raw:?} on {date}")))?;
            let shares = shares_column.and_then(|column| share_count(cell(row, column)));
            Ok(NavRow { date, nav, shares })
        })
        .collect()
}

fn check_ticker(symbol: &str, rows: &[Row]) -> Result<(), FeedError> {
    let row = rows
        .iter()
        .find(|row| cell(row, 0).eq_ignore_ascii_case(TICKER_LABEL))
        .ok_or_else(|| parse_error("no ticker row"))?;
    let ticker = cell(row, 1);
    if ticker.eq_ignore_ascii_case(symbol) {
        Ok(())
    } else {
        Err(parse_error(format!("file is for {ticker:?}, not {symbol}")))
    }
}

fn share_count(text: &str) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|count| count.is_finite() && *count > 0.0)
}

fn splits(rows: &[NavRow]) -> Vec<Split> {
    rows.windows(2)
        .filter_map(|pair| {
            let (before, after) = (pair[0], pair[1]);
            let share_ratio = after.shares? / before.shares?;
            let nav_ratio = after.nav.to_f64() / before.nav.to_f64();
            let (shares_after, shares_before) = split_ratio(nav_ratio, share_ratio)?;
            Some(Split {
                date: after.date,
                shares_after,
                shares_before,
            })
        })
        .collect()
}

fn split_ratio(nav_ratio: f64, share_ratio: f64) -> Option<(u32, u32)> {
    let forward = nav_ratio < 1.0;
    let exact = if forward {
        nav_ratio.recip()
    } else {
        nav_ratio
    };
    let factor = exact.round();
    let near = |actual: f64, expected: f64| (actual / expected - 1.0).abs() <= SPLIT_TOLERANCE;
    if !(2.0..=MAX_SPLIT_RATIO).contains(&factor) || !near(exact, factor) {
        return None;
    }
    let expected_shares = if forward { factor } else { factor.recip() };
    if !near(share_ratio, expected_shares) {
        return None;
    }

    let factor = factor as u32;
    Some(if forward { (factor, 1) } else { (1, factor) })
}

struct DistributionTable {
    rows: Vec<Row>,
    ticker: usize,
    ex_date: usize,
    amounts: [usize; 3],
}

impl DistributionTable {
    fn read(body: &[u8]) -> Result<Self, FeedError> {
        let mut rows = read_first_sheet(body)?;
        let header_index = header_row(&rows, &[TICKER_HEADER, EX_DATE_HEADER])?;
        let header = &rows[header_index];
        let ticker = column(header, TICKER_HEADER)?;
        let ex_date = column(header, EX_DATE_HEADER)?;
        let [dividend, short_term, long_term] = AMOUNT_HEADERS.map(|name| column(header, name));
        let amounts = [dividend?, short_term?, long_term?];
        rows.drain(..=header_index);

        Ok(Self {
            rows,
            ticker,
            ex_date,
            amounts,
        })
    }

    // payouts on or before the oldest kept close never matter, so those amounts are not parsed
    fn after(&self, symbol: &str, oldest: Date) -> Result<Vec<Distribution>, FeedError> {
        let mut distributions = Vec::new();
        for row in &self.rows {
            if !cell(row, self.ticker).eq_ignore_ascii_case(symbol) {
                continue;
            }
            let raw_date = cell(row, self.ex_date);
            let ex_date = parse_date(raw_date, EX_DATE_FORMAT)
                .ok_or_else(|| parse_error(format!("bad ex-date {raw_date:?} for {symbol}")))?;
            if ex_date <= oldest {
                continue;
            }

            let mut amount: i64 = 0;
            for column in self.amounts {
                let raw = cell(row, column);
                if raw.is_empty() {
                    continue;
                }
                let bad_amount =
                    || parse_error(format!("bad amount {raw:?} for {symbol} on {ex_date}"));
                let value = ScaledPrice::parse(raw).ok_or_else(bad_amount)?;
                amount = amount.checked_add(value.raw()).ok_or_else(bad_amount)?;
            }
            if amount != 0 {
                distributions.push(Distribution {
                    ex_date,
                    amount: ScaledPrice::from_raw(amount),
                });
            }
        }
        Ok(distributions)
    }
}

fn header_row(rows: &[Row], names: &[&str]) -> Result<usize, FeedError> {
    rows.iter()
        .position(|row| names.iter().all(|name| find_column(row, name).is_some()))
        .ok_or_else(|| parse_error(format!("no header row with {}", names.join(" and "))))
}

fn column(header: &Row, name: &str) -> Result<usize, FeedError> {
    find_column(header, name).ok_or_else(|| parse_error(format!("no {name} column")))
}

fn find_column(header: &Row, name: &str) -> Option<usize> {
    header
        .iter()
        .position(|value| value.trim().eq_ignore_ascii_case(name))
}

fn cell(row: &Row, column: usize) -> &str {
    row.get(column).map_or("", |value| value.trim())
}

fn parse_date(text: &str, format: &str) -> Option<Date> {
    Date::strptime(format, text).ok()
}

fn next_body(
    bodies: &mut impl Iterator<Item = Result<Vec<u8>, FeedError>>,
) -> Result<Vec<u8>, FeedError> {
    bodies
        .next()
        .unwrap_or_else(|| Err(parse_error("no response for this file")))
}

fn part_error(name: &str, error: FeedError) -> FeedError {
    FeedError::Part {
        name: name.to_string(),
        error: Box::new(error),
    }
}

fn parse_error(reason: impl Into<String>) -> FeedError {
    FeedError::Parse(reason.into())
}

#[cfg(test)]
mod tests;
