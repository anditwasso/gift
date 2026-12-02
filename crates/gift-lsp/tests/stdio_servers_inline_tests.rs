// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift_lsp::stdio_servers` (extracted from `src/stdio_servers.rs`).
#![cfg(feature = "industrial-lsp")]

use std::io::Cursor;

use gift_lsp::json_rpc::{read_lsp_frame, write_lsp_frame};
use gift_lsp::{WorkspaceIndex, serve_lsp};

const ERR_INVALID_PARAMS: i64 = -32602;

fn push_frame(buf: &mut Vec<u8>, payload: &str) {
    write_lsp_frame(buf, payload).expect("write LSP frame");
}

fn read_frames(bytes: Vec<u8>) -> Vec<serde_json::Value> {
    let mut cursor = Cursor::new(bytes);
    let mut out = Vec::new();
    while let Some(raw) = read_lsp_frame(&mut cursor).expect("read LSP frame") {
        out.push(serde_json::from_str(&raw).expect("valid JSON-RPC frame"));
    }
    out
}

fn frame_by_id(frames: &[serde_json::Value], id: i64) -> &serde_json::Value {
    frames
        .iter()
        .find(|f| f.get("id").and_then(serde_json::Value::as_i64) == Some(id))
        .expect("response frame with matching id")
}

#[test]
fn lsp_e2e_stdio_ide_features_roundtrip() {
    let doc_a = concat!(
        "type Account = {\n",
        "  #1 balance: I64\n",
        "  #2 owner: String\n",
        "}\n",
        "fn deposit(acc: Account, unused_fee: I64) -> I64 {\n",
        "  acc.balance\n",
        "}\n",
        "bind std.\n",
    );
    let doc_b = concat!(
        "fn main(acct: Account) -> I64 {\n",
        "  deposit(acct, 10)\n",
        "}\n",
    );

    let mut input = Vec::new();
    // 1: initialize
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#,
    );
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    );

    // didOpen doc_a & doc_b
    let open_a = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": "file:///workspace/account.gift",
                "languageId": "gift",
                "version": 1,
                "text": doc_a,
            }
        }
    });
    let open_b = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": "file:///workspace/main.gift",
                "languageId": "gift",
                "version": 1,
                "text": doc_b,
            }
        }
    });
    push_frame(&mut input, &open_a.to_string());
    push_frame(&mut input, &open_b.to_string());

    // 2: completion after `bind std.` (line 7, char 9)
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":7,"character":9}}}"#,
    );
    // 3: completion for struct fields after `acc.` (line 5, char 6 -> right after dot)
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":5,"character":6}}}"#,
    );
    // 4: completion for general context (keywords + in-scope params + functions) at line 5, char 2
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":5,"character":2}}}"#,
    );
    // 5: references for `deposit` with includeDeclaration = true (line 4, char 4)
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4},"context":{"includeDeclaration":true}}}"#,
    );
    // 6: references for `deposit` with includeDeclaration = false
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4},"context":{"includeDeclaration":false}}}"#,
    );
    // 7: prepareRename on valid identifier `deposit`
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4}}}"#,
    );
    // 8: prepareRename on Gift keyword `fn` (line 4, char 0) -> must reject cleanly
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":0}}}"#,
    );
    // 9: rename `deposit` -> `credit` across both workspace documents
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/rename","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"position":{"line":4,"character":4},"newName":"credit"}}"#,
    );
    // 10: codeAction on `unused_fee` (line 4, char 28)
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/codeAction","params":{"textDocument":{"uri":"file:///workspace/account.gift"},"range":{"start":{"line":4,"character":28},"end":{"line":4,"character":38}},"context":{"diagnostics":[]}}}"#,
    );
    // 11: semanticTokens/full on `main.gift`
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":"file:///workspace/main.gift"}}}"#,
    );
    // 12: shutdown + exit
    push_frame(
        &mut input,
        r#"{"jsonrpc":"2.0","id":12,"method":"shutdown"}"#,
    );
    push_frame(&mut input, r#"{"jsonrpc":"2.0","method":"exit"}"#);

    let mut output = Vec::new();
    let mut index = WorkspaceIndex::new();
    let exit_code = serve_lsp(Cursor::new(input), &mut output, &mut index);
    assert_eq!(exit_code, 0);

    let frames = read_frames(output);

    // Verify initialize capabilities
    let init_caps = &frame_by_id(&frames, 1)["result"]["capabilities"];
    assert!(init_caps["completionProvider"].is_object());
    assert_eq!(init_caps["referencesProvider"], serde_json::json!(true));
    assert_eq!(
        init_caps["renameProvider"]["prepareProvider"],
        serde_json::json!(true)
    );
    assert!(init_caps["codeActionProvider"].is_object());
    let legend = &init_caps["semanticTokensProvider"]["legend"];
    assert!(
        legend["tokenTypes"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
    assert!(
        legend["tokenModifiers"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );

    // Verify `bind std.` completions
    let std_items = frame_by_id(&frames, 2)["result"]
        .as_array()
        .expect("std completion array");
    let std_labels: Vec<&str> = std_items
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(std_labels.contains(&"io"));
    assert!(std_labels.contains(&"ledger"));
    assert!(std_labels.contains(&"math"));

    // Verify struct field completions after `acc.`
    let field_items = frame_by_id(&frames, 3)["result"]
        .as_array()
        .expect("field completion array");
    let field_labels: Vec<&str> = field_items
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(field_labels.contains(&"balance"));
    assert!(field_labels.contains(&"owner"));

    // Verify general completions (keywords + in-scope params + functions)
    let gen_items = frame_by_id(&frames, 4)["result"]
        .as_array()
        .expect("general completion array");
    let gen_labels: Vec<&str> = gen_items
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(gen_labels.contains(&"fn"));
    assert!(gen_labels.contains(&"keep"));
    assert!(gen_labels.contains(&"acc"));
    assert!(gen_labels.contains(&"deposit"));

    // Verify workspace references (includeDeclaration = true -> 2 hits across 2 files)
    let refs_all = frame_by_id(&frames, 5)["result"]
        .as_array()
        .expect("references array");
    assert_eq!(refs_all.len(), 2);
    // includeDeclaration = false -> only call site in main.gift
    let refs_no_decl = frame_by_id(&frames, 6)["result"]
        .as_array()
        .expect("references no decl");
    assert_eq!(refs_no_decl.len(), 1);
    assert_eq!(refs_no_decl[0]["uri"], "file:///workspace/main.gift");

    // Verify prepareRename on valid identifier vs keyword
    let prep_ok = &frame_by_id(&frames, 7)["result"];
    assert_eq!(prep_ok["placeholder"], "deposit");
    assert!(prep_ok["range"].is_object());

    let prep_kw = &frame_by_id(&frames, 8)["error"];
    assert_eq!(prep_kw["code"], ERR_INVALID_PARAMS);

    // Verify rename WorkspaceEdit updates both documents
    let changes = frame_by_id(&frames, 9)["result"]["changes"]
        .as_object()
        .expect("changes map");
    assert_eq!(changes.len(), 2);
    assert_eq!(
        changes["file:///workspace/account.gift"][0]["newText"],
        "credit"
    );
    assert_eq!(
        changes["file:///workspace/main.gift"][0]["newText"],
        "credit"
    );

    // Verify codeAction returns all 3 action categories
    let actions = frame_by_id(&frames, 10)["result"]
        .as_array()
        .expect("codeAction array");
    let titles: Vec<&str> = actions.iter().filter_map(|a| a["title"].as_str()).collect();
    assert!(
        titles
            .iter()
            .any(|t| t.contains("Prefix unused identifier `unused_fee` with `_`"))
    );
    assert!(titles.iter().any(|t| t.contains("Format Gift document")));
    assert!(titles.iter().any(|t| t.contains("Insert contract clause")));

    // Verify semanticTokens/full produces valid 5-tuple delta-encoded stream
    let sem_data = frame_by_id(&frames, 11)["result"]["data"]
        .as_array()
        .expect("semanticTokens data array");
    assert!(!sem_data.is_empty());
    assert_eq!(sem_data.len() % 5, 0);
    // First token in main.gift is `fn` at (0, 0), len 2, tokenType 0 (keyword), mod 0
    assert_eq!(sem_data[0], 0);
    assert_eq!(sem_data[1], 0);
    assert_eq!(sem_data[2], 2);
    assert_eq!(sem_data[3], 0);
    assert_eq!(sem_data[4], 0);
    // Second token is `main` on same line (deltaLine=0, deltaStart=3, len=4, tokenType=2 function, mod=1 declaration)
    assert_eq!(sem_data[5], 0);
    assert_eq!(sem_data[6], 3);
    assert_eq!(sem_data[7], 4);
    assert_eq!(sem_data[8], 2);
    assert_eq!(sem_data[9], 1);
}
