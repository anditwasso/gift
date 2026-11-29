//! @spec(SPEC-M8)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Audited `sota-wheels` RFC 3339 timestamp bridge backed by `jiff::Timestamp`.
//!
//! Provides deterministic, zero-panic RFC 3339 parsing, canonical UTC formatting,
//! and signed whole-second duration computation for `gift-ops` control-plane workflows.

const ERR_E_OPS_TIME_EMPTY: &str = "E-OPS-TIME-EMPTY";
const ERR_E_OPS_TIME_PARSE: &str = "E-OPS-TIME-PARSE";

/// Parses a strict RFC 3339 timestamp string into a [`jiff::Timestamp`].
///
/// # Errors
/// Returns a structured diagnostic string if `input` is empty, contains ASCII control
/// characters, or fails `jiff::Timestamp` RFC 3339 parsing.
pub fn parse_rfc3339_timestamp(input: &str) -> Result<jiff::Timestamp, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(format!("{ERR_E_OPS_TIME_EMPTY}: empty RFC 3339 timestamp"));
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(format!(
            "{ERR_E_OPS_TIME_PARSE}: ASCII control byte forbidden in RFC 3339 timestamp"
        ));
    }
    trimmed.parse::<jiff::Timestamp>().map_err(|err| {
        format!("{ERR_E_OPS_TIME_PARSE}: invalid RFC 3339 timestamp `{trimmed}`: {err}")
    })
}

/// Formats a [`jiff::Timestamp`] into its canonical UTC RFC 3339 string representation.
#[must_use]
pub fn format_rfc3339_timestamp(ts: jiff::Timestamp) -> String {
    ts.to_string()
}

/// Returns the signed whole-second duration elapsed from `start` to `end` (`end - start`).
#[must_use]
pub fn duration_between_secs(start: jiff::Timestamp, end: jiff::Timestamp) -> i64 {
    end.duration_since(start).as_secs()
}

#[cfg(test)]
mod tests {
    use super::{
        ERR_E_OPS_TIME_EMPTY, ERR_E_OPS_TIME_PARSE, duration_between_secs,
        format_rfc3339_timestamp, parse_rfc3339_timestamp,
    };

    #[test]
    fn parse_and_format_rfc3339_utc_and_offset_roundtrip() {
        let utc = parse_rfc3339_timestamp("2026-11-29T07:30:00Z");
        assert!(utc.is_ok());
        if let Ok(ts) = utc {
            assert_eq!(format_rfc3339_timestamp(ts), "2026-11-29T07:30:00Z");
        }

        let jst = parse_rfc3339_timestamp("2026-11-29T16:30:00+09:00");
        assert!(jst.is_ok());
        if let (Ok(ts_utc), Ok(ts_jst)) = (utc, jst) {
            assert_eq!(ts_utc, ts_jst);
            assert_eq!(format_rfc3339_timestamp(ts_jst), "2026-11-29T07:30:00Z");
            assert_eq!(duration_between_secs(ts_utc, ts_jst), 0);
        }
    }

    #[test]
    fn duration_between_secs_handles_positive_and_negative_deltas() {
        let t0 = parse_rfc3339_timestamp("2026-11-29T00:00:00Z");
        let t1 = parse_rfc3339_timestamp("2026-11-29T01:02:03Z");
        assert!(t0.is_ok());
        assert!(t1.is_ok());
        if let (Ok(start), Ok(end)) = (t0, t1) {
            assert_eq!(duration_between_secs(start, end), 3_723);
            assert_eq!(duration_between_secs(end, start), -3_723);
        }
    }

    #[test]
    fn parse_rfc3339_rejects_empty_control_chars_and_malformed_input() {
        let empty = parse_rfc3339_timestamp("   ");
        assert!(
            empty
                .as_ref()
                .is_err_and(|e| e.contains(ERR_E_OPS_TIME_EMPTY))
        );

        let ctrl = parse_rfc3339_timestamp("2026-11-29T00:00:00Z\0");
        assert!(
            ctrl.as_ref()
                .is_err_and(|e| e.contains(ERR_E_OPS_TIME_PARSE))
        );

        let malformed = parse_rfc3339_timestamp("2026-13-45 not-a-timestamp");
        assert!(
            malformed
                .as_ref()
                .is_err_and(|e| e.contains(ERR_E_OPS_TIME_PARSE))
        );
    }
}
