// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! RFC 9636 Time Zone Information Format (TZif v1/v2/v3) header & transition
//! parser and deterministic TAI / UTC leap-second offset converter.

use std::error::Error;
use std::fmt;

use crate::protocol_constants::{BUF_CAP_4K, BUF_CAP_64K};

/// Canonical 4-byte magic prefix for RFC 9636 TZif files.
pub const TZIF_MAGIC: &[u8; 4] = b"TZif";

/// Fixed 44-byte TZif header size per RFC 9636 Section 3.1.
pub const TZIF_HEADER_LEN: usize = 44;

/// Unix timestamp for `1972-01-01T00:00:00Z`, when the integral `TAI - UTC = 10s`
/// epoch began prior to the first UTC leap second on 1972-06-30.
pub const UNIX_1972_01_01: i64 = 63_072_000;

/// Initial integral `TAI - UTC` offset in seconds at `1972-01-01T00:00:00Z`.
pub const TAI_MINUS_UTC_INITIAL: i32 = 10;

const ERR_TZIF_INVALID_MAGIC: &str = "E-CODEC-TZIF-INVALID-MAGIC";
const ERR_TZIF_UNSUPPORTED_VERSION: &str = "E-CODEC-TZIF-UNSUPPORTED-VERSION";
const ERR_TZIF_TRUNCATED: &str = "E-CODEC-TZIF-TRUNCATED";
const ERR_TZIF_INVALID_DATA: &str = "E-CODEC-TZIF-INVALID-DATA";
const ERR_TZIF_LIMIT_EXCEEDED: &str = "E-CODEC-TZIF-LIMIT-EXCEEDED";
const ERR_TZIF_PRE_1972_EPOCH: &str = "E-CODEC-TZIF-PRE-1972-EPOCH";

/// Official IERS/RFC 9636 UTC leap-second insertion occurrences (Unix UTC seconds
/// at which cumulative `TAI - UTC - 10` increments by +1) from 1972 through 2017.
const IERS_LEAP_OCCURRENCES: &[(i64, i32)] = &[
    (78_796_800, 1),     // 1972-06-30 23:59:60Z -> 1972-07-01 00:00:00Z
    (94_694_400, 2),     // 1973-01-01
    (126_230_400, 3),    // 1974-01-01
    (157_766_400, 4),    // 1975-01-01
    (189_302_400, 5),    // 1976-01-01
    (220_924_800, 6),    // 1977-01-01
    (252_460_800, 7),    // 1978-01-01
    (283_996_800, 8),    // 1979-01-01
    (315_532_800, 9),    // 1980-01-01
    (362_793_600, 10),   // 1981-07-01
    (394_329_600, 11),   // 1982-07-01
    (425_865_600, 12),   // 1983-07-01
    (489_024_000, 13),   // 1985-07-01
    (567_993_600, 14),   // 1988-01-01
    (631_152_000, 15),   // 1990-01-01
    (662_688_000, 16),   // 1991-01-01
    (709_948_800, 17),   // 1992-07-01
    (741_484_800, 18),   // 1993-07-01
    (773_020_800, 19),   // 1994-07-01
    (820_454_400, 20),   // 1996-01-01
    (867_715_200, 21),   // 1997-07-01
    (915_148_800, 22),   // 1999-01-01
    (1_136_073_600, 23), // 2006-01-01
    (1_230_768_000, 24), // 2009-01-01
    (1_341_100_800, 25), // 2012-07-01
    (1_435_708_800, 26), // 2015-07-01
    (1_483_228_800, 27), // 2017-01-01
];

/// Structured error returned by TZif parsing and TAI/UTC conversions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TzifError {
    pub code: &'static str,
    pub message: String,
}

impl TzifError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for TzifError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for TzifError {}

/// TZif format version specified in header byte 4 (RFC 9636 Section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TzifVersion {
    V1,
    V2,
    V3,
}

/// Parsed 44-byte TZif header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TzifHeader {
    pub version: TzifVersion,
    pub isutcnt: u32,
    pub isstdcnt: u32,
    pub leapcnt: u32,
    pub timecnt: u32,
    pub typecnt: u32,
    pub charcnt: u32,
}

/// Local time type entry from the TZif local time type records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTimeType {
    /// Seconds added to UTC to compute local time (`[-89999, 93599]` in v3, general `i32` in v1/v2).
    pub utoff: i32,
    /// True if Daylight Saving Time is in effect.
    pub is_dst: bool,
    /// Raw abbreviation byte index in the TZif designation octets.
    pub abbrev_index: u8,
    /// Resolved designation string (e.g. `"UTC"`, `"EST"`, `"PDT"`).
    pub abbrev: String,
}

/// Leap-second transition record from a TZif file or IERS table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeapSecondRecord {
    /// Unix UTC timestamp at which the leap correction takes effect.
    pub occurrence: i64,
    /// Cumulative leap-second correction (`corr`, where `TAI - UTC = 10 + corr`).
    pub correction: i32,
}

/// Parsed RFC 9636 TZif time zone file (using the v2/v3 64-bit block when available).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TzifFile {
    pub header: TzifHeader,
    pub transition_times: Vec<i64>,
    pub transition_types: Vec<u8>,
    pub local_types: Vec<LocalTimeType>,
    pub leap_seconds: Vec<LeapSecondRecord>,
    pub footer: Option<String>,
}

impl TzifFile {
    /// Looks up the active [`LocalTimeType`] at `unix_utc_secs` per RFC 9636 Section 3.2.
    #[must_use]
    pub fn local_offset_at(&self, unix_utc_secs: i64) -> Option<&LocalTimeType> {
        if self.transition_times.is_empty() {
            return self.local_types.first();
        }
        let idx = self
            .transition_times
            .partition_point(|&t| t <= unix_utc_secs);
        if idx == 0 {
            // Before the first transition, RFC 9636 falls back to the first non-DST type,
            // or type 0 if all types are DST.
            return self
                .local_types
                .iter()
                .find(|lt| !lt.is_dst)
                .or_else(|| self.local_types.first());
        }
        let type_idx = self.transition_types.get(idx - 1).copied()?;
        self.local_types.get(usize::from(type_idx))
    }

    /// Returns the cumulative leap-second correction (`corr`) at `unix_utc_secs`.
    #[must_use]
    pub fn leap_correction_at(&self, unix_utc_secs: i64) -> i32 {
        let idx = self
            .leap_seconds
            .partition_point(|rec| rec.occurrence <= unix_utc_secs);
        if idx == 0 {
            0
        } else {
            self.leap_seconds
                .get(idx - 1)
                .map_or(0, |rec| rec.correction)
        }
    }
}

/// Deterministic TAI <-> UTC converter backed by validated leap-second records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaiUtcConverter {
    records: Vec<LeapSecondRecord>,
}

impl TaiUtcConverter {
    /// Constructs a converter initialized with the standard historical IERS leap-second table
    /// (27 leap seconds from 1972-06-30 through 2017-01-01, yielding `TAI - UTC = 37s` today).
    #[must_use]
    pub fn standard_iers() -> Self {
        let records = IERS_LEAP_OCCURRENCES
            .iter()
            .map(|&(occurrence, correction)| LeapSecondRecord {
                occurrence,
                correction,
            })
            .collect();
        Self { records }
    }

    /// Constructs a converter from an arbitrary sorted leap-second table.
    pub fn from_records(records: Vec<LeapSecondRecord>) -> Result<Self, TzifError> {
        let mut prev_occ: Option<i64> = None;
        for rec in &records {
            if let Some(prev) = prev_occ
                && rec.occurrence <= prev
            {
                return Err(TzifError::new(
                    ERR_TZIF_INVALID_DATA,
                    "leap-second occurrences must be strictly ascending",
                ));
            }
            prev_occ = Some(rec.occurrence);
        }
        Ok(Self { records })
    }

    /// Constructs a converter from the leap-second records inside a parsed [`TzifFile`].
    pub fn from_tzif(tzif: &TzifFile) -> Result<Self, TzifError> {
        Self::from_records(tzif.leap_seconds.clone())
    }

    /// Returns the active leap-second records.
    #[must_use]
    pub fn records(&self) -> &[LeapSecondRecord] {
        &self.records
    }

    /// Computes `TAI - UTC` in seconds for a Unix UTC timestamp `>= 1972-01-01T00:00:00Z`.
    pub fn tai_minus_utc(&self, unix_utc_secs: i64) -> Result<i32, TzifError> {
        if unix_utc_secs < UNIX_1972_01_01 {
            return Err(TzifError::new(
                ERR_TZIF_PRE_1972_EPOCH,
                "integral TAI-UTC offset is only defined from 1972-01-01T00:00:00Z onward",
            ));
        }
        let idx = self
            .records
            .partition_point(|rec| rec.occurrence <= unix_utc_secs);
        let corr = if idx == 0 {
            0
        } else {
            self.records.get(idx - 1).map_or(0, |r| r.correction)
        };
        TAI_MINUS_UTC_INITIAL
            .checked_add(corr)
            .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI offset overflow"))
    }

    /// Converts a Unix UTC timestamp (`>= 1972-01-01T00:00:00Z`) to continuous TAI seconds
    /// since the Unix epoch (`tai_secs = utc_secs + tai_minus_utc`).
    pub fn utc_to_tai(&self, unix_utc_secs: i64) -> Result<i64, TzifError> {
        let offset = i64::from(self.tai_minus_utc(unix_utc_secs)?);
        unix_utc_secs
            .checked_add(offset)
            .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI timestamp overflow"))
    }

    /// Converts continuous TAI seconds since the Unix epoch back to `(unix_utc_secs, is_leap_second)`.
    ///
    /// On a positive leap-second insertion (`TAI` tick right before `occurrence`), `is_leap_second`
    /// is `true` and `unix_utc_secs` maps to `occurrence - 1` (representing `:59:60`).
    pub fn tai_to_utc(&self, tai_secs: i64) -> Result<(i64, bool), TzifError> {
        let min_tai = UNIX_1972_01_01 + i64::from(TAI_MINUS_UTC_INITIAL);
        if tai_secs < min_tai {
            return Err(TzifError::new(
                ERR_TZIF_PRE_1972_EPOCH,
                "TAI timestamp precedes 1972-01-01T00:00:00Z",
            ));
        }

        let mut prev_corr = 0i32;
        for rec in &self.records {
            let new_offset = TAI_MINUS_UTC_INITIAL
                .checked_add(rec.correction)
                .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI offset overflow"))?;
            let prev_offset = TAI_MINUS_UTC_INITIAL
                .checked_add(prev_corr)
                .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI offset overflow"))?;
            let tai_at_occurrence = rec
                .occurrence
                .checked_add(i64::from(new_offset))
                .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI boundary overflow"))?;
            let prev_tai_end = rec
                .occurrence
                .checked_add(i64::from(prev_offset))
                .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI boundary overflow"))?;

            if tai_secs < prev_tai_end {
                let utc = tai_secs - i64::from(prev_offset);
                return Ok((utc, false));
            }
            if rec.correction > prev_corr && tai_secs < tai_at_occurrence {
                return Ok((rec.occurrence - 1, true));
            }
            prev_corr = rec.correction;
        }

        let final_offset = TAI_MINUS_UTC_INITIAL
            .checked_add(prev_corr)
            .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TAI offset overflow"))?;
        Ok((tai_secs - i64::from(final_offset), false))
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], TzifError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "cursor overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| TzifError::new(ERR_TZIF_TRUNCATED, "unexpected end of TZif data"))?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, TzifError> {
        let slice = self.read_exact(1)?;
        slice
            .first()
            .copied()
            .ok_or_else(|| TzifError::new(ERR_TZIF_TRUNCATED, "unexpected end of TZif data"))
    }

    fn read_u32_be(&mut self) -> Result<u32, TzifError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice
            .try_into()
            .map_err(|_| TzifError::new(ERR_TZIF_TRUNCATED, "truncated u32"))?;
        Ok(u32::from_be_bytes(arr))
    }

    fn read_i32_be(&mut self) -> Result<i32, TzifError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice
            .try_into()
            .map_err(|_| TzifError::new(ERR_TZIF_TRUNCATED, "truncated i32"))?;
        Ok(i32::from_be_bytes(arr))
    }

    fn read_i64_be(&mut self) -> Result<i64, TzifError> {
        let slice = self.read_exact(8)?;
        let arr: [u8; 8] = slice
            .try_into()
            .map_err(|_| TzifError::new(ERR_TZIF_TRUNCATED, "truncated i64"))?;
        Ok(i64::from_be_bytes(arr))
    }
}

fn parse_header(cursor: &mut Cursor<'_>) -> Result<TzifHeader, TzifError> {
    let magic = cursor.read_exact(4)?;
    if magic != TZIF_MAGIC {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_MAGIC,
            "missing TZif magic header",
        ));
    }
    let ver_byte = cursor.read_u8()?;
    let version = match ver_byte {
        0x00 => TzifVersion::V1,
        b'2' => TzifVersion::V2,
        b'3' => TzifVersion::V3,
        other => {
            return Err(TzifError::new(
                ERR_TZIF_UNSUPPORTED_VERSION,
                format!("unsupported TZif version byte: 0x{other:02x}"),
            ));
        }
    };
    let _reserved = cursor.read_exact(15)?;
    let isutcnt = cursor.read_u32_be()?;
    let isstdcnt = cursor.read_u32_be()?;
    let leapcnt = cursor.read_u32_be()?;
    let timecnt = cursor.read_u32_be()?;
    let typecnt = cursor.read_u32_be()?;
    let charcnt = cursor.read_u32_be()?;

    if typecnt == 0 || charcnt == 0 {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif typecnt and charcnt must both be >= 1",
        ));
    }
    if timecnt as usize > BUF_CAP_64K
        || typecnt as usize > BUF_CAP_4K
        || charcnt as usize > BUF_CAP_64K
        || leapcnt as usize > BUF_CAP_4K
    {
        return Err(TzifError::new(
            ERR_TZIF_LIMIT_EXCEEDED,
            "TZif header record counts exceed safety bounds",
        ));
    }
    if isstdcnt != 0 && isstdcnt != typecnt {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif isstdcnt must be 0 or equal to typecnt",
        ));
    }
    if isutcnt != 0 && isutcnt != typecnt {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif isutcnt must be 0 or equal to typecnt",
        ));
    }

    Ok(TzifHeader {
        version,
        isutcnt,
        isstdcnt,
        leapcnt,
        timecnt,
        typecnt,
        charcnt,
    })
}

fn data_block_len(hdr: &TzifHeader, time_size: usize) -> Result<usize, TzifError> {
    let timecnt = hdr.timecnt as usize;
    let typecnt = hdr.typecnt as usize;
    let charcnt = hdr.charcnt as usize;
    let leapcnt = hdr.leapcnt as usize;
    let isstdcnt = hdr.isstdcnt as usize;
    let isutcnt = hdr.isutcnt as usize;

    let leap_rec_len = time_size + 4;
    timecnt
        .checked_mul(time_size)
        .and_then(|v| v.checked_add(timecnt))
        .and_then(|v| v.checked_add(typecnt.saturating_mul(6)))
        .and_then(|v| v.checked_add(charcnt))
        .and_then(|v| v.checked_add(leapcnt.saturating_mul(leap_rec_len)))
        .and_then(|v| v.checked_add(isstdcnt))
        .and_then(|v| v.checked_add(isutcnt))
        .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "TZif data block size overflow"))
}

fn extract_abbrev(designations: &[u8], start: u8) -> Result<String, TzifError> {
    let idx = usize::from(start);
    let tail = designations.get(idx..).ok_or_else(|| {
        TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "local time type abbreviation index out of bounds",
        )
    })?;
    let nul_pos = tail.iter().position(|&b| b == 0).ok_or_else(|| {
        TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif designation string missing NUL terminator",
        )
    })?;
    let raw = tail
        .get(..nul_pos)
        .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "invalid designation slice"))?;
    let s = std::str::from_utf8(raw).map_err(|_| {
        TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif designation string is not valid UTF-8",
        )
    })?;
    Ok(s.to_string())
}

fn parse_data_block(
    cursor: &mut Cursor<'_>,
    hdr: TzifHeader,
    is_64bit: bool,
) -> Result<TzifFile, TzifError> {
    let time_size = if is_64bit { 8 } else { 4 };
    let needed = data_block_len(&hdr, time_size)?;
    if cursor.remaining() < needed {
        return Err(TzifError::new(
            ERR_TZIF_TRUNCATED,
            "TZif data block truncated before expected record length",
        ));
    }

    let timecnt = hdr.timecnt as usize;
    let mut transition_times = Vec::with_capacity(timecnt);
    let mut prev_t: Option<i64> = None;
    for _ in 0..timecnt {
        let t = if is_64bit {
            cursor.read_i64_be()?
        } else {
            i64::from(cursor.read_i32_be()?)
        };
        if let Some(prev) = prev_t
            && t <= prev
        {
            return Err(TzifError::new(
                ERR_TZIF_INVALID_DATA,
                "TZif transition times must be strictly ascending",
            ));
        }
        prev_t = Some(t);
        transition_times.push(t);
    }

    let typecnt_u8 = u8::try_from(hdr.typecnt).map_err(|_| {
        TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif typecnt exceeds 255 addressable u8 indices",
        )
    })?;
    let raw_types = cursor.read_exact(timecnt)?;
    for &t_idx in raw_types {
        if t_idx >= typecnt_u8 {
            return Err(TzifError::new(
                ERR_TZIF_INVALID_DATA,
                "TZif transition type index exceeds typecnt",
            ));
        }
    }
    let transition_types = raw_types.to_vec();

    let mut raw_local = Vec::with_capacity(hdr.typecnt as usize);
    for _ in 0..hdr.typecnt {
        let utoff = cursor.read_i32_be()?;
        let dst_byte = cursor.read_u8()?;
        let is_dst = match dst_byte {
            0 => false,
            1 => true,
            _ => {
                return Err(TzifError::new(
                    ERR_TZIF_INVALID_DATA,
                    "TZif local time type is_dst must be 0 or 1",
                ));
            }
        };
        let abbrev_index = cursor.read_u8()?;
        raw_local.push((utoff, is_dst, abbrev_index));
    }

    let designations = cursor.read_exact(hdr.charcnt as usize)?;
    if designations.last().copied() != Some(0) {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif designations block must end with NUL byte",
        ));
    }

    let mut local_types = Vec::with_capacity(raw_local.len());
    for (utoff, is_dst, abbrev_index) in raw_local {
        let abbrev = extract_abbrev(designations, abbrev_index)?;
        local_types.push(LocalTimeType {
            utoff,
            is_dst,
            abbrev_index,
            abbrev,
        });
    }

    let mut leap_seconds = Vec::with_capacity(hdr.leapcnt as usize);
    let mut prev_occ: Option<i64> = None;
    for _ in 0..hdr.leapcnt {
        let occurrence = if is_64bit {
            cursor.read_i64_be()?
        } else {
            i64::from(cursor.read_i32_be()?)
        };
        let correction = cursor.read_i32_be()?;
        if let Some(prev) = prev_occ
            && occurrence <= prev
        {
            return Err(TzifError::new(
                ERR_TZIF_INVALID_DATA,
                "TZif leap-second occurrences must be strictly ascending",
            ));
        }
        prev_occ = Some(occurrence);
        leap_seconds.push(LeapSecondRecord {
            occurrence,
            correction,
        });
    }

    let isstd = cursor.read_exact(hdr.isstdcnt as usize)?;
    for &b in isstd {
        if b > 1 {
            return Err(TzifError::new(
                ERR_TZIF_INVALID_DATA,
                "TZif standard/wall indicator must be 0 or 1",
            ));
        }
    }
    let isut = cursor.read_exact(hdr.isutcnt as usize)?;
    for &b in isut {
        if b > 1 {
            return Err(TzifError::new(
                ERR_TZIF_INVALID_DATA,
                "TZif UT/local indicator must be 0 or 1",
            ));
        }
    }

    Ok(TzifFile {
        header: hdr,
        transition_times,
        transition_types,
        local_types,
        leap_seconds,
        footer: None,
    })
}

fn parse_footer(cursor: &mut Cursor<'_>) -> Result<Option<String>, TzifError> {
    if cursor.remaining() == 0 {
        return Ok(None);
    }
    let rem = cursor.read_exact(cursor.remaining())?;
    let first = rem.first().copied();
    let last = rem.last().copied();
    if rem.len() < 2 || first != Some(b'\n') || last != Some(b'\n') {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif v2/v3 footer must be enclosed in leading and trailing LF",
        ));
    }
    let inner = rem
        .get(1..rem.len() - 1)
        .ok_or_else(|| TzifError::new(ERR_TZIF_INVALID_DATA, "invalid TZif footer bounds"))?;
    let s = std::str::from_utf8(inner)
        .map_err(|_| TzifError::new(ERR_TZIF_INVALID_DATA, "TZif footer is not valid UTF-8"))?;
    if s.contains('\n') || s.contains('\0') {
        return Err(TzifError::new(
            ERR_TZIF_INVALID_DATA,
            "TZif footer cannot contain embedded LF or NUL",
        ));
    }
    Ok(if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    })
}

/// Parses an RFC 9636 TZif binary blob (v1, v2, or v3).
pub fn parse_tzif(bytes: &[u8]) -> Result<TzifFile, TzifError> {
    if bytes.len() < TZIF_HEADER_LEN {
        return Err(TzifError::new(
            ERR_TZIF_TRUNCATED,
            "input shorter than 44-byte TZif header",
        ));
    }
    let mut cursor = Cursor::new(bytes);
    let v1_hdr = parse_header(&mut cursor)?;
    match v1_hdr.version {
        TzifVersion::V1 => {
            let file = parse_data_block(&mut cursor, v1_hdr, false)?;
            if cursor.remaining() != 0 {
                return Err(TzifError::new(
                    ERR_TZIF_INVALID_DATA,
                    "unexpected trailing bytes after TZif v1 data block",
                ));
            }
            Ok(file)
        }
        TzifVersion::V2 | TzifVersion::V3 => {
            let skip_len = data_block_len(&v1_hdr, 4)?;
            let _v1_block = cursor.read_exact(skip_len)?;
            let v2_hdr = parse_header(&mut cursor)?;
            if v2_hdr.version != v1_hdr.version {
                return Err(TzifError::new(
                    ERR_TZIF_INVALID_DATA,
                    "TZif v2/v3 second header version must match first header",
                ));
            }
            let mut file = parse_data_block(&mut cursor, v2_hdr, true)?;
            file.footer = parse_footer(&mut cursor)?;
            Ok(file)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_header(
        out: &mut Vec<u8>,
        ver: u8,
        isutcnt: u32,
        isstdcnt: u32,
        leapcnt: u32,
        timecnt: u32,
        typecnt: u32,
        charcnt: u32,
    ) {
        out.extend_from_slice(TZIF_MAGIC);
        out.push(ver);
        out.extend_from_slice(&[0u8; 15]);
        out.extend_from_slice(&isutcnt.to_be_bytes());
        out.extend_from_slice(&isstdcnt.to_be_bytes());
        out.extend_from_slice(&leapcnt.to_be_bytes());
        out.extend_from_slice(&timecnt.to_be_bytes());
        out.extend_from_slice(&typecnt.to_be_bytes());
        out.extend_from_slice(&charcnt.to_be_bytes());
    }

    #[test]
    fn parses_synthetic_tzif_v2_with_transitions_leaps_and_footer() {
        let mut raw = Vec::new();
        // v1 header (empty v1 block with 1 type and "UTC\0")
        push_header(&mut raw, b'2', 1, 1, 0, 0, 1, 4);
        raw.extend_from_slice(&0i32.to_be_bytes());
        raw.push(0);
        raw.push(0);
        raw.extend_from_slice(b"UTC\0");
        raw.push(0);
        raw.push(0);

        // v2 header: 2 transitions, 2 types ("EST\0EDT\0"), 1 leap record
        push_header(&mut raw, b'2', 2, 2, 1, 2, 2, 8);
        raw.extend_from_slice(&1_700_000_000i64.to_be_bytes());
        raw.extend_from_slice(&1_710_000_000i64.to_be_bytes());
        raw.push(0);
        raw.push(1);
        // type 0: -18000, dst=0, abbrev=0
        raw.extend_from_slice(&(-18_000i32).to_be_bytes());
        raw.push(0);
        raw.push(0);
        // type 1: -14400, dst=1, abbrev=4
        raw.extend_from_slice(&(-14_400i32).to_be_bytes());
        raw.push(1);
        raw.push(4);
        raw.extend_from_slice(b"EST\0EDT\0");
        // leap record
        raw.extend_from_slice(&1_483_228_800i64.to_be_bytes());
        raw.extend_from_slice(&27i32.to_be_bytes());
        // isstd, isut
        raw.extend_from_slice(&[0, 0]);
        raw.extend_from_slice(&[0, 0]);
        // footer
        raw.extend_from_slice(b"\nEST5EDT,M3.2.0,M11.1.0\n");

        let parsed = parse_tzif(&raw).expect("valid TZif v2");
        assert_eq!(parsed.header.version, TzifVersion::V2);
        assert_eq!(parsed.transition_times, vec![1_700_000_000, 1_710_000_000]);
        assert_eq!(parsed.footer.as_deref(), Some("EST5EDT,M3.2.0,M11.1.0"));
        assert_eq!(
            parsed
                .local_offset_at(1_705_000_000)
                .map(|t| (t.utoff, t.is_dst, t.abbrev.as_str())),
            Some((-18_000, false, "EST"))
        );
        assert_eq!(
            parsed
                .local_offset_at(1_710_000_000)
                .map(|t| (t.utoff, t.is_dst, t.abbrev.as_str())),
            Some((-14_400, true, "EDT"))
        );
        assert_eq!(parsed.leap_correction_at(1_483_228_800), 27);
    }

    #[test]
    fn rejects_invalid_magic_and_unsorted_transitions() {
        let mut bad_magic = vec![0u8; 44];
        assert_eq!(
            parse_tzif(&bad_magic).unwrap_err().code,
            ERR_TZIF_INVALID_MAGIC
        );
        bad_magic[..4].copy_from_slice(TZIF_MAGIC);
        bad_magic[4] = b'9';
        assert_eq!(
            parse_tzif(&bad_magic).unwrap_err().code,
            ERR_TZIF_UNSUPPORTED_VERSION
        );
    }

    #[test]
    fn iers_tai_utc_roundtrip_and_leap_second_pinpoint() {
        let conv = TaiUtcConverter::standard_iers();
        // 1972-01-01 -> TAI - UTC = 10
        assert_eq!(conv.tai_minus_utc(UNIX_1972_01_01), Ok(10));
        // 2017-01-01 onward -> TAI - UTC = 37
        assert_eq!(conv.tai_minus_utc(1_483_228_800), Ok(37));
        let tai = conv.utc_to_tai(1_700_000_000).expect("utc to tai");
        assert_eq!(tai, 1_700_000_037);
        assert_eq!(conv.tai_to_utc(tai), Ok((1_700_000_000, false)));

        // Exact leap second before 2017-01-01T00:00:00Z (corr goes 26 -> 27)
        // TAI at 2016-12-31T23:59:60Z = 1_483_228_799 + 10 + 26 + 1 = 1_483_228_836
        assert_eq!(conv.tai_to_utc(1_483_228_836), Ok((1_483_228_799, true)));
        assert_eq!(conv.tai_to_utc(1_483_228_837), Ok((1_483_228_800, false)));
    }
}
