// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `workspace_index` (CST-grounded `GFI2-GUA` early cutoff and `GFTSPAN1` inlay hints).

use super::*;

#[test]
fn early_cutoff_fires_when_only_private_body_changes() {
    let mut idx = WorkspaceIndex::new();
    assert!(idx.update_document("file:///a.gift", "fn add(a: I64) -> I64 { a + 1 }\n"));
    assert!(!idx.update_document("file:///a.gift", "fn add(a: I64) -> I64 { a + 2 }\n"));
    assert_eq!(idx.early_cutoff_hits(), 1);
    assert!(idx.goto_definition("add").is_some());
}

#[test]
fn public_signature_effect_contract_and_import_changes_invalidate_gfi2_gua() {
    let mut idx = WorkspaceIndex::new();
    assert!(idx.update_document(
        "file:///a.gift",
        "bind std.io\nfn add(a: I64) -> I64 { a + 1 }\nalways positive: a >= 0\n"
    ));
    // Effect row change invalidates GFI2-GUA.
    assert!(idx.update_document(
        "file:///a.gift",
        "bind std.io\nfn add(a: I64) -> I64 by Net { a + 1 }\nalways positive: a >= 0\n"
    ));
    // Contract change invalidates GFI2-GUA.
    assert!(idx.update_document(
        "file:///a.gift",
        "bind std.io\nfn add(a: I64) -> I64 by Net { a + 1 }\nalways positive: a >= 1\n"
    ));
    // Import dependency graph change invalidates GFI2-GUA.
    assert!(idx.update_document(
        "file:///a.gift",
        "bind std.net\nfn add(a: I64) -> I64 by Net { a + 1 }\nalways positive: a >= 1\n"
    ));
    assert_eq!(idx.dependent_uris("bind std . net"), vec!["file:///a.gift"]);
    assert_eq!(idx.early_cutoff_hits(), 0);
}

#[test]
fn gftspan1_projection_emits_compiler_decision_inlay_hints() {
    let mut idx = WorkspaceIndex::new();
    let src = "fn transfer(x: I64) -> I64 by Net {\n  let next = { ..x, v: 1 }\n  next\n}\n";
    idx.update_document("file:///tx.gift", src);

    let mut bin = Vec::from(GFTSPAN1_MAGIC);
    let detail = b" [perceus: in-place reuse]";
    bin.extend_from_slice(&35u32.to_le_bytes());
    bin.extend_from_slice(&59u32.to_le_bytes());
    bin.push(CompilerDecisionKind::PerceusReuse.tag());
    bin.extend_from_slice(&(detail.len() as u16).to_le_bytes());
    bin.extend_from_slice(detail);

    let loaded = idx.register_gftspan1("file:///tx.gift", &bin).unwrap();
    assert_eq!(loaded, 1);

    let hints = idx.inlay_hints("file:///tx.gift", None);
    assert!(hints.iter().any(|h| {
        h.kind == CompilerDecisionKind::PerceusReuse && h.label.contains("in-place reuse")
    }));
    assert!(
        hints
            .iter()
            .any(|h| h.kind == CompilerDecisionKind::CalmBarrier)
    );
}

#[test]
fn document_lifecycle_position_mapping_and_word_lookup() {
    let mut idx = WorkspaceIndex::new();
    let (uri, src) = (
        "file:///pos.gift",
        "// 😀\nfn compute(x: I64) -> I64 { x + 1 }\n",
    );
    idx.update_document(uri, src);
    assert_eq!(idx.document_text(uri), Some(src));
    assert_eq!(
        idx.lsp_position_to_byte(
            uri,
            &LspPosition {
                line: 0,
                character_utf16: 5
            }
        ),
        Some(7)
    );
    assert_eq!(
        idx.word_at_position(
            uri,
            &LspPosition {
                line: 1,
                character_utf16: 5
            }
        )
        .as_deref(),
        Some("compute")
    );
    assert!(idx.remove_document(uri));
    assert!(!idx.remove_document(uri));
    assert_eq!(idx.document_text(uri), None);
}

#[test]
fn cst_node_semantic_hash_tracks_per_item_invalidation_and_cost_hints() {
    let mut idx = WorkspaceIndex::new();
    idx.update_document(
        "file:///inc.gift",
        "fn stable(x: I64) -> I64 { x + 1 }\nfn changing(y: I64) -> I64 { y + 1 }\n",
    );
    assert_eq!(idx.invalidated_items_for("file:///inc.gift").len(), 2);

    // Mutate only `changing`, leaving `stable` CST semantic hash untouched.
    idx.update_document(
        "file:///inc.gift",
        "fn stable(x: I64) -> I64 { x + 1 }\nfn changing(y: I64) -> I64 { y + 2 }\n",
    );
    assert_eq!(
        idx.invalidated_items_for("file:///inc.gift"),
        &[String::from("fn:changing")]
    );
    let hints = idx.inlay_hints("file:///inc.gift", None);
    assert!(hints.iter().any(|h| {
        h.kind == CompilerDecisionKind::InferenceCost && h.label.contains("zero-tax")
    }));
}
