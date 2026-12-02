// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `migrate`.

use super::*;

#[test]
fn migrates_all_legacy_v0_constructs_and_records_audit_log() {
    let legacy = "\
/* Header comment
 * describing legacy module
 */
@derive(Eq, Hash)
@allow(shadowing)
type Packet {
  @wire(1) count: usize;
}

fn inspect(user: User?) -> String? {
  bind n: usize = 10;
  bind name = user?.profile_name();
  name;
}
";
    let res = migrate_v0_to_v1(legacy);
    assert!(res.changed);
    let kinds: Vec<MigrationKind> = res.edits.iter().map(|e| e.kind).collect();
    for kind in [
        MigrationKind::BlockCommentToLine,
        MigrationKind::RewriteAtAnnotation,
        MigrationKind::RewriteUsizeType,
        MigrationKind::RemoveSemicolon,
        MigrationKind::RewriteOptionalChain,
    ] {
        assert!(kinds.contains(&kind));
    }
    for expected in [
        "// Header comment",
        "// describing legacy module",
        "} by Eq, Hash",
        "// gift-lint: allow(shadowing, reason = \"migrated from v0 allow\")",
        "#1 count: U64",
        "bind n: U64 = 10",
        "match user {",
        "Some(v) -> Some(v.profile_name())",
    ] {
        assert!(res.output.contains(expected));
    }
    for forbidden in [";", "/*", "?.", "@", "usize"] {
        assert!(!res.output.contains(forbidden));
    }

    let second = migrate_v0_to_v1(&res.output);
    assert!(!second.changed && second.edits.is_empty() && second.output == res.output);
}

#[test]
fn preserves_strings_and_line_comments_verbatim() {
    let src = "\
// Keep legacy mentions in line comments: @derive(Eq); /* ok */ usize a?.b
fn demo() -> String {
  bind msg = \"keep @attr; /* block */ usize a?.b literally\"
  msg
}
";
    let res = migrate_v0_to_v1(src);
    assert!(!res.changed && res.edits.is_empty() && res.output == src);
}

#[test]
fn supports_int_target_for_usize_and_same_line_semicolon_split() {
    let src = "fn f(n: usize) -> usize {\n  bind a = n; bind b = a\n  b\n}\n";
    let opts = MigrateOptions {
        usize_target: UsizeTarget::Int,
    };
    let res = migrate_v0_to_v1_with_options(src, &opts);
    assert!(res.changed);
    assert!(res.output.contains("fn f(n: Int) -> Int"));
    assert!(res.output.contains("  bind a = n\n  bind b = a\n"));

    let second = migrate_v0_to_v1_with_options(&res.output, &opts);
    assert!(!second.changed && second.edits.is_empty() && second.output == res.output);
}

#[test]
fn audit_edit_spans_match_original_source_slices() {
    let src = "bind x: usize = 1;\n";
    let res = migrate_v0_to_v1(src);
    assert_eq!(res.edits.len(), 2);
    for edit in &res.edits {
        assert_eq!(
            (&src[edit.byte_start..edit.byte_end], edit.line),
            (edit.original.as_str(), 1)
        );
    }
    assert_eq!(
        (res.edits[0].kind, res.edits[0].column),
        (MigrationKind::RewriteUsizeType, 9)
    );
    assert_eq!(
        (res.edits[1].kind, res.edits[1].column),
        (MigrationKind::RemoveSemicolon, 18)
    );
}

#[test]
fn migrates_derive_to_trailing_by_and_flags_unsafe() {
    let src = concat!(
        "@derive(Eq, Hash)\n",
        "type Status = {\n",
        "  | #1 Ok\n",
        "  | #2 Err(usize)\n",
        "}\n",
        "unsafe fn raw(n: usize) -> usize { n }\n",
    );
    let res = migrate_v0_to_v1(src);
    assert!(res.changed);
    assert!(res.output.contains("} by Eq, Hash"), "got: {}", res.output);
    assert!(res.output.contains("Err(U64)"), "got: {}", res.output);
    assert!(
        res.output.contains("fn raw(n: U64) -> U64"),
        "got: {}",
        res.output
    );
    assert!(
        res.output.contains("E-SYN-NO-UNSAFE"),
        "got: {}",
        res.output
    );
    assert!(
        res.edits
            .iter()
            .any(|e| e.kind == MigrationKind::RewriteUnsafeKeyword)
    );
    let second = migrate_v0_to_v1(&res.output);
    assert!(!second.changed && second.edits.is_empty() && second.output == res.output);
}
