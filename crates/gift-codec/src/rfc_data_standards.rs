// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Pure safe-Rust (`#![forbid(unsafe_code)]`), zero-panic, zero-indexing implementations of
//! four canonical data interchange standards:
//! - RFC 3339 / ISO 8601 UTC Civil DateTime (`Rfc3339Timestamp`, Howard Hinnant civil math)
//! - RFC 4648 Base32 (`base32_encode`, `base32_decode`)
//! - ULID 128-bit Lexicographically Sortable Identifiers (`Ulid`, Crockford Base32)
//! - RFC 9562 UUIDv4 & UUIDv8 (`UuidV4`, `UuidV8`, canonical lowercase `8-4-4-4-12`)

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write as _};
use std::str::FromStr;

/// Maximum 48-bit millisecond timestamp representable in a ULID (`2^48 - 1`).
pub const MAX_ULID_TIMESTAMP_MS: u64 = (1u64 << 48) - 1;

const RFC4648_BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const CROCKFORD_BASE32_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LOWER_HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
const NANOS_PER_SEC: u32 = 1_000_000_000;
const SECS_PER_DAY: i64 = 86_400;

/// Unified error type for RFC 3339, RFC 4648 Base32, ULID, and RFC 9562 UUIDv4/v8 codecs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataStandardError {
    /// Civil date/time field is out of valid Gregorian/UTC range.
    InvalidDateTime(&'static str),
    /// RFC 3339 timestamp string is malformed.
    InvalidRfc3339Format(&'static str),
    /// RFC 4648 Base32 input has invalid length, alphabet character, padding, or non-zero trailing bits.
    InvalidBase32(&'static str),
    /// ULID timestamp exceeds 48 bits or Crockford encoding is malformed/overflowing.
    InvalidUlid(&'static str),
    /// UUID string or raw bytes fail canonical format, version nibble, or RFC 4122 variant checks.
    InvalidUuid(&'static str),
    /// ISO 8601 duration string is empty, malformed, out-of-order, or overflows u32.
    InvalidIso8601Duration(&'static str),
    /// RFC 9557 IXDTF timestamp or suffix tag is malformed.
    InvalidIxdtfFormat(&'static str),
}

impl fmt::Display for DataStandardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDateTime(msg) => write!(f, "invalid UTC civil datetime: {msg}"),
            Self::InvalidRfc3339Format(msg) => write!(f, "invalid RFC 3339 UTC timestamp: {msg}"),
            Self::InvalidBase32(msg) => write!(f, "invalid RFC 4648 Base32 input: {msg}"),
            Self::InvalidUlid(msg) => write!(f, "invalid ULID: {msg}"),
            Self::InvalidUuid(msg) => write!(f, "invalid RFC 9562 UUID: {msg}"),
            Self::InvalidIso8601Duration(msg) => write!(f, "invalid ISO 8601 duration: {msg}"),
            Self::InvalidIxdtfFormat(msg) => write!(f, "invalid RFC 9557 IXDTF timestamp: {msg}"),
        }
    }
}

impl Error for DataStandardError {}

// ============================================================================
// 1. RFC 3339 / ISO 8601 UTC Civil DateTime (Howard Hinnant Exact Civil Math)
// ============================================================================

/// Returns `true` iff `year` is a Gregorian leap year.
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns the number of days in `month` (`1..=12`) for Gregorian `year`, or `0` if invalid.
pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant's exact Gregorian civil date to days since `1970-01-01`.
pub const fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = (year as i64) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Howard Hinnant's exact days since `1970-01-01` to Gregorian civil `(year, month, day)`.
pub const fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let shifted = z + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let doe = shifted - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u8, d as u8)
}

/// RFC 3339 / ISO 8601 UTC civil timestamp with nanosecond precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rfc3339Timestamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub nanos: u32,
}

impl Rfc3339Timestamp {
    /// Validates all civil date and UTC time fields (including exact leap-year calendar rules).
    pub const fn validate(&self) -> Result<(), DataStandardError> {
        if self.year < 0 || self.year > 9_999 {
            return Err(DataStandardError::InvalidDateTime(
                "year must be in 0000..=9999",
            ));
        }
        if self.month < 1 || self.month > 12 {
            return Err(DataStandardError::InvalidDateTime(
                "month must be in 1..=12",
            ));
        }
        let max_day = days_in_month(self.year, self.month);
        if self.day < 1 || self.day > max_day {
            return Err(DataStandardError::InvalidDateTime(
                "day is out of range for given year and month",
            ));
        }
        if self.hour > 23 {
            return Err(DataStandardError::InvalidDateTime("hour must be in 0..=23"));
        }
        if self.minute > 59 {
            return Err(DataStandardError::InvalidDateTime(
                "minute must be in 0..=59",
            ));
        }
        if self.second > 59 {
            return Err(DataStandardError::InvalidDateTime(
                "second must be in 0..=59",
            ));
        }
        if self.nanos >= NANOS_PER_SEC {
            return Err(DataStandardError::InvalidDateTime(
                "nanos must be < 1_000_000_000",
            ));
        }
        Ok(())
    }

    /// Converts Unix epoch seconds + nanoseconds to an [`Rfc3339Timestamp`] in UTC.
    pub fn from_unix_secs(unix_secs: i64, nanos: u32) -> Result<Self, DataStandardError> {
        if nanos >= NANOS_PER_SEC {
            return Err(DataStandardError::InvalidDateTime(
                "nanos must be < 1_000_000_000",
            ));
        }
        let days = unix_secs.div_euclid(SECS_PER_DAY);
        let sod = unix_secs.rem_euclid(SECS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let hour = (sod / 3_600) as u8;
        let minute = ((sod % 3_600) / 60) as u8;
        let second = (sod % 60) as u8;
        let ts = Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            nanos,
        };
        ts.validate()?;
        Ok(ts)
    }

    /// Converts this validated UTC civil timestamp to Unix epoch seconds.
    pub fn to_unix_secs(&self) -> Result<i64, DataStandardError> {
        self.validate()?;
        let days = days_from_civil(self.year, self.month, self.day);
        let secs = days
            .checked_mul(SECS_PER_DAY)
            .and_then(|d| d.checked_add(i64::from(self.hour) * 3_600))
            .and_then(|d| d.checked_add(i64::from(self.minute) * 60))
            .and_then(|d| d.checked_add(i64::from(self.second)))
            .ok_or(DataStandardError::InvalidDateTime(
                "unix seconds overflowed i64",
            ))?;
        Ok(secs)
    }

    /// Parses a strict RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SS[.frac]Z`).
    pub fn parse_utc(input: &str) -> Result<Self, DataStandardError> {
        let bytes = input.as_bytes();
        if bytes.len() < 20 {
            return Err(DataStandardError::InvalidRfc3339Format(
                "timestamp shorter than 20 bytes",
            ));
        }
        let sep_t = bytes.get(10).copied();
        let is_valid_seps = bytes.get(4) == Some(&b'-')
            && bytes.get(7) == Some(&b'-')
            && (sep_t == Some(b'T') || sep_t == Some(b't'))
            && bytes.get(13) == Some(&b':')
            && bytes.get(16) == Some(&b':');
        if !is_valid_seps {
            return Err(DataStandardError::InvalidRfc3339Format(
                "expected YYYY-MM-DDTHH:MM:SS...Z separators",
            ));
        }

        let year = parse_ascii_digits(bytes, 0, 4)? as i32;
        let month = parse_ascii_digits(bytes, 5, 2)? as u8;
        let day = parse_ascii_digits(bytes, 8, 2)? as u8;
        let hour = parse_ascii_digits(bytes, 11, 2)? as u8;
        let minute = parse_ascii_digits(bytes, 14, 2)? as u8;
        let second = parse_ascii_digits(bytes, 17, 2)? as u8;

        let last_byte = bytes.last().copied();
        if last_byte != Some(b'Z') && last_byte != Some(b'z') {
            return Err(DataStandardError::InvalidRfc3339Format(
                "UTC timestamp must end with 'Z'",
            ));
        }

        let nanos = if bytes.len() == 20 {
            0
        } else {
            if bytes.get(19) != Some(&b'.') {
                return Err(DataStandardError::InvalidRfc3339Format(
                    "expected '.' before fractional seconds",
                ));
            }
            let frac_len = bytes.len().saturating_sub(21);
            if frac_len == 0 || frac_len > 9 {
                return Err(DataStandardError::InvalidRfc3339Format(
                    "fractional seconds must contain 1..=9 digits",
                ));
            }
            let raw_frac = parse_ascii_digits(bytes, 20, frac_len)?;
            let mut scale: u32 = 1;
            for _ in 0..(9 - frac_len) {
                scale *= 10;
            }
            raw_frac.saturating_mul(scale)
        };

        let ts = Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            nanos,
        };
        ts.validate()?;
        Ok(ts)
    }

    /// Formats this timestamp as canonical RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SS[.frac]Z`).
    pub fn format_utc(&self) -> Result<String, DataStandardError> {
        self.validate()?;
        let mut out = String::with_capacity(30);
        let _ = write!(
            out,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        );
        if self.nanos > 0 {
            let mut frac = format!("{:09}", self.nanos);
            while frac.ends_with('0') {
                frac.pop();
            }
            out.push('.');
            out.push_str(&frac);
        }
        out.push('Z');
        Ok(out)
    }
}

fn parse_ascii_digits(bytes: &[u8], start: usize, len: usize) -> Result<u32, DataStandardError> {
    let mut acc: u32 = 0;
    for offset in 0..len {
        let b =
            bytes
                .get(start + offset)
                .copied()
                .ok_or(DataStandardError::InvalidRfc3339Format(
                    "unexpected end of timestamp",
                ))?;
        if !b.is_ascii_digit() {
            return Err(DataStandardError::InvalidRfc3339Format(
                "expected ASCII decimal digit",
            ));
        }
        acc = acc.saturating_mul(10).saturating_add(u32::from(b - b'0'));
    }
    Ok(acc)
}

// ============================================================================
// 1b. RFC 3339 Offset Timestamps, ISO 8601 Durations, and RFC 9557 IXDTF
// ============================================================================

const MAX_OFFSET_MINUTES: i16 = 23 * 60 + 59;

/// RFC 3339 timestamp with explicit UTC offset (`Z`, `+HH:MM`, `-HH:MM`, or `-00:00`).
///
/// `utc` is normalized to UTC (`local_wall_clock - offset_minutes`).
/// When the input carries RFC 3339 `-00:00` (unknown local offset),
/// `offset_minutes == 0` and `unknown_local_offset == true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rfc3339OffsetTimestamp {
    pub utc: Rfc3339Timestamp,
    pub offset_minutes: i16,
    pub unknown_local_offset: bool,
}

impl Rfc3339OffsetTimestamp {
    /// Parses an RFC 3339 timestamp with `Z`/`z`, `+HH:MM`, `-HH:MM`, or `-00:00` offset,
    /// converting the local wall clock + offset to normalized `utc`.
    pub fn parse(input: &str) -> Result<Self, DataStandardError> {
        let bytes = input.as_bytes();
        if bytes.len() < 20 {
            return Err(DataStandardError::InvalidRfc3339Format(
                "timestamp shorter than 20 bytes",
            ));
        }
        let sep_t = bytes.get(10).copied();
        let is_valid_seps = bytes.get(4) == Some(&b'-')
            && bytes.get(7) == Some(&b'-')
            && (sep_t == Some(b'T') || sep_t == Some(b't'))
            && bytes.get(13) == Some(&b':')
            && bytes.get(16) == Some(&b':');
        if !is_valid_seps {
            return Err(DataStandardError::InvalidRfc3339Format(
                "expected YYYY-MM-DDTHH:MM:SS separators",
            ));
        }

        let year = parse_ascii_digits(bytes, 0, 4)? as i32;
        let month = parse_ascii_digits(bytes, 5, 2)? as u8;
        let day = parse_ascii_digits(bytes, 8, 2)? as u8;
        let hour = parse_ascii_digits(bytes, 11, 2)? as u8;
        let minute = parse_ascii_digits(bytes, 14, 2)? as u8;
        let second = parse_ascii_digits(bytes, 17, 2)? as u8;

        let mut pos: usize = 19;
        let nanos = if bytes.get(pos) == Some(&b'.') {
            pos += 1;
            let frac_start = pos;
            while let Some(&b) = bytes.get(pos) {
                if b.is_ascii_digit() {
                    pos += 1;
                } else {
                    break;
                }
            }
            let frac_len = pos.saturating_sub(frac_start);
            if frac_len == 0 || frac_len > 9 {
                return Err(DataStandardError::InvalidRfc3339Format(
                    "fractional seconds must contain 1..=9 digits",
                ));
            }
            let raw_frac = parse_ascii_digits(bytes, frac_start, frac_len)?;
            let mut scale: u32 = 1;
            for _ in 0..(9 - frac_len) {
                scale *= 10;
            }
            raw_frac.saturating_mul(scale)
        } else {
            0
        };

        let local = Rfc3339Timestamp {
            year,
            month,
            day,
            hour,
            minute,
            second,
            nanos,
        };
        local.validate()?;

        let tz = bytes
            .get(pos..)
            .ok_or(DataStandardError::InvalidRfc3339Format(
                "missing timezone offset",
            ))?;

        let (offset_minutes, unknown_local_offset) = match tz {
            [b'Z'] | [b'z'] => (0i16, false),
            [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
                let off_h = parse_ascii_digits(tz, 1, 2)?;
                let off_m = parse_ascii_digits(tz, 4, 2)?;
                if off_h > 23 || off_m > 59 {
                    return Err(DataStandardError::InvalidRfc3339Format(
                        "timezone offset hours must be 00..=23 and minutes 00..=59",
                    ));
                }
                let abs_mins = (off_h * 60 + off_m) as i16;
                if *sign == b'-' {
                    if abs_mins == 0 {
                        (0i16, true)
                    } else {
                        (-abs_mins, false)
                    }
                } else {
                    (abs_mins, false)
                }
            }
            _ => {
                return Err(DataStandardError::InvalidRfc3339Format(
                    "expected 'Z' or '±HH:MM' timezone offset",
                ));
            }
        };

        let local_secs = local.to_unix_secs()?;
        let offset_secs = i64::from(offset_minutes) * 60;
        let utc_secs =
            local_secs
                .checked_sub(offset_secs)
                .ok_or(DataStandardError::InvalidDateTime(
                    "UTC normalization overflowed i64",
                ))?;
        let utc = Rfc3339Timestamp::from_unix_secs(utc_secs, nanos)?;

        Ok(Self {
            utc,
            offset_minutes,
            unknown_local_offset,
        })
    }

    /// Formats this timestamp in canonical RFC 3339 form preserving its offset (`Z`, `-00:00`, or `±HH:MM`).
    pub fn format(&self) -> Result<String, DataStandardError> {
        self.utc.validate()?;
        if self.offset_minutes < -MAX_OFFSET_MINUTES || self.offset_minutes > MAX_OFFSET_MINUTES {
            return Err(DataStandardError::InvalidRfc3339Format(
                "offset_minutes out of -1439..=1439 range",
            ));
        }
        if self.unknown_local_offset && self.offset_minutes != 0 {
            return Err(DataStandardError::InvalidRfc3339Format(
                "unknown_local_offset requires offset_minutes == 0",
            ));
        }

        let utc_secs = self.utc.to_unix_secs()?;
        let offset_secs = i64::from(self.offset_minutes) * 60;
        let local_secs =
            utc_secs
                .checked_add(offset_secs)
                .ok_or(DataStandardError::InvalidDateTime(
                    "local wall-clock conversion overflowed i64",
                ))?;
        let local = Rfc3339Timestamp::from_unix_secs(local_secs, self.utc.nanos)?;

        let mut out = String::with_capacity(35);
        let _ = write!(
            out,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            local.year, local.month, local.day, local.hour, local.minute, local.second
        );
        if local.nanos > 0 {
            let mut frac = format!("{:09}", local.nanos);
            while frac.ends_with('0') {
                frac.pop();
            }
            out.push('.');
            out.push_str(&frac);
        }
        if self.unknown_local_offset {
            out.push_str("-00:00");
        } else if self.offset_minutes == 0 {
            out.push('Z');
        } else {
            let sign = if self.offset_minutes < 0 { '-' } else { '+' };
            let abs = self.offset_minutes.unsigned_abs();
            let hh = abs / 60;
            let mm = abs % 60;
            let _ = write!(out, "{sign}{hh:02}:{mm:02}");
        }
        Ok(out)
    }
}

impl fmt::Display for Rfc3339OffsetTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.format() {
            Ok(s) => f.write_str(&s),
            Err(_) => Err(fmt::Error),
        }
    }
}

impl FromStr for Rfc3339OffsetTimestamp {
    type Err = DataStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// ISO 8601 duration (`[±]P[nY][nM][nW][nD][T[nH][nM][n[.frac]S]]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Iso8601Duration {
    pub negative: bool,
    pub years: u32,
    pub months: u32,
    pub weeks: u32,
    pub days: u32,
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
    pub nanos: u32,
}

impl Iso8601Duration {
    /// Strictly parses an ISO 8601 duration string, rejecting empty `"P"`, `"PT"`,
    /// duplicate/out-of-order designators, and integer overflows.
    pub fn parse(input: &str) -> Result<Self, DataStandardError> {
        let bytes = input.as_bytes();
        let mut pos: usize = 0;

        let negative = match bytes.get(pos).copied() {
            Some(b'-') => {
                pos += 1;
                true
            }
            Some(b'+') => {
                pos += 1;
                false
            }
            Some(_) => false,
            None => {
                return Err(DataStandardError::InvalidIso8601Duration(
                    "duration string is empty",
                ));
            }
        };

        if bytes.get(pos) != Some(&b'P') {
            return Err(DataStandardError::InvalidIso8601Duration(
                "duration must start with 'P'",
            ));
        }
        pos += 1;

        let mut dur = Self {
            negative,
            ..Self::default()
        };
        let mut in_time = false;
        let mut seen_any = false;
        let mut seen_time = false;
        let mut last_rank: u8 = 0;

        while let Some(&b) = bytes.get(pos) {
            if b == b'T' {
                if in_time {
                    return Err(DataStandardError::InvalidIso8601Duration(
                        "duplicate 'T' time designator",
                    ));
                }
                in_time = true;
                pos += 1;
                continue;
            }

            if !b.is_ascii_digit() {
                return Err(DataStandardError::InvalidIso8601Duration(
                    "expected ASCII digit in duration component",
                ));
            }

            let mut value: u32 = 0;
            while let Some(&d) = bytes.get(pos) {
                if d.is_ascii_digit() {
                    value = value
                        .checked_mul(10)
                        .and_then(|v| v.checked_add(u32::from(d - b'0')))
                        .ok_or(DataStandardError::InvalidIso8601Duration(
                            "duration component overflowed u32",
                        ))?;
                    pos += 1;
                } else {
                    break;
                }
            }

            let mut frac_nanos: u32 = 0;
            let mut has_frac = false;
            if matches!(bytes.get(pos), Some(&b'.') | Some(&b',')) {
                if !in_time {
                    return Err(DataStandardError::InvalidIso8601Duration(
                        "fractional value is only permitted on seconds",
                    ));
                }
                has_frac = true;
                pos += 1;
                let frac_start = pos;
                while let Some(&d) = bytes.get(pos) {
                    if d.is_ascii_digit() {
                        pos += 1;
                    } else {
                        break;
                    }
                }
                let frac_len = pos.saturating_sub(frac_start);
                if frac_len == 0 || frac_len > 9 {
                    return Err(DataStandardError::InvalidIso8601Duration(
                        "fractional seconds must contain 1..=9 digits",
                    ));
                }
                let mut raw_frac: u32 = 0;
                for offset in 0..frac_len {
                    let digit = bytes.get(frac_start + offset).copied().ok_or(
                        DataStandardError::InvalidIso8601Duration("unexpected end of fraction"),
                    )?;
                    raw_frac = raw_frac
                        .saturating_mul(10)
                        .saturating_add(u32::from(digit - b'0'));
                }
                let mut scale: u32 = 1;
                for _ in 0..(9 - frac_len) {
                    scale *= 10;
                }
                frac_nanos = raw_frac.saturating_mul(scale);
            }

            let unit = bytes
                .get(pos)
                .copied()
                .ok_or(DataStandardError::InvalidIso8601Duration(
                    "missing unit designator",
                ))?;
            pos += 1;

            let rank: u8 = if !in_time {
                match unit {
                    b'Y' => {
                        dur.years = value;
                        1
                    }
                    b'M' => {
                        dur.months = value;
                        2
                    }
                    b'W' => {
                        dur.weeks = value;
                        3
                    }
                    b'D' => {
                        dur.days = value;
                        4
                    }
                    _ => {
                        return Err(DataStandardError::InvalidIso8601Duration(
                            "invalid date unit designator (expected Y, M, W, or D)",
                        ));
                    }
                }
            } else {
                seen_time = true;
                match unit {
                    b'H' if !has_frac => {
                        dur.hours = value;
                        5
                    }
                    b'M' if !has_frac => {
                        dur.minutes = value;
                        6
                    }
                    b'S' => {
                        dur.seconds = value;
                        dur.nanos = frac_nanos;
                        7
                    }
                    _ => {
                        return Err(DataStandardError::InvalidIso8601Duration(
                            "invalid time unit designator (expected H, M, or S)",
                        ));
                    }
                }
            };

            if rank <= last_rank {
                return Err(DataStandardError::InvalidIso8601Duration(
                    "duplicate or out-of-order duration unit designator",
                ));
            }
            last_rank = rank;
            seen_any = true;
        }

        if !seen_any {
            return Err(DataStandardError::InvalidIso8601Duration(
                "duration must contain at least one component",
            ));
        }
        if in_time && !seen_time {
            return Err(DataStandardError::InvalidIso8601Duration(
                "time designator 'T' must be followed by at least one time component",
            ));
        }

        Ok(dur)
    }
}

impl fmt::Display for Iso8601Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_char('-')?;
        }
        f.write_char('P')?;
        let has_date = self.years > 0 || self.months > 0 || self.weeks > 0 || self.days > 0;
        let has_time = self.hours > 0 || self.minutes > 0 || self.seconds > 0 || self.nanos > 0;
        if !has_date && !has_time {
            return f.write_str("T0S");
        }
        if self.years > 0 {
            write!(f, "{}Y", self.years)?;
        }
        if self.months > 0 {
            write!(f, "{}M", self.months)?;
        }
        if self.weeks > 0 {
            write!(f, "{}W", self.weeks)?;
        }
        if self.days > 0 {
            write!(f, "{}D", self.days)?;
        }
        if has_time {
            f.write_char('T')?;
            if self.hours > 0 {
                write!(f, "{}H", self.hours)?;
            }
            if self.minutes > 0 {
                write!(f, "{}M", self.minutes)?;
            }
            if self.seconds > 0 || self.nanos > 0 {
                if self.nanos == 0 {
                    write!(f, "{}S", self.seconds)?;
                } else {
                    let clamped = self.nanos.min(NANOS_PER_SEC - 1);
                    let mut frac = format!("{clamped:09}");
                    while frac.ends_with('0') {
                        frac.pop();
                    }
                    write!(f, "{}.{}S", self.seconds, frac)?;
                }
            }
        }
        Ok(())
    }
}

impl FromStr for Iso8601Duration {
    type Err = DataStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// RFC 9557 Internet Extended Date/Time Format (IXDTF) timestamp with optional
/// `[TimeZone]` annotation and sorted `[key=value]` suffix extension tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IxdtfTimestamp {
    pub timestamp: Rfc3339OffsetTimestamp,
    pub time_zone: Option<String>,
    pub extensions: BTreeMap<String, String>,
}

fn is_valid_ixdtf_tz(tz: &str) -> bool {
    if tz.is_empty() || tz.starts_with('/') || tz.ends_with('/') || tz.contains("..") {
        return false;
    }
    tz.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+' | b':' | b'.'))
}

fn is_valid_ixdtf_ext_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && first != b'_' {
        return false;
    }
    bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn is_valid_ixdtf_ext_val(val: &str) -> bool {
    if val.is_empty() || val.starts_with('-') || val.ends_with('-') || val.contains("--") {
        return false;
    }
    val.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl IxdtfTimestamp {
    /// Parses an RFC 9557 IXDTF string (`<RFC3339>[!TimeZone][!key=val]...`).
    pub fn parse(input: &str) -> Result<Self, DataStandardError> {
        let (ts_part, mut rest) = match input.find('[') {
            Some(idx) => {
                let head = input
                    .get(..idx)
                    .ok_or(DataStandardError::InvalidIxdtfFormat(
                        "invalid bracket split",
                    ))?;
                let tail = input
                    .get(idx..)
                    .ok_or(DataStandardError::InvalidIxdtfFormat(
                        "invalid bracket tail",
                    ))?;
                (head, tail)
            }
            None => (input, ""),
        };

        let timestamp = Rfc3339OffsetTimestamp::parse(ts_part)?;
        let mut time_zone: Option<String> = None;
        let mut extensions: BTreeMap<String, String> = BTreeMap::new();

        while !rest.is_empty() {
            let after_open =
                rest.strip_prefix('[')
                    .ok_or(DataStandardError::InvalidIxdtfFormat(
                        "expected '[' for IXDTF suffix tag",
                    ))?;
            let Some((raw_inner, after_close)) = after_open.split_once(']') else {
                return Err(DataStandardError::InvalidIxdtfFormat(
                    "unterminated '[' in IXDTF suffix tag",
                ));
            };
            rest = after_close;

            if raw_inner.is_empty() || raw_inner.contains('[') {
                return Err(DataStandardError::InvalidIxdtfFormat(
                    "empty or nested IXDTF suffix tag",
                ));
            }
            let body = raw_inner.strip_prefix('!').unwrap_or(raw_inner);
            if body.is_empty() {
                return Err(DataStandardError::InvalidIxdtfFormat(
                    "empty IXDTF critical suffix tag",
                ));
            }

            if let Some((key, val)) = body.split_once('=') {
                if !is_valid_ixdtf_ext_key(key) {
                    return Err(DataStandardError::InvalidIxdtfFormat(
                        "invalid IXDTF extension key",
                    ));
                }
                if !is_valid_ixdtf_ext_val(val) {
                    return Err(DataStandardError::InvalidIxdtfFormat(
                        "invalid IXDTF extension value",
                    ));
                }
                if extensions.contains_key(key) {
                    return Err(DataStandardError::InvalidIxdtfFormat(
                        "duplicate IXDTF extension key",
                    ));
                }
                extensions.insert(key.to_string(), val.to_string());
            } else {
                if time_zone.is_some() {
                    return Err(DataStandardError::InvalidIxdtfFormat(
                        "duplicate IXDTF time-zone suffix",
                    ));
                }
                if !extensions.is_empty() {
                    return Err(DataStandardError::InvalidIxdtfFormat(
                        "IXDTF time-zone suffix must precede extension tags",
                    ));
                }
                if !is_valid_ixdtf_tz(body) {
                    return Err(DataStandardError::InvalidIxdtfFormat(
                        "invalid IXDTF time-zone identifier",
                    ));
                }
                time_zone = Some(body.to_string());
            }
        }

        Ok(Self {
            timestamp,
            time_zone,
            extensions,
        })
    }

    /// Formats this IXDTF timestamp in canonical RFC 9557 form with sorted extension tags.
    pub fn format(&self) -> Result<String, DataStandardError> {
        let mut out = self.timestamp.format()?;
        if let Some(tz) = &self.time_zone {
            if !is_valid_ixdtf_tz(tz) {
                return Err(DataStandardError::InvalidIxdtfFormat(
                    "invalid IXDTF time-zone identifier",
                ));
            }
            let _ = write!(out, "[{tz}]");
        }
        for (key, val) in &self.extensions {
            if !is_valid_ixdtf_ext_key(key) || !is_valid_ixdtf_ext_val(val) {
                return Err(DataStandardError::InvalidIxdtfFormat(
                    "invalid IXDTF extension entry",
                ));
            }
            let _ = write!(out, "[{key}={val}]");
        }
        Ok(out)
    }
}

impl fmt::Display for IxdtfTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.format() {
            Ok(s) => f.write_str(&s),
            Err(_) => Err(fmt::Error),
        }
    }
}

impl FromStr for IxdtfTimestamp {
    type Err = DataStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

// ============================================================================
// 2. RFC 4648 Base32 (Standard Alphabet with '=' Padding)
// ============================================================================

#[inline]
fn base32_char(idx: u8) -> char {
    RFC4648_BASE32_ALPHABET
        .get(usize::from(idx))
        .copied()
        .unwrap_or(b'A') as char
}

#[inline]
fn decode_base32_byte(b: u8) -> Result<u8, DataStandardError> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'2'..=b'7' => Ok(b - b'2' + 26),
        _ => Err(DataStandardError::InvalidBase32(
            "character outside RFC 4648 Base32 alphabet",
        )),
    }
}

/// Encodes arbitrary bytes into padded RFC 4648 Section 6 Base32.
pub fn base32_encode(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let out_len = input.len().div_ceil(5).saturating_mul(8);
    let mut out = String::with_capacity(out_len);
    for chunk in input.chunks(5) {
        match *chunk {
            [b0, b1, b2, b3, b4] => {
                out.push(base32_char(b0 >> 3));
                out.push(base32_char(((b0 & 0x07) << 2) | (b1 >> 6)));
                out.push(base32_char((b1 >> 1) & 0x1F));
                out.push(base32_char(((b1 & 0x01) << 4) | (b2 >> 4)));
                out.push(base32_char(((b2 & 0x0F) << 1) | (b3 >> 7)));
                out.push(base32_char((b3 >> 2) & 0x1F));
                out.push(base32_char(((b3 & 0x03) << 3) | (b4 >> 5)));
                out.push(base32_char(b4 & 0x1F));
            }
            [b0, b1, b2, b3] => {
                out.push(base32_char(b0 >> 3));
                out.push(base32_char(((b0 & 0x07) << 2) | (b1 >> 6)));
                out.push(base32_char((b1 >> 1) & 0x1F));
                out.push(base32_char(((b1 & 0x01) << 4) | (b2 >> 4)));
                out.push(base32_char(((b2 & 0x0F) << 1) | (b3 >> 7)));
                out.push(base32_char((b3 >> 2) & 0x1F));
                out.push(base32_char((b3 & 0x03) << 3));
                out.push('=');
            }
            [b0, b1, b2] => {
                out.push(base32_char(b0 >> 3));
                out.push(base32_char(((b0 & 0x07) << 2) | (b1 >> 6)));
                out.push(base32_char((b1 >> 1) & 0x1F));
                out.push(base32_char(((b1 & 0x01) << 4) | (b2 >> 4)));
                out.push(base32_char((b2 & 0x0F) << 1));
                out.push_str("===");
            }
            [b0, b1] => {
                out.push(base32_char(b0 >> 3));
                out.push(base32_char(((b0 & 0x07) << 2) | (b1 >> 6)));
                out.push(base32_char((b1 >> 1) & 0x1F));
                out.push(base32_char((b1 & 0x01) << 4));
                out.push_str("====");
            }
            [b0] => {
                out.push(base32_char(b0 >> 3));
                out.push(base32_char((b0 & 0x07) << 2));
                out.push_str("======");
            }
            _ => {}
        }
    }
    out
}

/// Strictly decodes padded RFC 4648 Section 6 Base32, enforcing canonical zero trailing bits.
pub fn base32_decode(input: &str) -> Result<Vec<u8>, DataStandardError> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(8) {
        return Err(DataStandardError::InvalidBase32(
            "padded Base32 length must be a multiple of 8",
        ));
    }
    let total_chunks = bytes.len() / 8;
    let mut out = Vec::with_capacity(total_chunks.saturating_mul(5));

    for (chunk_idx, chunk) in bytes.as_chunks::<8>().0.iter().enumerate() {
        let is_last = chunk_idx + 1 == total_chunks;
        let &[c0, c1, c2, c3, c4, c5, c6, c7] = chunk;
        let raw = [c0, c1, c2, c3, c4, c5, c6, c7];
        let mut pad_count: usize = 0;
        let mut saw_pad = false;
        for ch in raw {
            if ch == b'=' {
                saw_pad = true;
                pad_count += 1;
            } else if saw_pad {
                return Err(DataStandardError::InvalidBase32(
                    "non-padding character after '='",
                ));
            }
        }
        if pad_count > 0 && !is_last {
            return Err(DataStandardError::InvalidBase32(
                "padding '=' is only permitted in the final quantum",
            ));
        }

        match pad_count {
            0 => {
                let v0 = decode_base32_byte(c0)?;
                let v1 = decode_base32_byte(c1)?;
                let v2 = decode_base32_byte(c2)?;
                let v3 = decode_base32_byte(c3)?;
                let v4 = decode_base32_byte(c4)?;
                let v5 = decode_base32_byte(c5)?;
                let v6 = decode_base32_byte(c6)?;
                let v7 = decode_base32_byte(c7)?;
                out.push((v0 << 3) | (v1 >> 2));
                out.push((v1 << 6) | (v2 << 1) | (v3 >> 4));
                out.push((v3 << 4) | (v4 >> 1));
                out.push((v4 << 7) | (v5 << 2) | (v6 >> 3));
                out.push((v6 << 5) | v7);
            }
            1 => {
                let v0 = decode_base32_byte(c0)?;
                let v1 = decode_base32_byte(c1)?;
                let v2 = decode_base32_byte(c2)?;
                let v3 = decode_base32_byte(c3)?;
                let v4 = decode_base32_byte(c4)?;
                let v5 = decode_base32_byte(c5)?;
                let v6 = decode_base32_byte(c6)?;
                if (v6 & 0x07) != 0 {
                    return Err(DataStandardError::InvalidBase32(
                        "non-zero canonical trailing bits",
                    ));
                }
                out.push((v0 << 3) | (v1 >> 2));
                out.push((v1 << 6) | (v2 << 1) | (v3 >> 4));
                out.push((v3 << 4) | (v4 >> 1));
                out.push((v4 << 7) | (v5 << 2) | (v6 >> 3));
            }
            3 => {
                let v0 = decode_base32_byte(c0)?;
                let v1 = decode_base32_byte(c1)?;
                let v2 = decode_base32_byte(c2)?;
                let v3 = decode_base32_byte(c3)?;
                let v4 = decode_base32_byte(c4)?;
                if (v4 & 0x01) != 0 {
                    return Err(DataStandardError::InvalidBase32(
                        "non-zero canonical trailing bits",
                    ));
                }
                out.push((v0 << 3) | (v1 >> 2));
                out.push((v1 << 6) | (v2 << 1) | (v3 >> 4));
                out.push((v3 << 4) | (v4 >> 1));
            }
            4 => {
                let v0 = decode_base32_byte(c0)?;
                let v1 = decode_base32_byte(c1)?;
                let v2 = decode_base32_byte(c2)?;
                let v3 = decode_base32_byte(c3)?;
                if (v3 & 0x0F) != 0 {
                    return Err(DataStandardError::InvalidBase32(
                        "non-zero canonical trailing bits",
                    ));
                }
                out.push((v0 << 3) | (v1 >> 2));
                out.push((v1 << 6) | (v2 << 1) | (v3 >> 4));
            }
            6 => {
                let v0 = decode_base32_byte(c0)?;
                let v1 = decode_base32_byte(c1)?;
                if (v1 & 0x03) != 0 {
                    return Err(DataStandardError::InvalidBase32(
                        "non-zero canonical trailing bits",
                    ));
                }
                out.push((v0 << 3) | (v1 >> 2));
            }
            _ => {
                return Err(DataStandardError::InvalidBase32(
                    "invalid '=' padding length (allowed: 0, 1, 3, 4, 6)",
                ));
            }
        }
    }

    Ok(out)
}

// ============================================================================
// 3. ULID (48-bit Timestamp + 80-bit Entropy, Crockford Base32)
// ============================================================================

/// Universally Unique Lexicographically Sortable Identifier (128-bit big-endian).
///
/// Byte order, timestamp order, and 26-character Crockford Base32 string order
/// are strictly identical.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ulid(pub [u8; 16]);

impl Ulid {
    /// Constructs a [`Ulid`] from a 48-bit Unix millisecond timestamp and 80 bits of entropy.
    pub fn from_parts(timestamp_ms: u64, entropy: [u8; 10]) -> Result<Self, DataStandardError> {
        if timestamp_ms > MAX_ULID_TIMESTAMP_MS {
            return Err(DataStandardError::InvalidUlid(
                "timestamp exceeds 48-bit ULID ceiling",
            ));
        }
        let [_, _, t0, t1, t2, t3, t4, t5] = timestamp_ms.to_be_bytes();
        let [e0, e1, e2, e3, e4, e5, e6, e7, e8, e9] = entropy;
        Ok(Self([
            t0, t1, t2, t3, t4, t5, e0, e1, e2, e3, e4, e5, e6, e7, e8, e9,
        ]))
    }

    /// Returns the 48-bit Unix millisecond timestamp.
    pub const fn timestamp_ms(self) -> u64 {
        let [t0, t1, t2, t3, t4, t5, ..] = self.0;
        u64::from_be_bytes([0, 0, t0, t1, t2, t3, t4, t5])
    }

    /// Returns the 80-bit entropy payload.
    pub const fn entropy(self) -> [u8; 10] {
        let [_, _, _, _, _, _, e0, e1, e2, e3, e4, e5, e6, e7, e8, e9] = self.0;
        [e0, e1, e2, e3, e4, e5, e6, e7, e8, e9]
    }

    /// Returns the raw 16 big-endian bytes.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Parses a 26-character Crockford Base32 ULID string (case-insensitive, `I`/`L`->`1`, `O`->`0`).
    pub fn parse(input: &str) -> Result<Self, DataStandardError> {
        let bytes = input.as_bytes();
        if bytes.len() != 26 {
            return Err(DataStandardError::InvalidUlid(
                "ULID must be exactly 26 Crockford Base32 characters",
            ));
        }
        let mut acc: u128 = 0;
        for (idx, &b) in bytes.iter().enumerate() {
            let val = decode_crockford_byte(b)?;
            if idx == 0 && val > 7 {
                return Err(DataStandardError::InvalidUlid(
                    "first Crockford digit exceeds '7' (128-bit overflow)",
                ));
            }
            acc = (acc << 5) | u128::from(val);
        }
        Ok(Self(acc.to_be_bytes()))
    }
}

fn decode_crockford_byte(b: u8) -> Result<u8, DataStandardError> {
    match b.to_ascii_uppercase() {
        b'0' | b'O' => Ok(0),
        b'1' | b'I' | b'L' => Ok(1),
        b'2'..=b'9' => Ok(b - b'0'),
        b'A'..=b'H' => Ok(b.to_ascii_uppercase() - b'A' + 10),
        b'J' | b'K' => Ok(b.to_ascii_uppercase() - b'J' + 18),
        b'M' | b'N' => Ok(b.to_ascii_uppercase() - b'M' + 20),
        b'P'..=b'T' => Ok(b.to_ascii_uppercase() - b'P' + 22),
        b'V'..=b'Z' => Ok(b.to_ascii_uppercase() - b'V' + 27),
        _ => Err(DataStandardError::InvalidUlid(
            "character outside Crockford Base32 alphabet",
        )),
    }
}

impl fmt::Display for Ulid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = u128::from_be_bytes(self.0);
        let mut out = String::with_capacity(26);
        for step in 0..26u32 {
            let shift = (25 - step) * 5;
            let idx = ((value >> shift) & 0x1F) as usize;
            let ch = CROCKFORD_BASE32_ALPHABET.get(idx).copied().unwrap_or(b'0') as char;
            out.push(ch);
        }
        f.write_str(&out)
    }
}

impl FromStr for Ulid {
    type Err = DataStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

// ============================================================================
// 4. RFC 9562 UUIDv4 & UUIDv8 (Strict Version + RFC 4122 Variant + 8-4-4-4-12)
// ============================================================================

fn format_uuid_canonical(bytes: [u8; 16], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut out = String::with_capacity(36);
    for (idx, b) in bytes.into_iter().enumerate() {
        if matches!(idx, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        let hi = LOWER_HEX_DIGITS
            .get(usize::from(b >> 4))
            .copied()
            .unwrap_or(b'0') as char;
        let lo = LOWER_HEX_DIGITS
            .get(usize::from(b & 0x0F))
            .copied()
            .unwrap_or(b'0') as char;
        out.push(hi);
        out.push(lo);
    }
    f.write_str(&out)
}

fn decode_hex_nibble(b: u8) -> Result<u8, DataStandardError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(DataStandardError::InvalidUuid("non-hexadecimal digit")),
    }
}

fn parse_uuid_raw_bytes(input: &str) -> Result<[u8; 16], DataStandardError> {
    let bytes = input.as_bytes();
    if bytes.len() != 36 {
        return Err(DataStandardError::InvalidUuid(
            "canonical UUID must be 36 characters (8-4-4-4-12)",
        ));
    }
    if bytes.get(8) != Some(&b'-')
        || bytes.get(13) != Some(&b'-')
        || bytes.get(18) != Some(&b'-')
        || bytes.get(23) != Some(&b'-')
    {
        return Err(DataStandardError::InvalidUuid(
            "UUID hyphens must appear at positions 8, 13, 18, and 23",
        ));
    }

    let mut out = [0u8; 16];
    let mut pos: usize = 0;
    for slot in &mut out {
        if matches!(pos, 8 | 13 | 18 | 23) {
            pos += 1;
        }
        let hi = bytes
            .get(pos)
            .copied()
            .ok_or(DataStandardError::InvalidUuid("unexpected end of UUID"))?;
        let lo = bytes
            .get(pos + 1)
            .copied()
            .ok_or(DataStandardError::InvalidUuid("unexpected end of UUID"))?;
        *slot = (decode_hex_nibble(hi)? << 4) | decode_hex_nibble(lo)?;
        pos += 2;
    }
    Ok(out)
}

fn check_uuid_version_and_variant(
    bytes: [u8; 16],
    expected_version: u8,
) -> Result<[u8; 16], DataStandardError> {
    let [_, _, _, _, _, _, b6, _, b8, ..] = bytes;
    let version = b6 >> 4;
    if version != expected_version {
        return Err(DataStandardError::InvalidUuid(
            "UUID version nibble does not match expected RFC 9562 version",
        ));
    }
    if (b8 >> 6) != 0b10 {
        return Err(DataStandardError::InvalidUuid(
            "UUID variant bits must equal RFC 4122/9562 0b10",
        ));
    }
    Ok(bytes)
}

const fn stamp_uuid_version_and_variant(bytes: [u8; 16], version: u8) -> [u8; 16] {
    let [
        b0,
        b1,
        b2,
        b3,
        b4,
        b5,
        b6,
        b7,
        b8,
        b9,
        b10,
        b11,
        b12,
        b13,
        b14,
        b15,
    ] = bytes;
    [
        b0,
        b1,
        b2,
        b3,
        b4,
        b5,
        (b6 & 0x0F) | (version << 4),
        b7,
        (b8 & 0x3F) | 0x80,
        b9,
        b10,
        b11,
        b12,
        b13,
        b14,
        b15,
    ]
}

/// RFC 9562 Section 5.4 Random UUID (version 4, variant `0b10`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UuidV4(pub [u8; 16]);

impl UuidV4 {
    /// Stamps version nibble `4` and RFC 4122 variant `0b10` onto 16 random bytes.
    pub const fn from_random_bytes(bytes: [u8; 16]) -> Self {
        Self(stamp_uuid_version_and_variant(bytes, 4))
    }

    /// Validates that raw bytes already carry version `4` and variant `0b10`.
    pub fn from_bytes_checked(bytes: [u8; 16]) -> Result<Self, DataStandardError> {
        Ok(Self(check_uuid_version_and_variant(bytes, 4)?))
    }

    /// Returns the raw 16 bytes.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Returns the UUID version nibble (always `4`).
    pub const fn version(self) -> u8 {
        let [_, _, _, _, _, _, b6, ..] = self.0;
        b6 >> 4
    }

    /// Returns the 2-bit variant field (always `0b10`).
    pub const fn variant(self) -> u8 {
        let [_, _, _, _, _, _, _, _, b8, ..] = self.0;
        b8 >> 6
    }

    /// Parses a canonical `8-4-4-4-12` UUIDv4 string, enforcing version `4` and variant `0b10`.
    pub fn parse(input: &str) -> Result<Self, DataStandardError> {
        let raw = parse_uuid_raw_bytes(input)?;
        Self::from_bytes_checked(raw)
    }
}

impl fmt::Display for UuidV4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        format_uuid_canonical(self.0, f)
    }
}

impl FromStr for UuidV4 {
    type Err = DataStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// RFC 9562 Section 5.8 Custom UUID (version 8, variant `0b10`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UuidV8(pub [u8; 16]);

impl UuidV8 {
    /// Stamps version nibble `8` and RFC 4122 variant `0b10` onto 16 custom payload bytes.
    pub const fn from_custom_bytes(bytes: [u8; 16]) -> Self {
        Self(stamp_uuid_version_and_variant(bytes, 8))
    }

    /// Validates that raw bytes already carry version `8` and variant `0b10`.
    pub fn from_bytes_checked(bytes: [u8; 16]) -> Result<Self, DataStandardError> {
        Ok(Self(check_uuid_version_and_variant(bytes, 8)?))
    }

    /// Returns the raw 16 bytes.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Returns the UUID version nibble (always `8`).
    pub const fn version(self) -> u8 {
        let [_, _, _, _, _, _, b6, ..] = self.0;
        b6 >> 4
    }

    /// Returns the 2-bit variant field (always `0b10`).
    pub const fn variant(self) -> u8 {
        let [_, _, _, _, _, _, _, _, b8, ..] = self.0;
        b8 >> 6
    }

    /// Parses a canonical `8-4-4-4-12` UUIDv8 string, enforcing version `8` and variant `0b10`.
    pub fn parse(input: &str) -> Result<Self, DataStandardError> {
        let raw = parse_uuid_raw_bytes(input)?;
        Self::from_bytes_checked(raw)
    }
}

impl fmt::Display for UuidV8 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        format_uuid_canonical(self.0, f)
    }
}

impl FromStr for UuidV8 {
    type Err = DataStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_leap_year_and_unix_roundtrip() {
        let epoch = Rfc3339Timestamp::from_unix_secs(0, 0).expect("unix epoch");
        assert_eq!(epoch.format_utc().expect("fmt"), "1970-01-01T00:00:00Z");
        assert_eq!(epoch.to_unix_secs().expect("secs"), 0);

        let leap_ok = Rfc3339Timestamp::parse_utc("2024-02-29T23:59:59.123456789Z")
            .expect("2024 is a leap year");
        assert_eq!(leap_ok.year, 2024);
        assert_eq!(leap_ok.month, 2);
        assert_eq!(leap_ok.day, 29);
        assert_eq!(leap_ok.nanos, 123_456_789);
        assert_eq!(
            leap_ok.format_utc().expect("fmt"),
            "2024-02-29T23:59:59.123456789Z"
        );
        let secs = leap_ok.to_unix_secs().expect("to_unix_secs");
        assert_eq!(
            Rfc3339Timestamp::from_unix_secs(secs, leap_ok.nanos).expect("roundtrip"),
            leap_ok
        );

        // Non-leap years (2025, 1900) reject Feb 29; century leap year (2000) accepts Feb 29
        assert!(Rfc3339Timestamp::parse_utc("2025-02-29T00:00:00Z").is_err());
        assert!(Rfc3339Timestamp::parse_utc("1900-02-29T00:00:00Z").is_err());
        assert!(Rfc3339Timestamp::parse_utc("2000-02-29T12:30:00Z").is_ok());

        // Trailing zeros trimmed cleanly in canonical output
        let frac = Rfc3339Timestamp::parse_utc("2026-11-29T06:00:00.50Z").expect("frac");
        assert_eq!(frac.nanos, 500_000_000);
        assert_eq!(frac.format_utc().expect("fmt"), "2026-11-29T06:00:00.5Z");
    }

    #[test]
    fn rfc4648_section10_base32_vectors_and_strict_decode() {
        let vectors = [
            ("", ""),
            ("f", "MY======"),
            ("fo", "MZXQ===="),
            ("foo", "MZXW6==="),
            ("foob", "MZXW6YQ="),
            ("fooba", "MZXW6YTB"),
            ("foobar", "MZXW6YTBOI======"),
        ];
        for (plain, encoded) in vectors {
            assert_eq!(base32_encode(plain.as_bytes()), encoded);
            assert_eq!(base32_decode(encoded).expect("decode"), plain.as_bytes());
        }

        // Reject invalid length, invalid chars, invalid padding, and non-zero trailing bits
        assert!(base32_decode("MY").is_err());
        assert!(base32_decode("MY1=====").is_err());
        assert!(base32_decode("MZXW6Y==").is_err());
        assert!(base32_decode("MZ======").is_err());
    }

    #[test]
    fn ulid_crockford_roundtrip_and_order_equivalence() {
        let u1 = Ulid::from_parts(1_700_000_000_000, [0, 0, 0, 0, 0, 0, 0, 0, 0, 1]).expect("u1");
        let u2 = Ulid::from_parts(1_700_000_000_000, [0, 0, 0, 0, 0, 0, 0, 0, 0, 2]).expect("u2");
        let u3 = Ulid::from_parts(1_700_000_000_001, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).expect("u3");

        let s1 = u1.to_string();
        let s2 = u2.to_string();
        let s3 = u3.to_string();
        assert_eq!(s1.len(), 26);
        assert_eq!(Ulid::parse(&s1).expect("parse s1"), u1);
        assert_eq!(u1.timestamp_ms(), 1_700_000_000_000);
        assert_eq!(u1.entropy(), [0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

        // Lexicographic string order == byte order == timestamp order
        assert!(u1 < u2 && u2 < u3);
        assert!(u1.as_bytes() < u2.as_bytes() && u2.as_bytes() < u3.as_bytes());
        assert!(s1 < s2 && s2 < s3);

        // Crockford ambiguity normalization (lowercase, i/l -> 1, o -> 0) and overflow rejection
        assert_eq!(
            Ulid::parse("000000000000000000000000il").expect("crockford"),
            Ulid::parse("00000000000000000000000011").expect("canonical")
        );
        assert!(Ulid::parse("80000000000000000000000000").is_err());
        assert!(Ulid::from_parts(MAX_ULID_TIMESTAMP_MS + 1, [0; 10]).is_err());
    }

    #[test]
    fn rfc9562_uuid_v4_and_v8_version_variant_and_canonical_format() {
        let raw = [
            0x91, 0x91, 0x08, 0xf7, 0x52, 0xd1, 0x03, 0x20, 0x3b, 0xac, 0xf8, 0x47, 0xdb, 0x41,
            0x48, 0xa8,
        ];
        let v4 = UuidV4::from_random_bytes(raw);
        assert_eq!(v4.version(), 4);
        assert_eq!(v4.variant(), 0b10);
        let v4_str = v4.to_string();
        assert_eq!(v4_str, "919108f7-52d1-4320-bbac-f847db4148a8");
        assert_eq!(UuidV4::parse(&v4_str).expect("parse v4"), v4);
        assert_eq!(
            UuidV4::parse(&v4_str.to_ascii_uppercase()).expect("case-insensitive"),
            v4
        );

        let v8 = UuidV8::from_custom_bytes(raw);
        assert_eq!(v8.version(), 8);
        assert_eq!(v8.variant(), 0b10);
        let v8_str = v8.to_string();
        assert_eq!(v8_str, "919108f7-52d1-8320-bbac-f847db4148a8");
        assert_eq!(UuidV8::parse(&v8_str).expect("parse v8"), v8);

        // Cross-version and invalid-variant rejections
        assert!(UuidV4::parse(&v8_str).is_err());
        assert!(UuidV8::parse(&v4_str).is_err());
        assert!(UuidV4::parse("919108f7-52d1-4320-0bac-f847db4148a8").is_err());
        assert!(UuidV8::parse("919108f7-52d1-8320-fbac-f847db4148a8").is_err());
    }

    #[test]
    fn rfc3339_offset_timestamps_and_unknown_local_offset() {
        // +09:00 Tokyo wall clock -> normalized UTC
        let tokyo = Rfc3339OffsetTimestamp::parse("2026-11-29T16:45:30.250+09:00")
            .expect("valid +09:00 offset");
        assert_eq!(tokyo.offset_minutes, 540);
        assert!(!tokyo.unknown_local_offset);
        assert_eq!(
            tokyo.utc.format_utc().expect("utc"),
            "2026-11-29T07:45:30.25Z"
        );
        assert_eq!(tokyo.format().expect("fmt"), "2026-11-29T16:45:30.25+09:00");

        // Negative offset crossing day boundary
        let ny = Rfc3339OffsetTimestamp::parse("2026-03-01T00:30:00-05:00")
            .expect("valid -05:00 offset");
        assert_eq!(ny.offset_minutes, -300);
        assert_eq!(ny.utc.format_utc().expect("utc"), "2026-03-01T05:30:00Z");
        assert_eq!(ny.format().expect("fmt"), "2026-03-01T00:30:00-05:00");

        // RFC 3339 -00:00 unknown local offset
        let unk = Rfc3339OffsetTimestamp::parse("2026-11-29T07:45:30-00:00").expect("valid -00:00");
        assert_eq!(unk.offset_minutes, 0);
        assert!(unk.unknown_local_offset);
        assert_eq!(unk.format().expect("fmt"), "2026-11-29T07:45:30-00:00");

        // Lowercase z normalized to uppercase Z
        let z = Rfc3339OffsetTimestamp::parse("2026-11-29t07:45:30z").expect("lowercase z");
        assert_eq!(z.offset_minutes, 0);
        assert!(!z.unknown_local_offset);
        assert_eq!(z.format().expect("fmt"), "2026-11-29T07:45:30Z");

        // Reject invalid offset hours/minutes and missing offset
        assert!(Rfc3339OffsetTimestamp::parse("2026-11-29T07:45:30+24:00").is_err());
        assert!(Rfc3339OffsetTimestamp::parse("2026-11-29T07:45:30-05:60").is_err());
        assert!(Rfc3339OffsetTimestamp::parse("2026-11-29T07:45:30").is_err());
    }

    #[test]
    fn iso8601_duration_parse_display_and_rejections() {
        let full = Iso8601Duration::parse("P1Y2M3W4DT5H6M7.50S").expect("full duration");
        assert!(!full.negative);
        assert_eq!(full.years, 1);
        assert_eq!(full.months, 2);
        assert_eq!(full.weeks, 3);
        assert_eq!(full.days, 4);
        assert_eq!(full.hours, 5);
        assert_eq!(full.minutes, 6);
        assert_eq!(full.seconds, 7);
        assert_eq!(full.nanos, 500_000_000);
        assert_eq!(full.to_string(), "P1Y2M3W4DT5H6M7.5S");

        let neg = Iso8601Duration::parse("-PT30M").expect("negative duration");
        assert!(neg.negative);
        assert_eq!(neg.minutes, 30);
        assert_eq!(neg.to_string(), "-PT30M");

        let zero = Iso8601Duration::parse("PT0S").expect("zero duration");
        assert_eq!(zero.to_string(), "PT0S");

        // Strict rejections: empty P, empty PT, trailing T, out-of-order, fractional non-seconds
        assert!(Iso8601Duration::parse("").is_err());
        assert!(Iso8601Duration::parse("P").is_err());
        assert!(Iso8601Duration::parse("-P").is_err());
        assert!(Iso8601Duration::parse("PT").is_err());
        assert!(Iso8601Duration::parse("P1DT").is_err());
        assert!(Iso8601Duration::parse("P1D2Y").is_err());
        assert!(Iso8601Duration::parse("PT1.5H").is_err());
        assert!(Iso8601Duration::parse("PT1S2S").is_err());
    }

    #[test]
    fn rfc9557_ixdtf_parse_canonical_format_and_rejections() {
        let ixdtf = IxdtfTimestamp::parse(
            "2026-11-29T16:45:30+09:00[Asia/Tokyo][u-ca=japanese][x-custom=v1]",
        )
        .expect("valid ixdtf");
        assert_eq!(ixdtf.time_zone.as_deref(), Some("Asia/Tokyo"));
        assert_eq!(
            ixdtf.extensions.get("u-ca").map(String::as_str),
            Some("japanese")
        );
        assert_eq!(
            ixdtf.extensions.get("x-custom").map(String::as_str),
            Some("v1")
        );
        assert_eq!(
            ixdtf.format().expect("fmt"),
            "2026-11-29T16:45:30+09:00[Asia/Tokyo][u-ca=japanese][x-custom=v1]"
        );

        // Critical flag '!' accepted and extensions sorted deterministically
        let crit = IxdtfTimestamp::parse("2026-11-29T07:45:30Z[!UTC][z-tag=2][a-tag=1]")
            .expect("critical flag");
        assert_eq!(crit.time_zone.as_deref(), Some("UTC"));
        assert_eq!(
            crit.format().expect("fmt"),
            "2026-11-29T07:45:30Z[UTC][a-tag=1][z-tag=2]"
        );

        // Reject duplicate TZ, TZ after extension, duplicate ext key, malformed bracket, bad key
        assert!(IxdtfTimestamp::parse("2026-11-29T07:45:30Z[UTC][Asia/Tokyo]").is_err());
        assert!(IxdtfTimestamp::parse("2026-11-29T07:45:30Z[u-ca=iso8601][UTC]").is_err());
        assert!(IxdtfTimestamp::parse("2026-11-29T07:45:30Z[u-ca=iso8601][u-ca=gregory]").is_err());
        assert!(IxdtfTimestamp::parse("2026-11-29T07:45:30Z[UTC").is_err());
        assert!(IxdtfTimestamp::parse("2026-11-29T07:45:30Z[BadKey=1]").is_err());
        assert!(IxdtfTimestamp::parse("2026-11-29T07:45:30Z[]").is_err());
    }
}
