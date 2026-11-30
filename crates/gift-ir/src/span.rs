//! Compact 8-byte `GFTSPAN1` source span (`DebugSpan`).
//!
//! Matches `upq_spine_v1.json::soa_side_tables[debug_spans]` (`elem_size = 8`, `align = 8`)
//! and `01_LEXER_GRAMMAR_21WORD_AND_FMT.md` (`u32::MAX` max source file length).

use core::mem::{align_of, offset_of, size_of};

/// Magic bytes for `GFTSPAN1` source-map tables.
pub const GFTSPAN1_MAGIC: [u8; 8] = *b"GFTSPAN1";

/// Compact 8-byte half-open UTF-8 byte span `[start, end)` within a source file.
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct DebugSpan {
    /// Inclusive starting byte offset.
    pub start: u32,
    /// Exclusive ending byte offset (`start <= end`).
    pub end: u32,
}

impl DebugSpan {
    /// Empty dummy span at byte offset `0..0`.
    pub const DUMMY: Self = Self { start: 0, end: 0 };

    /// Constructs a validated span, returning `None` if `start > end`.
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { start, end })
        } else {
            None
        }
    }

    /// Returns the byte length `end - start` (saturating to `0` if malformed).
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` when `start >= end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` if `byte_offset` lies within `[start, end)`.
    #[must_use]
    pub const fn contains(self, byte_offset: u32) -> bool {
        byte_offset >= self.start && byte_offset < self.end
    }

    /// Returns the smallest span covering both `self` and `other`.
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        let start = if self.start < other.start {
            self.start
        } else {
            other.start
        };
        let end = if self.end > other.end {
            self.end
        } else {
            other.end
        };
        Self { start, end }
    }

    /// Serializes to 8 little-endian bytes.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 8] {
        let s = self.start.to_le_bytes();
        let e = self.end.to_le_bytes();
        [s[0], s[1], s[2], s[3], e[0], e[1], e[2], e[3]]
    }

    /// Deserializes from 8 little-endian bytes, rejecting inverted spans (`start > end`).
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 8]) -> Option<Self> {
        let start = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let end = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        Self::new(start, end)
    }
}

const _: () = {
    assert!(size_of::<DebugSpan>() == 8);
    assert!(align_of::<DebugSpan>() == 8);
    assert!(offset_of!(DebugSpan, start) == 0);
    assert!(offset_of!(DebugSpan, end) == 4);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_span_roundtrip_and_invariants() {
        let s = DebugSpan::new(10, 42).expect("valid span");
        assert_eq!(s.len(), 32);
        assert!(!s.is_empty());
        assert!(s.contains(10));
        assert!(s.contains(41));
        assert!(!s.contains(42));

        let raw = s.to_le_bytes();
        assert_eq!(DebugSpan::from_le_bytes(raw), Some(s));

        // Inverted span must fail closed.
        assert!(DebugSpan::new(42, 10).is_none());
        let inverted = [42, 0, 0, 0, 10, 0, 0, 0];
        assert!(DebugSpan::from_le_bytes(inverted).is_none());

        let merged = s.merge(DebugSpan::new(4, 18).expect("valid span"));
        assert_eq!(merged, DebugSpan { start: 4, end: 42 });
    }
}
