//! Fixed-point decimal values for NMEA measurement fields.
//!
//! NMEA 0183 numerical fields are plain decimal numbers. Storing and
//! manipulating them as binary floating point pulls in `dec2flt`, power-of-five
//! tables and formatting/arithmetic code that is large and unnecessary on
//! embedded targets.
//!
//! [`Decimal`] stores an [`i64`] mantissa scaled by 10<sup>9</sup>. Nine
//! fractional digits are enough to preserve every decimal field used by the
//! supported sentences, including the high-resolution `ddmm.mmmmmmm` and
//! `dddmm.mmmmmmm` coordinates emitted by modern receivers after conversion to
//! degrees. The largest NMEA values are far below the representable range:
//!
//! | Field family | NMEA range | Max scaled value |
//! |---|---|---|
//! | Latitude | 0..=90° | 90_000_000_000 |
//! | Longitude | 0..=180° | 180_000_000_000 |
//! | Altitude / geoid separation | roughly -10_000..=100_000 m | 100_000_000_000_000 |
//! | DOP (PDOP/HDOP/VDOP) | 0..=999.9 | 999_900_000_000 |
//! | Speed, course, heading, wind | 0..=999.9 | 999_900_000_000 |
//! | Depth / distance | 0..=9_999.9 | 9_999_900_000_000 |
//! | Temperature, pressure, humidity | roughly -100..=1_100 | 1_100_000_000_000 |
//!
//! The representable range of [`Decimal`] is approximately
//! -9_223_372_036.854_775_808..=9_223_372_036.854_775_807, so arithmetic on
//! parsed NMEA values cannot overflow.

use core::{
    fmt,
    ops::{Add, Div, Neg, Sub},
    str::FromStr,
};

/// Number of fractional decimal digits stored by [`Decimal`].
pub const FRACTIONAL_DIGITS: usize = 9;
/// Multiplier that converts the integer representation into a [`Decimal`].
pub const SCALE: i64 = 10i64.pow(FRACTIONAL_DIGITS as u32);

const SCALED_UNIT: u64 = SCALE as u64;

/// A signed fixed-point decimal number with nine fractional digits.
///
/// The value represented is `mantissa / 10^9`. The type deliberately does not
/// expose floating-point conversions, so using it cannot silently reintroduce
/// binary floating-point support code.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Decimal(i64);

/// Error returned when a string is not a valid plain decimal number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseDecimalError;

impl fmt::Display for ParseDecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid decimal number")
    }
}

impl core::error::Error for ParseDecimalError {}

impl Decimal {
    /// Zero.
    pub const ZERO: Self = Self(0);
    /// One.
    pub const ONE: Self = Self(SCALE);

    /// Creates a decimal from an already scaled mantissa.
    ///
    /// `Decimal::from_scaled(1_500_000_000)` represents `1.5`.
    pub const fn from_scaled(scaled: i64) -> Self {
        Self(scaled)
    }

    /// Returns the scaled integer representation.
    ///
    /// The returned value is the represented number multiplied by `10^9`.
    pub const fn scaled(self) -> i64 {
        self.0
    }

    /// Creates a decimal from a whole number, returning `None` on overflow.
    pub const fn from_integer(value: i64) -> Option<Self> {
        match value.checked_mul(SCALE) {
            Some(scaled) => Some(Self(scaled)),
            None => None,
        }
    }

    /// Returns `true` if the value is zero.
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if the value is negative.
    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// Returns the absolute value.
    pub const fn abs(self) -> Self {
        Self(self.0.abs())
    }
}

impl FromStr for Decimal {
    type Err = ParseDecimalError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let Some((value, "")) = parse_decimal_prefix(input) else {
            return Err(ParseDecimalError);
        };
        Ok(value)
    }
}

/// Parses a decimal prefix and returns it together with the unconsumed suffix.
pub(crate) fn parse_decimal_prefix(input: &str) -> Option<(Decimal, &str)> {
    if input.is_empty() {
        return None;
    }
    let bytes = input.as_bytes();
    let digits = |at| bytes[at..].iter().copied().take_while(u8::is_ascii_digit);

    let mut at = 0;
    let negative = bytes[at] == b'-';
    if negative || bytes[at] == b'+' {
        at += 1;
    }

    let mut seen_digit = false;

    let mut integer = 0u64;
    for ch in digits(at) {
        integer = integer.checked_mul(10)?.checked_add(u64::from(ch - b'0'))?;
        seen_digit = true;
        at += 1;
    }

    let mut fraction = 0u32;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let mut scale = SCALED_UNIT as u32 / 10;
        for ch in digits(at).take(FRACTIONAL_DIGITS) {
            fraction += u32::from(ch - b'0') * scale;
            scale /= 10;
            seen_digit = true;
            at += 1;
        }
        // Round half away from zero using the first discarded digit.
        if scale == 0 && matches!(bytes.get(at), Some(b'5'..=b'9')) {
            fraction += 1;
            if fraction == SCALED_UNIT as u32 {
                fraction = 0;
                integer = integer.checked_add(1)?;
            }
        }
        digits(at).for_each(|_| at += 1);
    }

    if !seen_digit {
        return None;
    }

    let scaled: i64 = integer
        .checked_mul(SCALED_UNIT)?
        .checked_add(u64::from(fraction))?
        .try_into()
        .ok()?;
    let decimal = Decimal(if negative { -scaled } else { scaled });

    Some((decimal, &input[at..]))
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_decimal(f, self.0, false)
    }
}

impl fmt::Debug for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Match the `Debug` shape of floats closely (`1.0` rather than `1`), so
        // existing debug output and log formats remain readable.
        write_decimal(f, self.0, true)
    }
}

fn write_decimal(f: &mut fmt::Formatter<'_>, value: i64, force_fraction: bool) -> fmt::Result {
    let integer = value.unsigned_abs() / SCALED_UNIT;
    let mut fraction = value.unsigned_abs() % SCALED_UNIT;
    write!(f, "{}{}", if value < 0 { "-" } else { "" }, integer)?;
    if fraction != 0 || force_fraction {
        let mut digits = FRACTIONAL_DIGITS;
        while digits > 1 {
            match fraction % 10 {
                0 => fraction /= 10,
                _ => break,
            }
            digits -= 1;
        }
        write!(f, ".{fraction:0w$}", w = digits)?;
    }
    Ok(())
}

impl Add for Decimal {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Decimal {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl Neg for Decimal {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self(-self.0)
    }
}

impl Div for Decimal {
    type Output = Self;

    /// Divides two decimals, rounding half away from zero to nine fractional
    /// digits.
    fn div(self, rhs: Self) -> Self::Output {
        assert!(rhs.0 != 0, "division by zero");
        let numerator = i128::from(self.0) * i128::from(SCALE);
        let denominator = i128::from(rhs.0);
        Self(div_round(numerator, denominator) as i64)
    }
}

fn div_round(numerator: i128, denominator: i128) -> i128 {
    let negative = (numerator < 0) ^ (denominator < 0);
    let numerator = numerator.unsigned_abs();
    let denominator = denominator.unsigned_abs();
    let quotient = (numerator + denominator / 2) / denominator;
    let quotient = quotient as i128;
    if negative { -quotient } else { quotient }
}

/// Test helper for parsing a decimal literal.
#[cfg(test)]
pub(crate) fn dec(input: &str) -> Decimal {
    input.parse().unwrap()
}

/// Parses a complete plain decimal number, as used by NMEA fields.
pub(crate) fn parse_decimal(input: &str) -> Result<Decimal, &'static str> {
    input.parse().map_err(|_| "invalid decimal number")
}

/// Parses one comma-delimited NMEA field as a [`Decimal`].
pub(crate) fn decimal(input: &str) -> nom::IResult<&str, Decimal> {
    let at = input.bytes().position(|b| b == b',').unwrap_or(input.len());
    let value = input[..at].parse().map_err(|_| {
        nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Float))
    })?;
    Ok((&input[at..], value))
}

#[cfg(feature = "serde")]
impl serde::Serialize for Decimal {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use core::fmt::Write as _;

        let mut buffer = heapless::String::<24>::new();
        write!(&mut buffer, "{}", self).map_err(serde::ser::Error::custom)?;
        serializer.serialize_str(&buffer)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Decimal {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let text = heapless::String::<24>::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Decimal {
    fn format(&self, formatter: defmt::Formatter<'_>) {
        use core::fmt::Write as _;

        let mut buffer = heapless::String::<24>::new();
        let _ = write!(&mut buffer, "{}", self);
        defmt::write!(formatter, "{=str}", buffer.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_decimals() {
        assert_eq!("12.5".parse(), Ok(Decimal::from_scaled(12_500_000_000)));
        assert_eq!("+12.5".parse(), Ok(Decimal::from_scaled(12_500_000_000)));
        assert_eq!("-12.5".parse(), Ok(Decimal::from_scaled(-12_500_000_000)));
        assert_eq!(".5".parse(), Ok(Decimal::from_scaled(500_000_000)));
        assert_eq!("12.".parse(), Ok(Decimal::from_scaled(12_000_000_000)));
        assert_eq!("0".parse(), Ok(Decimal::ZERO));
        assert_eq!("-0".parse(), Ok(Decimal::ZERO));
    }

    #[test]
    fn rejects_malformed_decimals() {
        for input in ["", "-", "+", ".", "1.2.3", "1e3", "12x", "--1", "1,"] {
            assert!(input.parse::<Decimal>().is_err(), "accepted {input:?}");
        }
    }

    #[test]
    fn rounds_beyond_nine_fractional_digits() {
        assert_eq!(
            "1.1234567894".parse(),
            Ok(Decimal::from_scaled(1_123_456_789))
        );
        assert_eq!(
            "1.1234567895".parse(),
            Ok(Decimal::from_scaled(1_123_456_790))
        );
        assert_eq!(
            "1.9999999996".parse(),
            Ok(Decimal::from_scaled(2_000_000_000))
        );
    }

    #[test]
    fn display_and_debug() {
        assert_eq!(Decimal::from_scaled(1_500_000_000).to_string(), "1.5");
        assert_eq!(Decimal::from_scaled(-1_500_000_000).to_string(), "-1.5");
        assert_eq!(Decimal::from_scaled(1_000_000_000).to_string(), "1");
        assert_eq!(format!("{:?}", Decimal::from_scaled(1_000_000_000)), "1.0");
        assert_eq!(format!("{:?}", Decimal::from_scaled(-500_000_000)), "-0.5");
    }

    #[test]
    fn arithmetic_is_exact() {
        let one_and_a_half = Decimal::from_scaled(1_500_000_000);
        let two_and_a_quarter = Decimal::from_scaled(2_250_000_000);
        assert_eq!(
            one_and_a_half + two_and_a_quarter,
            Decimal::from_scaled(3_750_000_000)
        );
        assert_eq!(
            two_and_a_quarter - one_and_a_half,
            Decimal::from_scaled(750_000_000)
        );
        assert_eq!(-one_and_a_half, Decimal::from_scaled(-1_500_000_000));

        let kph = Decimal::from_scaled(10_200_000_000);
        let knots = kph / Decimal::from_scaled(1_852_000_000);
        assert_eq!(knots, Decimal::from_scaled(5_507_559_395));
    }

    #[test]
    fn property_helpers_cover_zero_sign_and_abs() {
        let zero = Decimal::ZERO;
        assert!(zero.is_zero());
        assert!(!zero.is_negative());
        assert_eq!(zero.abs(), zero);

        let positive = Decimal::from_scaled(1_500_000_000);
        assert!(!positive.is_zero());
        assert!(!positive.is_negative());
        assert_eq!(positive.abs(), positive);

        let negative = Decimal::from_scaled(-1_500_000_000);
        assert!(!negative.is_zero());
        assert!(negative.is_negative());
        assert_eq!(negative.abs(), positive);
    }

    #[test]
    fn from_integer_scales_or_returns_none_on_overflow() {
        assert_eq!(
            Decimal::from_integer(42),
            Some(Decimal::from_scaled(42_000_000_000))
        );
        assert_eq!(Decimal::from_integer(i64::MAX), None);
    }

    #[test]
    fn parse_error_displays_a_message() {
        assert_eq!(
            "not-a-number".parse::<Decimal>().unwrap_err().to_string(),
            "invalid decimal number"
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_serializes_as_string_and_reports_expected_type() {
        let value = Decimal::from_scaled(1_500_000_000);
        let serialized = serde_json::to_string(&value).unwrap();
        assert_eq!(serialized, "\"1.5\"");
        assert_eq!(serde_json::from_str::<Decimal>(&serialized).unwrap(), value);

        let error = serde_json::from_str::<Decimal>("null").unwrap_err();
        assert!(error.to_string().contains("invalid type"));
    }
}
