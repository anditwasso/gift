// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
//! Unit and end-to-end framed session tests for the Gift v1 LSP server.

use std::io::{self, Cursor};

use super::navigation::{cursor_byte_offset, find_active_call_at_position};
use super::protocol::p1_escape_json;
use super::*;

use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_COL_NONDETERMINISTIC, ERR_E_LIT_DURATION_NO_DAYS, ERR_E_SYN_NO_AT_ATTR,
};
const ERR_SYN_UNBALANCED_BRACE: &str = "E-SYN-UNBALANCED-BRACE";

fn frame(json: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{}", json.len(), json)
}

fn read_all_frames(buf: &[u8]) -> Vec<String> {
    let mut cursor = Cursor::new(buf);
    let mut frames = Vec::new();
    while let Some(msg) = read_lsp_frame(&mut cursor).expect("valid LSP frame") {
        frames.push(msg);
    }
    frames
}

#[test]
fn full_framed_stdio_session_initialize_didopen_hover_formatting_shutdown_exit() {
    let sample_src = "fn main() -> Int {\nlet x: Int = 10;\nx +? 5\n}\n";
    let escaped_src = escape_json_string(sample_src);

    let mut input_stream = String::new();
    // 1. initialize
    input_stream.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#,
    ));
    // 2. textDocument/didOpen
    input_stream.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///app/main.gift","languageId":"gift","version":1,"text":"{escaped_src}"}}}}}}"#
    )));
    // 3. textDocument/hover on `Int` (line 0, char 14)
    input_stream.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///app/main.gift"},"position":{"line":0,"character":14}}}"#,
    ));
    // 4. textDocument/formatting
    input_stream.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///app/main.gift"},"options":{"tabSize":4,"insertSpaces":true}}}"#,
    ));
    // 5. shutdown
    input_stream.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":4,"method":"shutdown","params":null}"#,
    ));
    // 6. exit
    input_stream.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let reader = Cursor::new(input_stream.into_bytes());
    let mut output_bytes: Vec<u8> = Vec::new();

    run_stdio_loop(reader, &mut output_bytes).expect("stdio loop succeeds");

    let responses = read_all_frames(&output_bytes);
    assert_eq!(responses.len(), 5, "expected 5 framed LSP messages");

    // 1. Verify initialize capabilities
    assert!(responses[0].contains(r#""id":1"#));
    assert!(responses[0].contains(r#""textDocumentSync":2"#));
    assert!(responses[0].contains(r#""hoverProvider":true"#));
    assert!(responses[0].contains(r#""documentFormattingProvider":true"#));
    assert!(responses[0].contains(r#""definitionProvider":true"#));
    assert!(responses[0].contains(r#""inlayHintProvider":true"#));

    // 2. Verify didOpen publishDiagnostics (clean valid Gift program -> 0 diagnostics)
    assert!(responses[1].contains(r#""method":"textDocument/publishDiagnostics""#));
    assert!(responses[1].contains(r#""uri":"file:///app/main.gift""#));
    assert!(responses[1].contains(r#""diagnostics":[]"#));

    // 3. Verify hover markdown for `Int`
    assert!(responses[2].contains(r#""id":2"#));
    assert!(responses[2].contains(r#""kind":"markdown""#));
    assert!(responses[2].contains("128-bit exact integer"));

    // 4. Verify formatting TextEdit indents the body by 4 spaces
    assert!(responses[3].contains(r#""id":3"#));
    assert!(responses[3].contains(r#"    let x: Int = 10;\n    x +? 5\n"#));

    // 5. Verify shutdown returns null result
    assert_eq!(responses[4], r#"{"jsonrpc":"2.0","id":4,"result":null}"#);
}

#[test]
fn diagnostics_detect_forbidden_at_hashmap_day_duration_and_unbalanced_braces() {
    let bad_src = concat!(
        "@inline\n",
        "fn bad() -> Int {\n",
        "    let m: HashMap<Int, Int> = 0;\n",
        "    let ttl = 1d;\n",
        "    if true {\n",
        "        1\n",
        "}\n"
    );

    let diags = check_gift_document(bad_src);
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();

    assert!(
        codes.contains(&ERR_E_SYN_NO_AT_ATTR),
        "missing @ diag: {codes:?}"
    );
    assert!(
        codes.contains(&ERR_E_COL_NONDETERMINISTIC),
        "missing HashMap diag: {codes:?}"
    );
    assert!(
        codes.contains(&ERR_E_LIT_DURATION_NO_DAYS),
        "missing 1d diag: {codes:?}"
    );
    assert!(
        codes.contains(&ERR_SYN_UNBALANCED_BRACE),
        "missing brace diag: {codes:?}"
    );
}

#[test]
fn did_change_updates_document_and_republishes_diagnostics() {
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);

    let open_msg = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///ledger.gift","text":"@bad\nfn main() -> Int { 1 }"}}}"#;
    let out_open = server.handle_message(open_msg);
    assert_eq!(out_open.len(), 1);
    assert!(out_open[0].contains(ERR_E_SYN_NO_AT_ATTR));

    let change_msg = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///ledger.gift","version":2},"contentChanges":[{"text":"fn main() -> Int { 1 +? 2 }"}]}}"#;
    let out_change = server.handle_message(change_msg);
    assert_eq!(out_change.len(), 1);
    assert!(out_change[0].contains(r#""diagnostics":[]"#));
    assert_eq!(
        server
            .documents()
            .get("file:///ledger.gift")
            .map(String::as_str),
        Some("fn main() -> Int { 1 +? 2 }")
    );
}

#[test]
fn hover_covers_core_gift_keywords_and_types() {
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let src = "design Ledger {\n    spec conserves Decimal BTreeMap\n}\n";
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///d.gift","text":"{}"}}}}}}"#,
        escape_json_string(src)
    );
    server.handle_message(&open);

    let cases = [
        (0usize, 1usize, "deterministic state machine"),
        (1usize, 5usize, "formal specification"),
        (1usize, 10usize, "conservation invariant"),
        (1usize, 20usize, "Fixed-scale exact decimal"),
        (1usize, 28usize, "Ordered key-value map"),
    ];

    for (idx, (line, col, expected_snippet)) in cases.iter().enumerate() {
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"textDocument/hover","params":{{"textDocument":{{"uri":"file:///d.gift"}},"position":{{"line":{},"character":{}}}}}}}"#,
            idx + 10,
            line,
            col
        );
        let resp = server.handle_message(&req);
        assert_eq!(resp.len(), 1);
        assert!(
            resp[0].contains(expected_snippet),
            "expected `{expected_snippet}` in hover response: {}",
            resp[0]
        );
    }
}

#[test]
fn decimal_literal_with_d_suffix_is_not_flagged_as_day_duration() {
    let src = "fn price() -> Int {\n    let p = 10.50d;\n    1\n}\n";
    let diags = check_gift_document(src);
    assert!(
        !diags.iter().any(|d| d.code == ERR_E_LIT_DURATION_NO_DAYS),
        "decimal literal `10.50d` must not trigger {ERR_E_LIT_DURATION_NO_DAYS}: {diags:?}"
    );
}

#[test]
fn definition_locates_local_function_declaration() {
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let src = "fn helper() -> Int { 42 }\nfn main() -> Int { helper() }\n";
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///def.gift","text":"{}"}}}}}}"#,
        escape_json_string(src)
    );
    server.handle_message(&open);

    let req = r#"{"jsonrpc":"2.0","id":99,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///def.gift"},"position":{"line":1,"character":21}}}"#;
    let resp = server.handle_message(req);
    assert_eq!(resp.len(), 1);
    assert!(resp[0].contains(r#""uri":"file:///def.gift""#));
    assert!(resp[0].contains(r#""line":0,"character":3"#));
}

#[test]
fn unified_inlay_hint_hover_formatting_and_counterexample_diagnostics_end_to_end() {
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let src = "\
unit Escrow3 {
  buyer: Int
  seller: Int
  fee: Int
}

decide main() -> Int {
  1
}
";
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///escrow.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(src)
    );
    let open_res = server.handle_message(&open);
    assert!(
        open_res[0].contains(r#""diagnostics":[]"#),
        "unexpected diags: {}",
        open_res[0]
    );

    let inlay_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/inlayHint","params":{"textDocument":{"uri":"file:///escrow.gift"}}}"#;
    let inlay_resp = server.handle_message(inlay_req);
    assert_eq!(inlay_resp.len(), 1);
    assert!(
        inlay_resp[0].contains("Wall2"),
        "expected Wall2 badge: {}",
        inlay_resp[0]
    );

    let hover_req = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///escrow.gift"},"position":{"line":1,"character":3}}}"#;
    let hover_resp = server.handle_message(hover_req);
    assert!(
        hover_resp[0].contains("buyer"),
        "expected buyer dynamic hover: {}",
        hover_resp[0]
    );

    let fmt_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///escrow.gift"},"options":{"tabSize":4,"insertSpaces":true}}}"#;
    let fmt_resp = server.handle_message(fmt_req);
    assert!(
        fmt_resp[0].contains("unit Escrow3 {"),
        "expected canonical P-1 brace fmt: {}",
        fmt_resp[0]
    );

    // Forbidden `@` attribute produces canonical P-1 diagnostic
    let bad = "@bad\nunit Vault { buyer: Int }\n";
    let bad_msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///escrow.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
        escape_json_string(bad)
    );
    let bad_resp = server.handle_message(&bad_msg);
    assert!(
        bad_resp[0].contains(ERR_E_SYN_NO_AT_ATTR),
        "expected P-1 @ diag: {}",
        bad_resp[0]
    );
}

#[test]
fn p1_jsonrpc_initialize_didopen_ok_and_error_diagnostics() {
    // 1. initialize
    let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#;
    let init_resp =
        handle_p1_jsonrpc_message(init_req).expect("initialize must return JSON-RPC response");
    assert!(init_resp.contains(r#""id":1"#), "init: {init_resp}");
    assert!(
        init_resp.contains(r#""hoverProvider":true"#),
        "init: {init_resp}"
    );
    assert!(
        init_resp.contains(r#""name":"gift-p1-lsp""#),
        "init: {init_resp}"
    );

    // 2. didOpen with valid P-1 source -> empty diagnostics
    let valid_p1 = "\
type Order(id: Int, amount: Int)

unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    never balance < 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}
";
    let open_ok = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///p1/vault.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
        p1_escape_json(valid_p1)
    );
    let ok_resp =
        handle_p1_jsonrpc_message(&open_ok).expect("didOpen must return publishDiagnostics");
    assert!(
        ok_resp.contains(r#""method":"textDocument/publishDiagnostics""#),
        "ok_resp: {ok_resp}"
    );
    assert!(
        ok_resp.contains(r#""uri":"file:///p1/vault.gift""#),
        "ok_resp: {ok_resp}"
    );
    assert!(
        ok_resp.contains(r#""diagnostics":[]"#),
        "expected empty diagnostics for valid P-1 source: {ok_resp}"
    );

    // 3. didOpen with invalid P-1 source (forbidden `@` and `;`) -> non-empty error diagnostics
    let bad_p1 = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
    let open_bad = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///p1/bad.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
        p1_escape_json(bad_p1)
    );
    let bad_resp =
        handle_p1_jsonrpc_message(&open_bad).expect("didOpen error must return publishDiagnostics");
    assert!(
        bad_resp.contains(r#""method":"textDocument/publishDiagnostics""#),
        "bad_resp: {bad_resp}"
    );
    assert!(
        !bad_resp.contains(r#""diagnostics":[]"#),
        "expected non-empty diagnostics for invalid P-1 source: {bad_resp}"
    );
    assert!(
        bad_resp.contains(r#""severity":1"#),
        "expected error severity in diagnostics: {bad_resp}"
    );

    // 4. didChange, hover (P-1 22 keywords + 3 zones), shutdown, exit
    let change_ok = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///p1/bad.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
        p1_escape_json(valid_p1)
    );
    let change_resp =
        handle_p1_jsonrpc_message(&change_ok).expect("didChange must return publishDiagnostics");
    assert!(
        change_resp.contains(r#""diagnostics":[]"#),
        "expected clean diagnostics after didChange fix: {change_resp}"
    );

    let hover_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///p1/vault.gift"},"position":{"line":0,"character":1}}}"#;
    let hover_resp = handle_p1_jsonrpc_message(hover_req).expect("hover must return markdown docs");
    assert!(
        hover_resp.contains("`type`"),
        "hover on `type`: {hover_resp}"
    );
    assert!(
        hover_resp.contains("nominal record"),
        "hover on `type`: {hover_resp}"
    );

    let hover_fn_req = r#"{"jsonrpc":"2.0","id":20,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///p1/vault.gift"},"position":{"line":9,"character":5}}}"#;
    let hover_fn_resp =
        handle_p1_jsonrpc_message(hover_fn_req).expect("hover on settle must return signature");
    assert!(
        hover_fn_resp.contains("settle"),
        "hover on `settle`: {hover_fn_resp}"
    );

    let shutdown_resp =
        handle_p1_jsonrpc_message(r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#)
            .expect("shutdown must return null result");
    assert_eq!(shutdown_resp, r#"{"jsonrpc":"2.0","id":3,"result":null}"#);
    assert_eq!(
        handle_p1_jsonrpc_message(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#),
        None
    );
}

#[test]
fn p1_framed_stdio_loop_roundtrip_initialize_didopen_shutdown_exit() {
    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///p1/bad.gift","text":"@bad\nfn f() -> Int { 1; }"}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut output: Vec<u8> = Vec::new();
    run_p1_stdio_loop_io(Cursor::new(input.into_bytes()), &mut output)
        .expect("P-1 framed stdio loop must succeed");
    let frames = read_all_frames(&output);
    assert_eq!(frames.len(), 3, "expected init + diagnostics + shutdown");
    assert!(frames[0].contains(r#""name":"gift-p1-lsp""#));
    assert!(frames[1].contains(r#""method":"textDocument/publishDiagnostics""#));
    assert!(!frames[1].contains(r#""diagnostics":[]"#));
    assert_eq!(frames[2], r#"{"jsonrpc":"2.0","id":2,"result":null}"#);
}

#[test]
fn incremental_db_early_cutoff_rechecks_only_changed_fn_and_skips_downstream() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static CHECK_CALLS: AtomicUsize = AtomicUsize::new(0);
    fn counting_checker(src: &str) -> Vec<LspDiagnostic> {
        CHECK_CALLS.fetch_add(1, Ordering::SeqCst);
        check_gift_document(src)
    }

    CHECK_CALLS.store(0, Ordering::SeqCst);
    let mut db = IncrementalLspDb::with_checker(counting_checker);

    let provider_v1 =
        "module provider;\n\nfn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2\n}\n";
    let consumer_v1 = "use provider;\n\nfn run() -> Int {\n    10\n}\n";

    let o1 = db.update_document_incremental("file:///provider.gift", provider_v1);
    assert_eq!(o1.revision, 1);
    assert!(!o1.early_cutoff);
    assert!(!o1.cache_hit);
    assert!(o1.diagnostics.is_empty());

    let o2 = db.update_document_incremental("file:///consumer.gift", consumer_v1);
    assert_eq!(o2.revision, 1);
    assert!(o2.diagnostics.is_empty());
    assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 2);

    // Edit ONLY `beta`'s body while keeping top-level interface_digest unchanged.
    let provider_v2 =
        "module provider;\n\nfn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2 +? 3\n}\n";
    let o3 = db.update_document_incremental("file:///provider.gift", provider_v2);
    assert!(
        o3.early_cutoff,
        "expected Early-Cutoff hit on fn-body-only edit"
    );
    assert!(!o3.cache_hit);
    assert_eq!(o3.revision, 2);
    assert_eq!(o3.interface_digest, o1.interface_digest);
    assert_eq!(o3.changed_functions, vec!["beta".to_string()]);
    assert!(
        o3.rechecked_dependents.is_empty(),
        "downstream consumer must be skipped on Early-Cutoff"
    );
    assert!(o3.diagnostics.is_empty());
    assert_eq!(
        CHECK_CALLS.load(Ordering::SeqCst),
        3,
        "checker must run only once for the single changed function"
    );
    assert_eq!(
        db.document("file:///consumer.gift").unwrap().revision,
        1,
        "consumer revision must remain unchanged on Early-Cutoff"
    );
    assert_eq!(db.metrics().early_cutoff_hits, 1);
    assert_eq!(db.metrics().incremental_rechecks, 1);
    assert_eq!(db.metrics().cache_hits, 1);
    assert_eq!(db.metrics().downstream_rechecks, 0);

    // Identical content must hit exact document cache with zero checker calls.
    let o4 = db.update_document_incremental("file:///provider.gift", provider_v2);
    assert!(o4.cache_hit);
    assert!(!o4.early_cutoff);
    assert_eq!(o4.revision, 2);
    assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 3);
    assert_eq!(db.metrics().cache_hits, 2);
    assert_eq!(db.metrics().incremental_rechecks, 1);
}

#[test]
fn incremental_db_interface_change_rechecks_downstream_dependents() {
    let mut db = IncrementalLspDb::new();
    let provider_v1 = "module math;\n\nfn add(a: Int) -> Int {\n    a\n}\n";
    let consumer_v1 = "use math;\n\nfn main() -> Int {\n    1\n}\n";

    let p1 = db.update_document_incremental("file:///math.gift", provider_v1);
    let c1 = db.update_document_incremental("file:///app.gift", consumer_v1);
    assert_eq!(p1.revision, 1);
    assert_eq!(c1.revision, 1);

    // Change top-level function signature -> interface_digest changes -> downstream rechecked.
    let provider_v2 = "module math;\n\nfn add(a: Int, b: Int) -> Int {\n    a +? b\n}\n";
    let p2 = db.update_document_incremental("file:///math.gift", provider_v2);
    assert!(!p2.early_cutoff);
    assert_ne!(p2.interface_digest, p1.interface_digest);
    assert_eq!(p2.revision, 2);
    assert_eq!(
        p2.rechecked_dependents,
        vec!["file:///app.gift".to_string()]
    );
    assert_eq!(db.document("file:///app.gift").unwrap().revision, 2);
    assert_eq!(db.metrics().downstream_rechecks, 1);
    assert_eq!(db.metrics().early_cutoff_hits, 0);
}

#[test]
fn lsp_server_did_change_and_stdio_loop_trigger_incremental_early_cutoff() {
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let v1 = "fn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2\n}\n";
    let v2_bad = "fn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    let m: HashMap<Int, Int> = 0;\n    2\n}\n";
    let v3_fixed = "fn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2 +? 3\n}\n";

    let mut input = String::new();
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///inc.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(v1)
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///inc.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
        escape_json_string(v2_bad)
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///inc.gift","version":3}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
        escape_json_string(v3_fixed)
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///inc.gift","version":4}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
        escape_json_string(v3_fixed)
    )));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut output: Vec<u8> = Vec::new();
    run_stdio_loop_with_server(&mut server, Cursor::new(input.into_bytes()), &mut output)
        .expect("incremental stdio loop succeeds");

    let frames = read_all_frames(&output);
    assert_eq!(
        frames.len(),
        4,
        "expected 4 publishDiagnostics notifications"
    );
    assert!(frames[0].contains(r#""diagnostics":[]"#));
    assert!(
        frames[1].contains(ERR_E_COL_NONDETERMINISTIC),
        "expected incremental fn-body diagnostic: {}",
        frames[1]
    );
    assert!(
        frames[1].contains(r#""line":5"#),
        "expected exact shifted line 5 in diagnostic: {}",
        frames[1]
    );
    assert!(frames[2].contains(r#""diagnostics":[]"#));
    assert!(frames[3].contains(r#""diagnostics":[]"#));

    let metrics = server.incremental_metrics();
    assert_eq!(metrics.early_cutoff_hits, 2);
    assert_eq!(metrics.incremental_rechecks, 2);
    assert_eq!(metrics.cache_hits, 3);
    let doc_state = server
        .incremental_db()
        .document("file:///inc.gift")
        .expect("document tracked in IncrementalLspDb");
    assert_eq!(doc_state.revision, 3);
    assert_eq!(doc_state.fn_body_digests.len(), 2);
    assert!(doc_state.fn_body_digests.contains_key("alpha"));
    assert!(doc_state.fn_body_digests.contains_key("beta"));
}
#[test]
fn completion_dot_member_access_resolves_entity_fields_and_deterministic_methods() {
    let mut db = IncrementalLspDb::new();
    let src = "\
type Order(id: Int, amount: Decimal, items: Vec<Int>)

fn process(order: Order) -> Int {
    order.
    order.items.
    for i in (0..10).
}
";
    let _ = db.update_document_incremental("file:///order.gift", src);

    // 1. `order.` -> exact fields of `Order` (id, amount, items), zero unrelated noise
    let order_items = db.complete_at_position("file:///order.gift", 3, 10);
    let order_labels: Vec<&str> = order_items.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(order_labels, vec!["amount", "id", "items"]);
    assert!(
        order_items
            .iter()
            .all(|c| c.kind == LspCompletionKind::Field)
    );

    // 2. `order.items.` -> chained field type `Vec<Int>` deterministic methods
    let vec_items = db.complete_at_position("file:///order.gift", 4, 16);
    let vec_labels: Vec<&str> = vec_items.iter().map(|c| c.label.as_str()).collect();
    assert!(
        vec_labels.contains(&"rev"),
        "missing .rev(): {vec_labels:?}"
    );
    assert!(
        vec_labels.contains(&"step"),
        "missing .step(): {vec_labels:?}"
    );
    assert!(
        vec_labels.contains(&"indexed"),
        "missing .indexed(): {vec_labels:?}"
    );
    assert!(
        vec_labels.contains(&"len"),
        "missing .len(): {vec_labels:?}"
    );

    // 3. `(0..10).` -> deterministic range iterator methods
    let range_items = db.complete_at_position("file:///order.gift", 5, 21);
    let range_labels: Vec<&str> = range_items.iter().map(|c| c.label.as_str()).collect();
    assert!(
        range_labels.contains(&"rev"),
        "missing range .rev(): {range_labels:?}"
    );
    assert!(
        range_labels.contains(&"step"),
        "missing range .step(): {range_labels:?}"
    );
    assert!(
        range_labels.contains(&"indexed"),
        "missing range .indexed(): {range_labels:?}"
    );
}

#[test]
fn completion_leading_dot_variants_for_else_and_eq_have_zero_noise() {
    let mut db = IncrementalLspDb::new();
    let src = "\
type OrderStatus = Pending | Paid | Cancelled
type PaymentError = InsufficientFunds | CardExpired | FraudBlocked

fn settle(status: OrderStatus, balance: Int) -> Outcome<Int, PaymentError> {
    check balance > 0 else .
    when status == .
}
";
    let _ = db.update_document_incremental("file:///settle.gift", src);

    // 1. `else .` -> ONLY `PaymentError` variants (0 noise, no `OrderStatus` or keywords)
    let else_items = db.complete_at_position("file:///settle.gift", 4, 28);
    let else_labels: Vec<&str> = else_items.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        else_labels,
        vec!["CardExpired", "FraudBlocked", "InsufficientFunds"]
    );
    assert!(
        else_items
            .iter()
            .all(|c| c.kind == LspCompletionKind::EnumMember)
    );

    // 2. `status == .` -> ONLY `OrderStatus` variants (0 noise, no `PaymentError` or keywords)
    let eq_items = db.complete_at_position("file:///settle.gift", 5, 20);
    let eq_labels: Vec<&str> = eq_items.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(eq_labels, vec!["Cancelled", "Paid", "Pending"]);
    assert!(
        eq_items
            .iter()
            .all(|c| c.kind == LspCompletionKind::EnumMember)
    );
}

#[test]
fn completion_top_level_and_statement_anchors_include_keywords_and_prelude() {
    let mut db = IncrementalLspDb::new();
    let src = "\nfn demo() -> Int {\n    \n}\n";
    let _ = db.update_document_incremental("file:///anchors.gift", src);

    // Top-level anchor (line 0, col 0)
    let top_items = db.complete_at_position("file:///anchors.gift", 0, 0);
    let top_labels: Vec<&str> = top_items.iter().map(|c| c.label.as_str()).collect();
    for kw in [
        "type",
        "fn",
        "port",
        "bind",
        "Untrusted",
        "Outcome",
        "Option",
        "Decimal",
    ] {
        assert!(
            top_labels.contains(&kw),
            "missing top-level anchor `{kw}` in {top_labels:?}"
        );
    }

    // Statement-level anchor inside fn body (line 2, col 4)
    let stmt_items = db.complete_at_position("file:///anchors.gift", 2, 4);
    let stmt_labels: Vec<&str> = stmt_items.iter().map(|c| c.label.as_str()).collect();
    for kw in [
        "bind",
        "check",
        "when",
        "match",
        "for",
        "Untrusted",
        "Outcome",
        "Option",
        "Decimal",
    ] {
        assert!(
            stmt_labels.contains(&kw),
            "missing statement anchor `{kw}` in {stmt_labels:?}"
        );
    }
}

#[test]
fn incremental_db_did_close_revision_cap_and_lru_eviction_bound_memory() {
    fn noop_checker(_src: &str) -> Vec<LspDiagnostic> {
        Vec::new()
    }

    let mut db = IncrementalLspDb::with_checker(noop_checker);

    // 1. Revision history cap (`MAX_REVISION_HISTORY = 64`)
    for rev in 1..=80usize {
        let src = format!("fn f() -> Int {{ {rev} }}\n");
        let _ = db.update_document_incremental("file:///rev_cap.gift", &src);
    }
    let hist = db.revision_history("file:///rev_cap.gift");
    assert_eq!(hist.len(), MAX_REVISION_HISTORY);
    assert_eq!(hist.first().unwrap().revision, 17);
    assert_eq!(hist.last().unwrap().revision, 80);

    // 2. `close_document` immediately releases document cache & revision history
    assert!(db.close_document("file:///rev_cap.gift"));
    assert!(!db.close_document("file:///rev_cap.gift"));
    assert!(db.document("file:///rev_cap.gift").is_none());
    assert!(db.revision_history("file:///rev_cap.gift").is_empty());
    assert_eq!(db.metrics().closed_documents, 1);

    // 3. LRU eviction cap (`MAX_OPEN_DOCUMENTS = 512`)
    let total_docs = MAX_OPEN_DOCUMENTS + 8;
    for i in 0..total_docs {
        let uri = format!("file:///doc_{i:04}.gift");
        let _ = db.update_document_incremental(&uri, "fn f() -> Int { 1 }\n");
    }
    assert_eq!(db.open_document_count(), MAX_OPEN_DOCUMENTS);
    assert_eq!(db.metrics().evicted_documents, 8);
    // Oldest 8 documents (0..8) were evicted, newest 512 remain
    assert!(db.document("file:///doc_0000.gift").is_none());
    assert!(db.document("file:///doc_0007.gift").is_none());
    assert!(db.document("file:///doc_0008.gift").is_some());
    assert!(
        db.document(&format!("file:///doc_{:04}.gift", total_docs - 1))
            .is_some()
    );
}

#[test]
fn stdio_loop_dispatches_completion_and_did_close() {
    let src = "\
type ErrKind = BadInput | Timeout

fn run() -> Outcome<Int, ErrKind> {
    check true else .
}
";
    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///ide.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(src)
    )));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///ide.gift"},"position":{"line":3,"character":21}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///ide.gift"}}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///ide.gift"},"position":{"line":3,"character":21}}}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut server = LspServer::new();
    let mut output: Vec<u8> = Vec::new();
    run_stdio_loop_with_server(&mut server, Cursor::new(input.into_bytes()), &mut output)
        .expect("stdio loop with completion & didClose succeeds");

    let frames = read_all_frames(&output);
    assert_eq!(
        frames.len(),
        5,
        "expected init + didOpen diag + completion + didClose diag + post-close completion"
    );
    assert!(
        frames[0].contains(r#""completionProvider""#),
        "init missing completionProvider: {}",
        frames[0]
    );
    assert!(
        frames[2].contains("BadInput"),
        "expected BadInput variant: {}",
        frames[2]
    );
    assert!(
        frames[2].contains("Timeout"),
        "expected Timeout variant: {}",
        frames[2]
    );
    assert!(
        frames[3].contains(r#""diagnostics":[]"#),
        "didClose must clear diagnostics"
    );
    assert!(
        frames[4].contains(r#""result":[]"#),
        "post-close completion must be empty: {}",
        frames[4]
    );
    assert!(
        server
            .incremental_db()
            .document("file:///ide.gift")
            .is_none()
    );
    assert_eq!(server.incremental_metrics().closed_documents, 1);
}

#[test]
fn lsp_3_17_code_action_quick_fixes_and_capabilities() {
    let src = "\
bind prelude = std.prelude.prelude
fn validate(x: Int) -> Outcome<Int, ErrKind> {
    when x > 0 { Ok(x) } else { Err(InvalidAmount) }
    let y = x;
    Ok(y)
}
";
    let mut server = LspServer::new();
    let init_resp =
        server.handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
    assert!(
        init_resp[0].contains(r#""codeActionProvider":true"#),
        "init: {}",
        init_resp[0]
    );
    assert!(
        init_resp[0].contains(r#""documentSymbolProvider":true"#),
        "init: {}",
        init_resp[0]
    );
    assert!(
        init_resp[0].contains(r#""referencesProvider":true"#),
        "init: {}",
        init_resp[0]
    );
    assert!(
        init_resp[0].contains(r#""signatureHelpProvider""#),
        "init: {}",
        init_resp[0]
    );

    let open_msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_ca.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(src)
    );
    let _ = server.handle_message(&open_msg);

    let ca_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{"textDocument":{"uri":"file:///w010_ca.gift"},"range":{"start":{"line":0,"character":0},"end":{"line":4,"character":0}},"context":{"diagnostics":[]}}}"#;
    let ca_resp = server.handle_message(ca_req);
    assert_eq!(ca_resp.len(), 1);
    assert!(
        ca_resp[0].contains("check x > 0 else .InvalidAmount"),
        "ca: {}",
        ca_resp[0]
    );
    assert!(
        ca_resp[0].contains("Remove redundant prelude `bind prelude`"),
        "ca: {}",
        ca_resp[0]
    );
    assert!(
        ca_resp[0].contains("Replace legacy `let` with `bind`"),
        "ca: {}",
        ca_resp[0]
    );
    assert!(
        ca_resp[0].contains("Remove legacy trailing semicolon"),
        "ca: {}",
        ca_resp[0]
    );

    // Also verify P-1 JSON-RPC handler advertises all 4 capabilities and returns Fix-It edits
    let p1_init =
        handle_p1_jsonrpc_message(r#"{"jsonrpc":"2.0","id":10,"method":"initialize","params":{}}"#)
            .expect("p1 initialize response");
    assert!(
        p1_init.contains(r#""codeActionProvider":true"#),
        "p1 init: {p1_init}"
    );
    assert!(
        p1_init.contains(r#""documentSymbolProvider":true"#),
        "p1 init: {p1_init}"
    );
    assert!(
        p1_init.contains(r#""referencesProvider":true"#),
        "p1 init: {p1_init}"
    );
    assert!(
        p1_init.contains(r#""signatureHelpProvider""#),
        "p1 init: {p1_init}"
    );

    let _ = handle_p1_jsonrpc_message(&open_msg);
    let p1_ca = handle_p1_jsonrpc_message(ca_req).expect("p1 codeAction response");
    assert!(
        p1_ca.contains("check x > 0 else .InvalidAmount"),
        "p1 ca: {p1_ca}"
    );
}

#[test]
fn lsp_3_17_document_symbol_extracts_top_level_declarations() {
    let src = "\
type Order(id: Int, amount: Int)

port Ledger {
    fn record(id: Int) -> Bool
}

unit Vault {
    balance: Int = 0
}

bind MAX_FEE: Int = 50

fn settle(o: Order) -> Int {
    bind local_fee = 5
    o.amount - local_fee
}
";
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let open_msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_sym.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(src)
    );
    let _ = server.handle_message(&open_msg);

    let sym_req = r#"{"jsonrpc":"2.0","id":20,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///w010_sym.gift"}}}"#;
    let sym_resp = server.handle_message(sym_req);
    assert_eq!(sym_resp.len(), 1);
    let parsed: Value = serde_json::from_str(&sym_resp[0]).expect("valid JSON");
    let arr = parsed["result"].as_array().expect("symbol array");
    assert_eq!(
        arr.len(),
        5,
        "expected 5 top-level symbols, got: {}",
        sym_resp[0]
    );
    assert_eq!(arr[0]["name"], "Order");
    assert_eq!(arr[0]["selectionRange"]["start"]["line"], 0);
    assert_eq!(arr[0]["selectionRange"]["start"]["character"], 5);
    assert_eq!(arr[1]["name"], "Ledger");
    assert_eq!(arr[1]["range"]["start"]["line"], 2);
    assert_eq!(arr[1]["range"]["end"]["line"], 4);
    assert_eq!(arr[2]["name"], "Vault");
    assert_eq!(arr[3]["name"], "MAX_FEE");
    assert_eq!(arr[4]["name"], "settle");
    assert_eq!(arr[4]["range"]["start"]["line"], 12);
    assert_eq!(arr[4]["range"]["end"]["line"], 15);
    assert!(
        !sym_resp[0].contains("local_fee"),
        "nested bind must not appear: {}",
        sym_resp[0]
    );

    let _ = handle_p1_jsonrpc_message(&open_msg);
    let p1_sym = handle_p1_jsonrpc_message(sym_req).expect("p1 documentSymbol response");
    assert!(p1_sym.contains(r#""name":"Order""#), "p1 sym: {p1_sym}");
    assert!(p1_sym.contains(r#""name":"settle""#), "p1 sym: {p1_sym}");
}

#[test]
fn lsp_3_17_references_scans_all_open_documents_with_token_boundaries() {
    let doc_a = "\
type Order(id: Int)
type OrderItem(qty: Int)
// Order in comment
fn make_order() -> Order {
    bind label = \"Order\"
    Order(1)
}
";
    let doc_b = "\
fn process(o: Order) -> Order {
    o
}
";
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let open_a = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_ref_a.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(doc_a)
    );
    let open_b = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_ref_b.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(doc_b)
    );
    let _ = server.handle_message(&open_a);
    let _ = server.handle_message(&open_b);

    // Cursor on `Order` at line 0, char 6 in doc_a
    let ref_req = r#"{"jsonrpc":"2.0","id":30,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///w010_ref_a.gift"},"position":{"line":0,"character":6},"context":{"includeDeclaration":true}}}"#;
    let ref_resp = server.handle_message(ref_req);
    assert_eq!(ref_resp.len(), 1);
    let parsed: Value = serde_json::from_str(&ref_resp[0]).expect("valid JSON");
    let locs = parsed["result"].as_array().expect("locations array");
    // Expected: doc_a lines 0, 3, 5 + doc_b line 0 (two occurrences) = 5 total
    assert_eq!(
        locs.len(),
        5,
        "expected 5 exact token matches: {}",
        ref_resp[0]
    );
    assert_eq!(locs[0]["uri"], "file:///w010_ref_a.gift");
    assert_eq!(locs[0]["range"]["start"]["line"], 0);
    assert_eq!(locs[1]["range"]["start"]["line"], 3);
    assert_eq!(locs[2]["range"]["start"]["line"], 5);
    assert_eq!(locs[3]["uri"], "file:///w010_ref_b.gift");
    assert_eq!(locs[3]["range"]["start"]["line"], 0);
    assert_eq!(locs[4]["uri"], "file:///w010_ref_b.gift");
    assert_eq!(locs[4]["range"]["start"]["line"], 0);
    assert!(
        locs[3]["range"]["start"]["character"].as_u64().unwrap()
            < locs[4]["range"]["start"]["character"].as_u64().unwrap()
    );

    let _ = handle_p1_jsonrpc_message(&open_a);
    let _ = handle_p1_jsonrpc_message(&open_b);
    let p1_ref = handle_p1_jsonrpc_message(ref_req).expect("p1 references response");
    assert!(
        p1_ref.contains("file:///w010_ref_a.gift"),
        "p1 ref: {p1_ref}"
    );
    assert!(
        p1_ref.contains("file:///w010_ref_b.gift"),
        "p1 ref: {p1_ref}"
    );
}

#[test]
fn lsp_3_17_signature_help_active_signature_and_parameter_index() {
    let src = "\
fn transfer(from: Int, to: Int, amount: Int) -> Bool {
    amount > 0
}

fn main() -> Bool {
    transfer(1, 2, 100)
}
";
    let mut server = LspServer::new();
    let _ = server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let open_msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_sig.gift","version":1,"text":"{}"}}}}}}"#,
        escape_json_string(src)
    );
    let _ = server.handle_message(&open_msg);

    // Cursor on 2nd argument (`2`, line 5, character 16) -> activeParameter == 1
    let sig_req_1 = r#"{"jsonrpc":"2.0","id":40,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"file:///w010_sig.gift"},"position":{"line":5,"character":16}}}"#;
    let resp_1 = server.handle_message(sig_req_1);
    assert_eq!(resp_1.len(), 1);
    let parsed_1: Value = serde_json::from_str(&resp_1[0]).expect("valid JSON");
    assert_eq!(parsed_1["result"]["activeSignature"], 0);
    assert_eq!(parsed_1["result"]["activeParameter"], 1);
    let sig0 = &parsed_1["result"]["signatures"][0];
    assert_eq!(
        sig0["label"],
        "fn transfer(from: Int, to: Int, amount: Int) -> Bool"
    );
    let params_arr = sig0["parameters"].as_array().expect("parameters array");
    assert_eq!(params_arr.len(), 3);
    assert_eq!(params_arr[0]["label"], "from: Int");
    assert_eq!(params_arr[1]["label"], "to: Int");
    assert_eq!(params_arr[2]["label"], "amount: Int");

    // Cursor on 3rd argument (`100`, line 5, character 20) -> activeParameter == 2
    let sig_req_2 = r#"{"jsonrpc":"2.0","id":41,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"file:///w010_sig.gift"},"position":{"line":5,"character":20}}}"#;
    let _ = handle_p1_jsonrpc_message(&open_msg);
    let p1_sig = handle_p1_jsonrpc_message(sig_req_2).expect("p1 signatureHelp response");
    let parsed_p1: Value = serde_json::from_str(&p1_sig).expect("valid P-1 JSON");
    assert_eq!(parsed_p1["result"]["activeParameter"], 2);
    assert_eq!(
        parsed_p1["result"]["signatures"][0]["label"],
        "fn transfer(from: Int, to: Int, amount: Int) -> Bool"
    );
}

#[test]
fn cursor_byte_offset_multibyte_utf8_and_surrogate_pairs_never_panic() {
    let src = "// \u{4E2D}\u{6587}\u{6CE8}\u{91CA} + 🦀 emoji\nfn transfer(a: Int, b: Int) -> Int { a + b }\n// café 🦀\n";

    // Sweep every line and every column past line length, verifying every offset is a valid char boundary
    // and slicing `&src[..off]` never panics.
    for line in 0..4 {
        for col in 0..80 {
            if let Some(off) = cursor_byte_offset(src, line, col) {
                assert!(
                    src.is_char_boundary(off),
                    "line={line} col={col} produced non-char-boundary offset {off}"
                );
                let _ = &src[..off];
            }
        }
    }

    // Exact UTF-16 column checks on line 0: `"// \u{4E2D}\u{6587}\u{6CE8}\u{91CA} + 🦀 emoji"`
    // "// " = 3 bytes / 3 UTF-16 units
    // "\u{4E2D}" = 3 bytes / 1 UTF-16 unit -> col 4 is byte 6
    assert_eq!(cursor_byte_offset(src, 0, 3), Some(3));
    assert_eq!(cursor_byte_offset(src, 0, 4), Some(6));

    // On line 2: `"// café 🦀"` -> "// caf" (6 bytes, 6 UTF-16), "é" (2 bytes, 1 UTF-16), " " (1 byte, 1 UTF-16), "🦀" (4 bytes, 2 UTF-16)
    let line2_start = src.find("// café").expect("line 2 start");
    assert_eq!(cursor_byte_offset(src, 2, 7), Some(line2_start + 8));
    // Col 9 lands inside the 2-unit UTF-16 surrogate pair for '🦀' (starts at UTF-16 col 8, byte +9): must snap to char boundary.
    let mid_emoji = cursor_byte_offset(src, 2, 9).expect("mid-emoji offset");
    assert!(src.is_char_boundary(mid_emoji));
    assert_eq!(mid_emoji, line2_start + 9);
    // Col 10 is right after '🦀' (byte +13).
    assert_eq!(cursor_byte_offset(src, 2, 10), Some(line2_start + 13));

    // Signature help on a document with multi-byte UTF-8 prefixes must not panic.
    let _ = find_active_call_at_position("// \u{4E2D}\u{6587}🦀\nfn f() { transfer(1, 2) }", 0, 4);
    let call =
        find_active_call_at_position("// \u{4E2D}\u{6587}🦀\nfn f() { transfer(1, 2) }", 1, 20);
    assert_eq!(call, Some(("transfer".to_string(), 1)));
}

#[test]
fn read_lsp_frame_rejects_oversized_header_line() {
    let oversized_line = format!(
        "X-Pad: {}\r\n\r\n",
        "A".repeat(MAX_LSP_HEADER_LINE_BYTES + 32)
    );
    let mut cursor = Cursor::new(oversized_line.into_bytes());
    let err = read_lsp_frame(&mut cursor).expect_err("oversized header line must fail");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert!(
        err.to_string().contains("MAX_LSP_HEADER_LINE_BYTES"),
        "unexpected error: {err}"
    );
}

#[test]
fn read_lsp_frame_rejects_excessive_header_count_and_endless_blank_lines() {
    let mut many_headers = String::new();
    for i in 0..=MAX_LSP_HEADER_COUNT {
        many_headers.push_str(&format!("X-H-{i}: v\r\n"));
    }
    many_headers.push_str("Content-Length: 2\r\n\r\n{}");
    let mut cursor = Cursor::new(many_headers.into_bytes());
    let err = read_lsp_frame(&mut cursor).expect_err("too many headers must fail");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert!(
        err.to_string().contains("MAX_LSP_HEADER_COUNT"),
        "unexpected error: {err}"
    );

    let endless_blanks = "\r\n".repeat(MAX_LSP_HEADER_COUNT + 2);
    let mut blank_cursor = Cursor::new(endless_blanks.into_bytes());
    let blank_err = read_lsp_frame(&mut blank_cursor).expect_err("endless blank lines must fail");
    assert_eq!(blank_err.kind(), io::ErrorKind::InvalidData);
    assert!(
        blank_err.to_string().contains("MAX_LSP_HEADER_COUNT"),
        "unexpected error: {blank_err}"
    );
}

#[test]
fn utf16_conversion_and_non_ascii_word_def_ref_diag_ranges_are_exact() {
    let line = "/* \u{4E2D}\u{6587}🦀 */ fn calc(x: Int) -> Int";
    // "/* " = 3 bytes / 3 UTF-16
    // "\u{4E2D}\u{6587}" = 6 bytes / 2 UTF-16
    // "🦀" = 4 bytes / 2 UTF-16
    // " */ " = 4 bytes / 4 UTF-16
    // Total prefix before `fn`: 17 bytes, 11 UTF-16 code units.
    assert_eq!(utf16_col_to_byte_offset(line, 11), 17);
    assert_eq!(byte_offset_to_utf16_col(line, 17), 11);
    // Mid-surrogate pair inside '🦀' (UTF-16 col 6) snaps safely to byte 9.
    assert_eq!(utf16_col_to_byte_offset(line, 6), 9);
    assert_eq!(byte_offset_to_utf16_col(line, 10), 5);
    // Past-end clamping never panics.
    assert_eq!(utf16_col_to_byte_offset(line, 9999), line.len());

    // `calc` starts at UTF-16 col 14 (byte 20)
    assert_eq!(extract_word_at(line, 0, 14).as_deref(), Some("calc"));

    // Diagnostic range & severity: real token span for `HashMap` + ERROR vs WARNING
    let diag_src = "fn f() -> Int { let m: HashMap<Int, Int> = 0; }";
    let hm_byte = diag_src.find("HashMap").expect("HashMap byte");
    let err_diag = LspDiagnostic::new(0, hm_byte, ERR_E_COL_NONDETERMINISTIC, "forbidden HashMap");
    let warn_diag = LspDiagnostic::new(0, hm_byte, "W-STYLE-UNUSED", "unused variable");
    let pub_json =
        format_publish_diagnostics("file:///utf16.gift", Some(diag_src), &[err_diag, warn_diag]);
    let parsed: Value = serde_json::from_str(&pub_json).expect("valid publishDiagnostics JSON");
    let ds = parsed["params"]["diagnostics"]
        .as_array()
        .expect("diagnostics array");
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0]["severity"], 1); // ERROR
    assert_eq!(ds[0]["range"]["start"]["character"], hm_byte as u64);
    assert_eq!(
        ds[0]["range"]["end"]["character"],
        (hm_byte + "HashMap".len()) as u64
    );
    assert_eq!(ds[1]["severity"], 2); // WARNING
}

#[test]
fn incremental_content_changes_apply_utf16_ranges_and_full_fallback() {
    let initial = "fn greet() -> Text {\n    // \u{4E2D}\u{6587}🦀\n    bind x = 1\n}\n";
    let changes = vec![
        json!({
            "range": {
                "start": { "line": 1, "character": 9 },
                "end": { "line": 1, "character": 11 }
            },
            "text": "ok"
        }),
        json!({
            "range": {
                "start": { "line": 2, "character": 13 },
                "end": { "line": 2, "character": 14 }
            },
            "text": "42"
        }),
    ];
    let updated = apply_incremental_content_changes(initial, &changes);
    assert_eq!(
        updated,
        "fn greet() -> Text {\n    // \u{4E2D}\u{6587}ok\n    bind x = 42\n}\n"
    );

    // Full-document fallback when `range` is omitted
    let full =
        apply_incremental_content_changes(&updated, &[json!({ "text": "fn z() -> Int { 0 }\n" })]);
    assert_eq!(full, "fn z() -> Int { 0 }\n");
}

#[test]
fn document_symbols_build_hierarchical_children_for_unit_and_type() {
    let src = "\
unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    fn deposit(amount: Int) -> Int {
        bind local_tmp = amount
        balance + local_tmp
    }
}

type Account {
    owner: Text
    limit: Int
}
";
    let syms = compute_document_symbols(src);
    assert_eq!(syms.len(), 2);
    assert_eq!(syms[0].name, "Vault");
    let vault_children: Vec<&str> = syms[0].children.iter().map(|c| c.name.as_str()).collect();
    assert!(
        vault_children.contains(&"balance"),
        "missing field: {vault_children:?}"
    );
    assert!(
        vault_children.contains(&"always balance >= 0"),
        "missing always: {vault_children:?}"
    );
    assert!(
        vault_children.contains(&"keep balance >= old(balance)"),
        "missing keep: {vault_children:?}"
    );
    assert!(
        vault_children.contains(&"deposit"),
        "missing method: {vault_children:?}"
    );
    assert!(
        !vault_children.contains(&"local_tmp"),
        "local bind must not leak into children"
    );

    assert_eq!(syms[1].name, "Account");
    let acct_children: Vec<&str> = syms[1].children.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(acct_children, vec!["owner", "limit"]);
}

#[test]
fn p1_handler_supports_didsave_cancel_prepare_rename_and_cross_doc_rename() {
    let doc_a = "\
type Invoice(total: Int)
// Invoice in comment
fn make_inv() -> Invoice {
    bind label = \"Invoice\"
    Invoice(10)
}
";
    let doc_b = "fn audit(inv: Invoice) -> Invoice { inv }\n";

    let open_a = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///ren_a.gift","version":1,"text":"{}"}}}}}}"#,
        p1_escape_json(doc_a)
    );
    let open_b = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///ren_b.gift","version":1,"text":"{}"}}}}}}"#,
        p1_escape_json(doc_b)
    );
    let _ = handle_p1_jsonrpc_message(&open_a);
    let _ = handle_p1_jsonrpc_message(&open_b);

    // $/cancelRequest returns None cleanly
    assert_eq!(
        handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":999}}"#
        ),
        None
    );

    // textDocument/didSave republishes diagnostics
    let save_resp = handle_p1_jsonrpc_message(
        r#"{"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{"uri":"file:///ren_a.gift"}}}"#,
    )
    .expect("didSave must publish diagnostics");
    assert!(save_resp.contains(r#""method":"textDocument/publishDiagnostics""#));

    // prepareRename on `Invoice` (line 0, col 6)
    let prep_resp = handle_p1_jsonrpc_message(
        r#"{"jsonrpc":"2.0","id":70,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///ren_a.gift"},"position":{"line":0,"character":6}}}"#,
    )
    .expect("prepareRename response");
    let prep_val: Value = serde_json::from_str(&prep_resp).expect("valid JSON");
    assert_eq!(prep_val["result"]["placeholder"], "Invoice");
    assert_eq!(prep_val["result"]["range"]["start"]["character"], 5);
    assert_eq!(prep_val["result"]["range"]["end"]["character"], 12);

    // prepareRename on keyword `type` (line 0, col 1) -> null
    let kw_prep = handle_p1_jsonrpc_message(
        r#"{"jsonrpc":"2.0","id":71,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///ren_a.gift"},"position":{"line":0,"character":1}}}"#,
    )
    .expect("keyword prepareRename response");
    assert!(
        kw_prep.contains(r#""result":null"#),
        "keyword must not be renamable: {kw_prep}"
    );

    // rename `Invoice` -> `Receipt` across both open docs, skipping comment & string literal
    let ren_resp = handle_p1_jsonrpc_message(
        r#"{"jsonrpc":"2.0","id":72,"method":"textDocument/rename","params":{"textDocument":{"uri":"file:///ren_a.gift"},"position":{"line":0,"character":6},"newName":"Receipt"}}"#,
    )
    .expect("rename response");
    let ren_val: Value = serde_json::from_str(&ren_resp).expect("valid JSON");
    let edits_a = ren_val["result"]["changes"]["file:///ren_a.gift"]
        .as_array()
        .expect("edits in doc_a");
    let edits_b = ren_val["result"]["changes"]["file:///ren_b.gift"]
        .as_array()
        .expect("edits in doc_b");
    // doc_a: line 0, line 2, line 4 (skips comment on line 1 and string literal on line 3)
    assert_eq!(edits_a.len(), 3, "expected 3 edits in doc_a: {ren_resp}");
    assert_eq!(edits_b.len(), 2, "expected 2 edits in doc_b: {ren_resp}");
    assert_eq!(edits_a[0]["newText"], "Receipt");
}

#[test]
fn lsp_3_17_lifecycle_gate_enforces_initialize_and_shutdown() {
    let mut server = LspServer::new();

    // Request before `initialize` -> -32002 (ServerNotInitialized)
    let pre_init = server.handle_message(
        r#"{"jsonrpc":"2.0","id":1,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.gift"},"position":{"line":0,"character":0}}}"#,
    );
    assert_eq!(pre_init.len(), 1);
    let pre_val: Value = serde_json::from_str(&pre_init[0]).expect("valid JSON error");
    assert_eq!(pre_val["error"]["code"], -32002);

    // Notification before `initialize` (other than `exit`) -> dropped
    let pre_notif = server.handle_message(
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.gift","text":"fn f() -> Int { 1 }"}}}"#,
    );
    assert!(pre_notif.is_empty());

    // `initialize` succeeds
    let init_resp =
        server.handle_message(r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#);
    assert_eq!(init_resp.len(), 1);
    assert!(server.is_initialized());

    // `shutdown` succeeds with null result
    let shutdown_resp =
        server.handle_message(r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#);
    assert_eq!(shutdown_resp.len(), 1);
    assert!(server.is_shutdown_requested());

    // Non-`exit` request after `shutdown` -> -32600 (InvalidRequest)
    let post_shutdown = server.handle_message(
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.gift"},"position":{"line":0,"character":0}}}"#,
    );
    assert_eq!(post_shutdown.len(), 1);
    let post_val: Value = serde_json::from_str(&post_shutdown[0]).expect("valid JSON error");
    assert_eq!(post_val["error"]["code"], -32600);

    // `exit` after `shutdown` is permitted and marks server for exit
    let exit_resp = server.handle_message(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#);
    assert!(exit_resp.is_empty());
    assert!(server.should_exit());
}

#[test]
fn lsp_server_config_parameterizes_limits_and_indent() {
    let cfg = LspServerConfig {
        max_message_bytes: 16,
        max_header_line_bytes: 64,
        max_header_count: 4,
        max_revision_history: 2,
        max_open_documents: 2,
        format_indent_spaces: 2,
        target_derived_stack_bound_bytes: 32_768,
    };
    let mut db = IncrementalLspDb::with_config(check_gift_document, cfg);
    assert_eq!(db.config(), cfg);

    db.update_document_incremental("file:///1.gift", "fn a() -> Int { 1 }");
    db.update_document_incremental("file:///2.gift", "fn b() -> Int { 2 }");
    db.update_document_incremental("file:///3.gift", "fn c() -> Int { 3 }");
    assert_eq!(db.open_document_count(), 2);

    let oversized_frame = b"Content-Length: 32\r\n\r\n01234567890123456789012345678901";
    let mut cursor = io::Cursor::new(&oversized_frame[..]);
    assert!(read_lsp_frame_with_config(&mut cursor, cfg).is_err());

    let formatted = format_gift_source_with_indent("fn f() {\n1\n}\n", 2);
    assert_eq!(formatted, "fn f() {\n  1\n}\n");
}
