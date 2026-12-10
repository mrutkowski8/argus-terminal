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

    // exact decimal text without floats, digits past the scale round half away from zero
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (negative, unsigned) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if (whole.is_empty() && fraction.is_empty())
            || !digits_only(whole)
            || !digits_only(fraction)
        {
            return None;
        }

        let mut raw: i64 = 0;
        for digit in whole.bytes() {
            raw = raw.checked_mul(10)?.checked_add(i64::from(digit - b'0'))?;
        }
        raw = raw.checked_mul(Self::SCALE)?;
        let decimals = Self::SCALE.ilog10() as usize;
        let mut place = Self::SCALE;
        for digit in fraction.bytes().take(decimals) {
            place /= 10;
            raw = raw.checked_add(i64::from(digit - b'0') * place)?;
        }
        if fraction
            .as_bytes()
            .get(decimals)
            .is_some_and(|digit| *digit >= b'5')
        {
            raw = raw.checked_add(1)?;
        }

        Some(Self(if negative { -raw } else { raw }))
    }
}

#[cfg(test)]
mod tests;
