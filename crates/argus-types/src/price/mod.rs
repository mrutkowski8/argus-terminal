use jiff::civil::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScaledPrice(i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyClose {
    pub date: Date,
    pub close: ScaledPrice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Distribution {
    pub ex_date: Date,
    pub amount: ScaledPrice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    pub date: Date,
    pub shares_after: u32,
    pub shares_before: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PriceHistory {
    pub closes: Vec<DailyClose>,
    pub distributions: Vec<Distribution>,
    pub splits: Vec<Split>,
}

impl ScaledPrice {
    pub const SCALE: i64 = 1_000_000;

    pub const fn from_raw(raw: i64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> i64 {
        self.0
    }

    pub fn from_f64(value: f64) -> Option<Self> {
        let scaled = (value * Self::SCALE as f64).round();

        // nan and infinities fail this range check too
        if scaled >= i64::MIN as f64 && scaled < i64::MAX as f64 {
            Some(Self(scaled as i64))
        } else {
            None
        }
    }

    pub fn to_f64(self) -> f64 {
        self.0 as f64 / Self::SCALE as f64
    }
}

#[cfg(test)]
mod tests;
