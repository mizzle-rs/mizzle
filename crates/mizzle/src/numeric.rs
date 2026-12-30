//! [`Numeric`]: the value of a `numeric` column, an exact decimal held as
//! text, and its conversion to and from Postgres's binary form.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

use crate::{FromValue, FromValueError, IntoValue, SqlType, Value, ValueRef};

/// The value of a `numeric` column: an exact decimal, held as the text
/// Postgres prints for it, as Drizzle's default `string` mode does.
///
/// Parse it from text. The text is kept digit for digit, so `1.50` and
/// `1.5` are different values, as they are when Postgres prints them. A
/// column with a scale (`numeric(10, 2)`) rounds on insert, so a value may
/// read back with other digits. `NaN`, `Infinity` and `-Infinity` are
/// values too.
///
/// A decimal type of another crate converts through the text:
/// `numeric.as_str().parse::<rust_decimal::Decimal>()`, and
/// `decimal.to_string().parse::<Numeric>()` the other way.
///
/// ```
/// use mizzle::{IntoValue, Numeric, Value};
///
/// let price: Numeric = "10.990".parse()?;
/// assert_eq!(price.as_str(), "10.990");
/// assert_eq!(price.clone().into_value(), Value::Numeric(price));
///
/// let normalized: Numeric = "+007.5".parse()?;
/// assert_eq!(normalized.to_string(), "7.5");
/// # Ok::<(), mizzle::ParseNumericError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Numeric(String);

/// Why a text is not a [`Numeric`].
///
/// ```
/// use mizzle::{Numeric, ParseNumericError};
///
/// let error = "1e5".parse::<Numeric>().unwrap_err();
/// assert_eq!(error, ParseNumericError::NotADecimal("1e5".to_owned()));
/// assert_eq!(error.to_string(), "`1e5` is not a decimal number");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ParseNumericError {
    /// The text is not digits with an optional sign and decimal point, nor
    /// `NaN` or `Infinity`. Exponents (`1e5`) are not accepted.
    #[error("`{0}` is not a decimal number")]
    NotADecimal(String),
    /// More digits than Postgres's binary form carries: at most 16383
    /// after the point, and about 131000 in all.
    #[error("too many digits for a Postgres `numeric`")]
    TooManyDigits,
}

/// The most digits after the point Postgres's `numeric` keeps.
const MAX_FRACTION_DIGITS: usize = 16_383;

// The sign field of the binary form (Postgres's `numeric.c`).
const SIGN_POSITIVE: u16 = 0x0000;
const SIGN_NEGATIVE: u16 = 0x4000;
const SIGN_NAN: u16 = 0xC000;
const SIGN_INFINITY: u16 = 0xD000;
const SIGN_NEGATIVE_INFINITY: u16 = 0xF000;

impl FromStr for Numeric {
    type Err = ParseNumericError;

    /// Accepts an optional sign, digits and an optional decimal point
    /// (`-12.50`, `.5`, `5.`), and `NaN`, `Infinity`, `-Infinity` in any
    /// case. Leading zeros and `+` are dropped, and zero has no sign.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (negative, unsigned) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        if text.eq_ignore_ascii_case("nan") {
            return Ok(Numeric("NaN".to_owned()));
        }
        if unsigned.eq_ignore_ascii_case("infinity") {
            let infinity = if negative { "-Infinity" } else { "Infinity" };
            return Ok(Numeric(infinity.to_owned()));
        }

        let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let is_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if (integer.is_empty() && fraction.is_empty())
            || !is_digits(integer)
            || !is_digits(fraction)
        {
            return Err(ParseNumericError::NotADecimal(text.to_owned()));
        }
        let integer = integer.trim_start_matches('0');
        let digit_groups = integer.len().div_ceil(4) + fraction.len().div_ceil(4);
        if fraction.len() > MAX_FRACTION_DIGITS || digit_groups > i16::MAX as usize {
            return Err(ParseNumericError::TooManyDigits);
        }

        let is_zero = integer.is_empty() && fraction.bytes().all(|byte| byte == b'0');
        let mut canonical = String::with_capacity(text.len() + 1);
        if negative && !is_zero {
            canonical.push('-');
        }
        canonical.push_str(if integer.is_empty() { "0" } else { integer });
        if !fraction.is_empty() {
            canonical.push('.');
            canonical.push_str(fraction);
        }
        Ok(Numeric(canonical))
    }
}

impl Numeric {
    /// The decimal as text, as Postgres prints it.
    ///
    /// ```
    /// let price: mizzle::Numeric = ".50".parse()?;
    /// assert_eq!(price.as_str(), "0.50");
    /// # Ok::<(), mizzle::ParseNumericError>(())
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The value in Postgres's binary form, for drivers: a header of digit
    /// count, weight, sign and display scale, then base-10000 digit groups,
    /// each field a big-endian 16-bit integer.
    ///
    /// ```
    /// let price: mizzle::Numeric = "10.99".parse()?;
    /// // 2 groups, weight 0, positive, 2 digits after the point: 10 and 9900.
    /// assert_eq!(price.to_binary(), [0, 2, 0, 0, 0, 0, 0, 2, 0, 10, 0x26, 0xac]);
    /// # Ok::<(), mizzle::ParseNumericError>(())
    /// ```
    #[must_use]
    pub fn to_binary(&self) -> Vec<u8> {
        let (mut sign, unsigned) = match self.0.as_str() {
            "NaN" => return binary(SIGN_NAN, 0, 0, &[]),
            "Infinity" => return binary(SIGN_INFINITY, 0, 0, &[]),
            "-Infinity" => return binary(SIGN_NEGATIVE_INFINITY, 0, 0, &[]),
            text => match text.strip_prefix('-') {
                Some(rest) => (SIGN_NEGATIVE, rest),
                None => (SIGN_POSITIVE, text),
            },
        };
        let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));

        // Groups of four digits counted from the point: the integer part is
        // padded with zeros on the left, the fraction on the right.
        let integer_padding = (4 - integer.len() % 4) % 4;
        let fraction_padding = (4 - fraction.len() % 4) % 4;
        let padded =
            "0".repeat(integer_padding) + integer + fraction + &"0".repeat(fraction_padding);
        let mut groups: Vec<i16> = padded.as_bytes().chunks(4).map(group_value).collect();
        // The text always has an integer part, so there is at least one
        // integer group and the weight starts at 0 or more.
        let integer_groups = (integer_padding + integer.len()) / 4;
        let mut weight = integer_groups as i32 - 1;

        let leading_zeros = groups.iter().take_while(|group| **group == 0).count();
        groups.drain(..leading_zeros);
        weight -= leading_zeros as i32;
        while groups.last() == Some(&0) {
            groups.pop();
        }
        if groups.is_empty() {
            weight = 0;
            sign = SIGN_POSITIVE;
        }
        binary(sign, weight as i16, fraction.len() as u16, &groups)
    }

    /// Reads the binary form [`to_binary`](Numeric::to_binary) writes.
    fn from_binary(raw: &[u8]) -> Result<Self, FromValueError> {
        let malformed = || FromValueError::Invalid("malformed binary numeric".to_owned());
        let Some((header, digit_bytes)) = raw.split_first_chunk::<8>() else {
            return Err(malformed());
        };
        let [n0, n1, w0, w1, s0, s1, d0, d1] = *header;
        let digit_count = usize::try_from(i16::from_be_bytes([n0, n1])).map_err(|_| malformed())?;
        let weight = i32::from(i16::from_be_bytes([w0, w1]));
        let sign = u16::from_be_bytes([s0, s1]);
        let scale = usize::from(u16::from_be_bytes([d0, d1]));
        if digit_bytes.len() != digit_count * 2 {
            return Err(malformed());
        }
        let digits: Vec<i16> = digit_bytes
            .chunks_exact(2)
            .map(|pair| i16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        if digits.iter().any(|digit| !(0..=9999).contains(digit)) {
            return Err(malformed());
        }

        let mut text = String::new();
        match sign {
            SIGN_NAN => return Ok(Numeric("NaN".to_owned())),
            SIGN_INFINITY => return Ok(Numeric("Infinity".to_owned())),
            SIGN_NEGATIVE_INFINITY => return Ok(Numeric("-Infinity".to_owned())),
            SIGN_NEGATIVE if digits.iter().any(|digit| *digit != 0) => text.push('-'),
            SIGN_POSITIVE | SIGN_NEGATIVE => {}
            _ => return Err(malformed()),
        }
        // Group `k` is worth `digits[k] * 10000^(weight - k)`. Groups past
        // either end are zero.
        let digit = |k: i32| {
            usize::try_from(k)
                .ok()
                .and_then(|k| digits.get(k).copied())
                .unwrap_or(0)
        };
        if weight < 0 {
            text.push('0');
        } else {
            text.push_str(&digit(0).to_string());
            for k in 1..=weight {
                push_group(&mut text, digit(k));
            }
        }
        if scale > 0 {
            text.push('.');
            let fraction_start = text.len();
            let mut k = weight + 1;
            while text.len() - fraction_start < scale {
                push_group(&mut text, digit(k));
                k += 1;
            }
            text.truncate(fraction_start + scale);
        }
        Ok(Numeric(text))
    }
}

/// The binary form: the header, then the digit groups.
fn binary(sign: u16, weight: i16, scale: u16, groups: &[i16]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + 2 * groups.len());
    bytes.extend_from_slice(&(groups.len() as i16).to_be_bytes());
    bytes.extend_from_slice(&weight.to_be_bytes());
    bytes.extend_from_slice(&sign.to_be_bytes());
    bytes.extend_from_slice(&scale.to_be_bytes());
    for group in groups {
        bytes.extend_from_slice(&group.to_be_bytes());
    }
    bytes
}

/// The value of four ASCII digits.
fn group_value(digits: &[u8]) -> i16 {
    digits
        .iter()
        .fold(0, |value, digit| value * 10 + i16::from(digit - b'0'))
}

/// Appends a digit group as four digits, with leading zeros.
fn push_group(text: &mut String, group: i16) {
    for divisor in [1000, 100, 10, 1] {
        let digit = (group / divisor % 10) as u8;
        text.push(char::from(b'0' + digit));
    }
}

impl fmt::Display for Numeric {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl IntoValue for Numeric {
    const SQL_TYPE: Option<SqlType> = Some(SqlType::new("numeric"));

    fn into_value(self) -> Value {
        Value::Numeric(self)
    }
}

impl FromValue for Numeric {
    type Nullable = Option<Self>;

    fn from_value(value: ValueRef<'_>) -> Result<Self, FromValueError> {
        match value {
            ValueRef::Numeric(raw) => Numeric::from_binary(raw),
            other => Err(FromValueError::wrong_type("numeric", other)),
        }
    }
}
