// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `cst`.

use super::{SyntaxKind as SK, *};

fn start(kind: SyntaxKind) -> ParseEvent {
    ParseEvent::StartNode {
        kind,
        forward_parent: None,
    }
}
fn start_fp(kind: SyntaxKind, fp: u32) -> ParseEvent {
    ParseEvent::StartNode {
        kind,
        forward_parent: Some(fp),
    }
}
fn tok(kind: SyntaxKind, text: &str) -> ParseEvent {
    ParseEvent::Token {
        kind,
        text_len: u32::try_from(text.len()).expect("token fits in u32"),
    }
}
fn replay_dual(events: &[ParseEvent], source: &str) -> (CstNode, Vec<SyntaxDiagnostic>, UpqSink) {
    let (mut cst, mut upq) = (CstSink::new(), UpqSink::new());
    replay_events(events, source, &mut DualSink::new(&mut cst, &mut upq));
    let (root, diags) = cst.finish();
    (root, diags, upq)
}

#[test]
fn lossless_roundtrip_and_dual_sink_counts() {
    let source = "/// Adds two numbers\nfn add(a: Int) = a + 1 // trailing\n";
    let fin = ParseEvent::FinishNode;
    let events = vec![
        start(SK::SourceFile),
        start(SK::FnDecl),
        tok(SK::OuterDocComment, "/// Adds two numbers"),
        tok(SK::Newline, "\n"),
        tok(SK::KwFn, "fn"),
        tok(SK::Whitespace, " "),
        tok(SK::LowerIdent, "add"),
        start(SK::ParamList),
        tok(SK::LParen, "("),
        start(SK::Param),
        tok(SK::LowerIdent, "a"),
        tok(SK::Colon, ":"),
        tok(SK::Whitespace, " "),
        start(SK::TypeExpr),
        tok(SK::UpperIdent, "Int"),
        fin.clone(),
        fin.clone(),
        tok(SK::RParen, ")"),
        fin.clone(),
        tok(SK::Whitespace, " "),
        tok(SK::Eq, "="),
        tok(SK::Whitespace, " "),
        start(SK::BinaryExpr),
        start(SK::PathExpr),
        tok(SK::LowerIdent, "a"),
        fin.clone(),
        tok(SK::Whitespace, " "),
        tok(SK::Plus, "+"),
        tok(SK::Whitespace, " "),
        start(SK::LiteralExpr),
        tok(SK::IntLit, "1"),
        fin.clone(),
        fin.clone(),
        tok(SK::Whitespace, " "),
        tok(SK::LineComment, "// trailing"),
        tok(SK::Newline, "\n"),
        ParseEvent::Token {
            kind: SK::VirtualSemi,
            text_len: 0,
        },
        fin.clone(),
        fin,
    ];

    let (root, cst_diags, upq_sink) = replay_dual(&events, source);
    let src_len = u32::try_from(source.len()).expect("source fits in u32");
    assert!(cst_diags.is_empty());
    assert_eq!(root.kind(), SK::SourceFile);
    assert_eq!(root.text_range(), TextRange::new(0, src_len));
    assert_eq!(root.text(), source);
    assert_eq!(root.children().len(), 1);
    assert!(root.tokens().count() > 10);

    let dump = root.dump_tree();
    for needle in ["SourceFile@0..", "FnDecl@0..", "BinaryExpr@"] {
        assert!(dump.contains(needle));
    }
    let c = upq_sink.counts();
    assert_eq!((c.items, c.exprs, c.types, c.error_nodes), (1, 3, 1, 0));
    assert!(upq_sink.diagnostics().is_empty());
    assert_eq!(upq_sink.spine()[0].kind, SK::SourceFile);
    assert_eq!(upq_sink.spine()[0].parent, UPQ_NO_PARENT);
    assert_eq!(upq_sink.spine()[0].end, src_len);
}

#[test]
fn forward_parent_chain_resolution() {
    let source = "a.b()";
    let fin = ParseEvent::FinishNode;
    let events = vec![
        start(SK::SourceFile),
        start_fp(SK::PathExpr, 3),
        tok(SK::LowerIdent, "a"),
        fin.clone(),
        start_fp(SK::FieldExpr, 3),
        tok(SK::Dot, "."),
        tok(SK::LowerIdent, "b"),
        start(SK::CallExpr),
        fin.clone(),
        tok(SK::LParen, "("),
        tok(SK::RParen, ")"),
        fin.clone(),
        fin,
    ];

    let mut cst_sink = CstSink::new();
    replay_events(&events, source, &mut cst_sink);
    let (root, diags) = cst_sink.finish();
    assert!(diags.is_empty());
    assert_eq!(root.text(), source);

    let mut cur = &root;
    for (kind, text) in [
        (SK::CallExpr, "a.b()"),
        (SK::FieldExpr, "a.b"),
        (SK::PathExpr, "a"),
    ] {
        cur = cur.children()[0].as_node().expect("expected nested node");
        assert_eq!((cur.kind(), cur.text().as_str()), (kind, text));
    }
}

#[test]
fn error_node_and_diagnostics_preservation() {
    let source = "bind x = ; 42";
    let fin = ParseEvent::FinishNode;
    let events = vec![
        start(SK::SourceFile),
        start(SK::LocalBindStmt),
        tok(SK::KwBind, "bind"),
        tok(SK::Whitespace, " "),
        tok(SK::LowerIdent, "x"),
        tok(SK::Whitespace, " "),
        tok(SK::Eq, "="),
        tok(SK::Whitespace, " "),
        start(SK::Error),
        ParseEvent::Error {
            msg: "E-LEX-NO-SEMI: explicit semicolons are forbidden".into(),
        },
        tok(SK::Error, ";"),
        fin.clone(),
        tok(SK::Whitespace, " "),
        start(SK::LiteralExpr),
        tok(SK::IntLit, "42"),
        fin.clone(),
        fin.clone(),
        fin,
    ];

    let (root, cst_diags, upq_sink) = replay_dual(&events, source);
    assert_eq!(root.text(), source);
    assert_eq!(cst_diags.len(), 1);
    assert_eq!(cst_diags[0].offset, 9);
    assert!(cst_diags[0].message.contains("E-LEX-NO-SEMI"));

    let bind_node = root.children()[0].as_node().unwrap();
    assert_eq!(bind_node.kind(), SK::LocalBindStmt);
    let err = bind_node
        .child_nodes()
        .find(|n| n.kind() == SK::Error)
        .expect("Error node must be preserved in CST");
    assert_eq!(err.text(), ";");
    assert_eq!(err.text_range(), TextRange::new(9, 10));

    let c = upq_sink.counts();
    assert_eq!((c.stmts, c.exprs, c.error_nodes), (1, 1, 1));
    assert_eq!(upq_sink.diagnostics(), cst_diags.as_slice());
}
