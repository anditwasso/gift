// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `span`.

use super::*;

fn lc(line: u32, col_utf8: u32, col_utf16: u32) -> LineCol {
    LineCol {
        line,
        col_utf8,
        col_utf16,
    }
}

#[test]
fn debug_span_roundtrip_and_invariants() {
    let s = DebugSpan::new(10, 42).expect("valid span");
    assert_eq!((s.len(), s.is_empty()), (32, false));
    assert!(s.contains(10) && s.contains(41) && !s.contains(42));
    assert_eq!(DebugSpan::from_le_bytes(s.to_le_bytes()), Some(s));
    assert!(
        DebugSpan::new(42, 10).is_none()
            && DebugSpan::from_le_bytes([42, 0, 0, 0, 10, 0, 0, 0]).is_none()
    );
    assert_eq!(
        s.merge(DebugSpan::new(4, 18).expect("valid span")),
        DebugSpan { start: 4, end: 42 }
    );
}

#[test]
fn span_constructors_and_merge() {
    let (f1, f2) = (FileId(1), FileId(2));
    let (a, b, c) = (
        Span::new(f1, 5, 12).expect("a"),
        Span::new(f1, 10, 20).expect("b"),
        Span::new(f2, 0, 4).expect("c"),
    );
    assert_eq!(
        (a.start_pos(), a.end_pos(), a.len(), a.is_empty()),
        (BytePos(5), BytePos(12), 7, false)
    );
    assert!(a.contains(5) && !a.contains(12) && Span::new(f1, 12, 5).is_none());
    assert_eq!(
        (a.merge(b), a.merge(c)),
        (
            Some(Span {
                file: f1,
                start: 5,
                end: 20
            }),
            None
        )
    );
    let dbg = a.to_debug_span();
    assert_eq!(dbg, DebugSpan { start: 5, end: 12 });
    assert_eq!(
        (Span::from_debug_span(f1, dbg), Span::from(dbg)),
        (
            a,
            Span {
                file: FileId::DUMMY,
                start: 5,
                end: 12
            }
        )
    );
}

#[test]
fn line_index_empty_file() {
    let idx = LineIndex::new("");
    assert_eq!((idx.is_empty(), idx.len(), idx.line_count()), (true, 0, 1));
    assert_eq!((idx.line_start(0), idx.line_start(1)), (Some(0), None));
    assert_eq!(
        (idx.line_col(0), idx.line_col(99)),
        (lc(0, 0, 0), lc(0, 0, 0))
    );
}

#[test]
fn line_index_ascii_multiline() {
    let idx = LineIndex::new("let x = 1\nlet y = 2\n");
    assert_eq!(
        (
            idx.line_count(),
            idx.line_start(0),
            idx.line_start(1),
            idx.line_start(2)
        ),
        (3, Some(0), Some(10), Some(20))
    );
    for (off, line, col) in [
        (0, 0, 0),
        (4, 0, 4),
        (9, 0, 9),
        (10, 1, 0),
        (20, 2, 0),
        (500, 2, 0),
    ] {
        assert_eq!(idx.line_col(off), lc(line, col, col));
    }
    assert_eq!(idx.line_col_pos(BytePos(18)), lc(1, 8, 8));
}

#[test]
fn line_index_multibyte_cjk_and_emoji_surrogate_pairs() {
    let idx = LineIndex::with_uri("a中😀b\né🦀文!", "unicode.gift");
    assert_eq!(
        (
            idx.uri(),
            idx.line_count(),
            idx.line_start(0),
            idx.line_start(1)
        ),
        (Some("unicode.gift"), 2, Some(0), Some(10))
    );
    for (off, line, u8_col, u16_col) in [
        (0, 0, 0, 0),
        (1, 0, 1, 1),
        (4, 0, 4, 2),
        (6, 0, 6, 2),
        (8, 0, 8, 4),
        (9, 0, 9, 5),
        (10, 1, 0, 0),
        (12, 1, 2, 1),
        (16, 1, 6, 3),
        (19, 1, 9, 4),
        (20, 1, 10, 5),
    ] {
        assert_eq!(idx.line_col(off), lc(line, u8_col, u16_col));
    }
}
