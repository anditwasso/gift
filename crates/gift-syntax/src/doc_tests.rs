// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `doc`.

use super::*;

#[test]
fn parses_all_five_doctest_modes() {
    let src = "\
//! Module docs for arithmetic helpers.
//!
//! ```gift
//! bind x = add(2, 3)
//! check: x == 5
//! ```

/// Adds two integers.
///
/// ```gift,compile_fail(E-TYP-001)
/// bind bad = add(\"a\", 1)
/// ```
///
/// ```gift,verify
/// always comm: add(a, b) == add(b, a)
/// ```
///
/// ```gift,no_run
/// bind huge = add(1000000, 2000000)
/// ```
///
/// ```gift,ignore
/// // pseudocode sketch
/// add(pending, value)
/// ```
fn add(a: Int, b: Int) -> Int {
  a + b
}
";
    let doc = extract_docs("math", src);
    assert_eq!(
        (
            doc.module_docs.len(),
            doc.item_docs.len(),
            doc.doctests.len()
        ),
        (1, 1, 5)
    );
    assert_eq!(
        (
            doc.doctests[0].start_line,
            doc.doctests[0].code_start_line,
            doc.doctests[0].end_line
        ),
        (3, 4, 6)
    );
    assert!(doc.doctests[0].code.contains("bind x = add(2, 3)"));
    assert!(doc.doctests[2].code.contains("always comm"));

    const EXPECTED: &[(DoctestMode, Option<&str>, Option<&str>)] = &[
        (DoctestMode::Run, None, None),
        (DoctestMode::CompileFail, Some("add"), Some("E-TYP-001")),
        (DoctestMode::Verify, Some("add"), None),
        (DoctestMode::NoRun, Some("add"), None),
        (DoctestMode::Ignore, Some("add"), None),
    ];
    for (dt, &(mode, item, err)) in doc.doctests.iter().zip(EXPECTED) {
        assert_eq!(
            (
                dt.mode,
                dt.item_name.as_deref(),
                dt.expected_error.as_deref()
            ),
            (mode, item, err)
        );
    }
}

#[test]
fn ignores_quad_slash_comments_and_non_gift_fences() {
    let src = "\
//// This is a regular line comment, NOT a doc comment.
/// Real doc for `Order`.
/// ```json
/// {\"ignored\": true}
/// ```
/// ```gift,sim
/// bind o = Order.Pending
/// ```
type Order = | Pending | Paid
";
    let blocks = extract_doc_blocks(src);
    assert_eq!((blocks.len(), blocks[0].start_line), (1, 2));
    let attached = blocks[0]
        .attached_item
        .as_ref()
        .expect("should attach to type Order");
    assert_eq!(
        (
            attached.kind.as_str(),
            attached.name.as_str(),
            attached.line
        ),
        ("type", "Order", 9)
    );
    assert_eq!(
        (blocks[0].doctests.len(), blocks[0].doctests[0].mode),
        (1, DoctestMode::Verify)
    );
}

#[test]
fn generates_deterministic_markdown_doc() {
    let src = "\
//! Core ledger primitives.

/// Settles an order.
///
/// ```gift
/// settle(order)
/// ```
fn settle(o: Order) -> Outcome {
  o
}
";
    let md = generate_markdown_doc("ledger", src);
    for needle in [
        "# Module `ledger`",
        "Core ledger primitives.",
        "### `fn settle` (line 8)",
        "| 1 | `run` | 5 | `settle` |",
    ] {
        assert!(md.contains(needle));
    }
    assert_eq!(md, generate_markdown_doc("ledger", src));
}

#[test]
fn mode_info_string_edge_cases() {
    const CASES: &[(&str, Option<DoctestMode>)] = &[
        ("gift", Some(DoctestMode::Run)),
        ("gift,compile_fail", Some(DoctestMode::CompileFail)),
        ("gift,no_run", Some(DoctestMode::NoRun)),
        ("gift,verify", Some(DoctestMode::Verify)),
        ("gift,ignore", Some(DoctestMode::Ignore)),
        ("rust", None),
        ("gift,unknown_mode", None),
    ];
    for &(info, expected) in CASES {
        assert_eq!(
            DoctestMode::parse_info_string(info),
            expected.map(|m| (m, None))
        );
    }
}
