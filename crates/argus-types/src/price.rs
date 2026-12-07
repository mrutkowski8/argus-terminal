use jiff::civil::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScaledPrice(i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyClose {
    pub date: Date,
    pub close: ScaledPrice,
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
mod tests {
    use super::*;

    #[test]
    fn stores_six_decimals_exactly() {
        let price = ScaledPrice::from_f64(245.67).unwrap();

        assert_eq!(price.raw(), 245_670_000);
        assert_eq!(price.to_f64(), 245.67);
    }

    #[test]
    fn float_noise_collapses_to_same_price() {
        assert_eq!(ScaledPrice::from_f64(0.1 + 0.2), ScaledPrice::from_f64(0.3));
    }

    #[test]
    fn orders_like_numbers() {
        let lower = ScaledPrice::from_f64(-37.63).unwrap();
        let higher = ScaledPrice::from_f64(6050.25).unwrap();

        assert!(lower < higher);
    }

    #[test]
    fn rejects_non_finite_and_out_of_range() {
        assert_eq!(ScaledPrice::from_f64(f64::NAN), None);
        assert_eq!(ScaledPrice::from_f64(f64::INFINITY), None);
        assert_eq!(ScaledPrice::from_f64(1e20), None);
    }
}
