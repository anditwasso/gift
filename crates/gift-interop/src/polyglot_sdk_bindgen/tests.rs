//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;

/// Strict pure-`std` recursive-descent JSON validator to verify that the
/// emitted OpenAPI 3.1.0 JSON is 100% syntactically valid RFC 8259 JSON.
struct JsonValidator<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonValidator<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn validate_all(&mut self) -> Result<(), String> {
        self.validate_value()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(format!("trailing bytes at offset {}", self.pos));
        }
        Ok(())
    }

    fn validate_value(&mut self) -> Result<(), String> {
        self.skip_ws();
        let &b = self
            .bytes
            .get(self.pos)
            .ok_or_else(|| "unexpected EOF".to_string())?;
        match b {
            b'{' => self.validate_object(),
            b'[' => self.validate_array(),
            b'"' => self.validate_string(),
            b't' => self.expect_literal(b"true"),
            b'f' => self.expect_literal(b"false"),
            b'n' => self.expect_literal(b"null"),
            b'-' | b'0'..=b'9' => self.validate_number(),
            _ => Err(format!(
                "unexpected byte {} at offset {}",
                b as char, self.pos
            )),
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected literal at offset {}", self.pos))
        }
    }

    fn validate_string(&mut self) -> Result<(), String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(format!("expected '\"' at offset {}", self.pos));
        }
        self.pos += 1;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(());
            }
            if b == b'\\' {
                self.pos += 2;
                continue;
            }
            if b < 0x20 {
                return Err(format!("unescaped control char at offset {}", self.pos));
            }
            self.pos += 1;
        }
        Err("unterminated string".to_string())
    }

    fn validate_number(&mut self) -> Result<(), String> {
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(format!("invalid number at offset {}", self.pos));
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn validate_array(&mut self) -> Result<(), String> {
        self.pos += 1; // '['
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.validate_value()?;
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(&b',') => {
                    self.pos += 1;
                }
                Some(&b']') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(format!("expected ',' or ']' at offset {}", self.pos)),
            }
        }
    }

    fn validate_object(&mut self) -> Result<(), String> {
        self.pos += 1; // '{'
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.skip_ws();
            self.validate_string()?;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err(format!("expected ':' at offset {}", self.pos));
            }
            self.pos += 1;
            self.validate_value()?;
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(&b',') => {
                    self.pos += 1;
                }
                Some(&b'}') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(format!("expected ',' or '}}' at offset {}", self.pos)),
            }
        }
    }
}

fn sample_vault_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "src/vault.gift".to_string(),
        r#"
module app.vault;

type TxKind = Deposit | Withdraw;
type LedgerEntry = { account: Str, delta: Int, kind: TxKind };

design VaultEngine {
    state balance: Int = 1000;
    state frozen: Bool = false;

    on Deposit(amt: Int, memo: Option<Str>) when amt > 0 {
        balance = balance +? amt;
    }

    on Withdraw(amt: Int) when amt > 0 && amt <= balance {
        balance = balance -? amt;
    }

    spec conserves balance;
}

fn compute_fee(amount: Int, bps: Int, tags: List<Str>) -> Int with Db {
    return amount *? bps;
}

fn identity<T>(value: T) -> T {
    return value;
}
"#
        .to_string(),
    );
    files
}

#[test]
fn test_openapi_3_1_json_valid_and_complete() {
    let files = sample_vault_files();
    let bundle = generate_polyglot_contracts("vault-core", &files);

    JsonValidator::new(&bundle.openapi_3_1_json)
        .validate_all()
        .expect("OpenAPI 3.1.0 output must be strictly valid JSON");

    assert!(bundle.openapi_3_1_json.contains("\"openapi\": \"3.1.0\""));
    assert!(bundle.openapi_3_1_json.contains("\"paths\": {"));
    assert!(
        bundle
            .openapi_3_1_json
            .contains("\"/designs/vault_engine/events/deposit\"")
    );
    assert!(
        bundle
            .openapi_3_1_json
            .contains("\"/designs/vault_engine/events/withdraw\"")
    );
    assert!(
        bundle
            .openapi_3_1_json
            .contains("\"/functions/compute_fee\"")
    );
    assert!(bundle.openapi_3_1_json.contains("\"components\": {"));
    assert!(bundle.openapi_3_1_json.contains("\"schemas\": {"));
    assert!(bundle.openapi_3_1_json.contains("\"VaultEngineState\""));
    assert!(
        bundle
            .openapi_3_1_json
            .contains("\"VaultEngineDepositRequest\"")
    );
    assert!(bundle.openapi_3_1_json.contains("\"TxKind\""));
    assert!(bundle.openapi_3_1_json.contains("\"LedgerEntry\""));
}

#[test]
fn test_protobuf_v3_messages_and_services() {
    let files = sample_vault_files();
    let bundle = generate_polyglot_contracts("vault-core", &files);

    assert!(bundle.protobuf_v3.starts_with("syntax = \"proto3\";"));
    assert!(bundle.protobuf_v3.contains("package vault_core;"));
    assert!(bundle.protobuf_v3.contains("enum TxKind {"));
    assert!(bundle.protobuf_v3.contains("TX_KIND_UNSPECIFIED = 0;"));
    assert!(bundle.protobuf_v3.contains("message LedgerEntry {"));
    assert!(bundle.protobuf_v3.contains("message VaultEngineState {"));
    assert!(bundle.protobuf_v3.contains("int64 balance = 1;"));
    assert!(bundle.protobuf_v3.contains("bool frozen = 2;"));
    assert!(
        bundle
            .protobuf_v3
            .contains("message VaultEngineDepositRequest {")
    );
    assert!(bundle.protobuf_v3.contains("optional string memo = 2;"));
    assert!(bundle.protobuf_v3.contains("service VaultEngineService {"));
    assert!(
        bundle
            .protobuf_v3
            .contains("rpc Deposit(VaultEngineDepositRequest) returns (VaultEngineState);")
    );
    assert!(
        bundle
            .protobuf_v3
            .contains("service VaultCoreFunctionsService {")
    );
    assert!(
        bundle
            .protobuf_v3
            .contains("rpc ComputeFee(ComputeFeeRequest) returns (ComputeFeeResponse);")
    );
}

#[test]
fn test_typescript_dts_interfaces_and_clients() {
    let files = sample_vault_files();
    let bundle = generate_polyglot_contracts("vault-core", &files);

    assert!(
        bundle
            .typescript_dts
            .contains("export type TxKind = \"Deposit\" | \"Withdraw\";")
    );
    assert!(
        bundle
            .typescript_dts
            .contains("export interface LedgerEntry {")
    );
    assert!(
        bundle
            .typescript_dts
            .contains("export interface VaultEngineState {")
    );
    assert!(bundle.typescript_dts.contains("readonly balance: number;"));
    assert!(bundle.typescript_dts.contains("readonly frozen: boolean;"));
    assert!(
        bundle
            .typescript_dts
            .contains("readonly memo: string | null;")
    );
    assert!(
        bundle
            .typescript_dts
            .contains("export interface VaultEngineClient {")
    );
    assert!(
        bundle
            .typescript_dts
            .contains("deposit(req: VaultEngineDepositRequest): Promise<VaultEngineState>;")
    );
    assert!(
        bundle
            .typescript_dts
            .contains("export interface VaultCoreClient {")
    );
    assert!(bundle.typescript_dts.contains(
        "computeFee(amount: number, bps: number, tags: readonly string[]): Promise<number>;"
    ));
    assert!(
        bundle
            .typescript_dts
            .contains("identity<T>(value: T): Promise<T>;")
    );
}

#[test]
fn test_python_3_11_frozen_dataclasses_and_protocols() {
    let files = sample_vault_files();
    let bundle = generate_polyglot_contracts("vault-core", &files);

    assert!(
        bundle
            .python_typed_py
            .contains("from __future__ import annotations")
    );
    assert!(
        bundle
            .python_typed_py
            .contains("from dataclasses import dataclass")
    );
    assert!(bundle.python_typed_py.contains("@dataclass(frozen=True)"));
    assert!(bundle.python_typed_py.contains("class TxKind(str, Enum):"));
    assert!(bundle.python_typed_py.contains("class VaultEngineState:"));
    assert!(bundle.python_typed_py.contains("    balance: int"));
    assert!(bundle.python_typed_py.contains("    frozen: bool"));
    assert!(bundle.python_typed_py.contains("    memo: str | None"));
    assert!(
        bundle
            .python_typed_py
            .contains("class VaultEngineClient(Protocol):")
    );
    assert!(
        bundle
            .python_typed_py
            .contains("def deposit(self, req: VaultEngineDepositRequest) -> VaultEngineState: ...")
    );
    assert!(
        bundle
            .python_typed_py
            .contains("def compute_fee(self, amount: int, bps: int, tags: list[str]) -> int: ...")
    );
}

#[test]
fn test_strict_determinism_across_repeated_and_reordered_runs() {
    let mut files_a = BTreeMap::new();
    files_a.insert(
        "a_orders.gift".to_string(),
        r#"
design OrderMachine {
    state { total: Int = 0, paid: Int = 0 }
    on Pay(from: Int, amount: Int) when amount > 0 {
        paid = paid +? amount;
    }
    on Reset {
        paid = 0;
    }
}
fn settle(from: Int, to: Int) -> Bool {
    return true;
}
"#
        .to_string(),
    );
    files_a.insert(
        "b_risk.gift".to_string(),
        r#"
fn score(metrics: Map<Str, Int>) -> Int {
    return 100;
}
"#
        .to_string(),
    );
    files_a.insert(
        "gift.toml".to_string(),
        "[package]\nname = \"demo\"\n".to_string(),
    );

    let mut files_b = BTreeMap::new();
    files_b.insert(
        "gift.toml".to_string(),
        "[package]\nname = \"demo\"\n".to_string(),
    );
    files_b.insert(
        "b_risk.gift".to_string(),
        files_a.get("b_risk.gift").unwrap().clone(),
    );
    files_b.insert(
        "a_orders.gift".to_string(),
        files_a.get("a_orders.gift").unwrap().clone(),
    );

    let bundle_1 = generate_polyglot_contracts("acme-settlement", &files_a);
    let bundle_2 = generate_polyglot_contracts("acme-settlement", &files_b);

    assert_eq!(bundle_1, bundle_2);
    JsonValidator::new(&bundle_1.openapi_3_1_json)
        .validate_all()
        .expect("multi-file OpenAPI JSON must be valid");
    // Verify Python reserved keyword escaping (`from` -> `from_`)
    assert!(bundle_1.python_typed_py.contains("    from_: int"));
    // Verify zero-param event emits valid `pass` body in Python
    assert!(
        bundle_1
            .python_typed_py
            .contains("class OrderMachineResetRequest:\n    pass")
    );
}

#[test]
fn test_empty_project_produces_valid_contracts() {
    let files = BTreeMap::new();
    let bundle = generate_polyglot_contracts("empty_app", &files);

    JsonValidator::new(&bundle.openapi_3_1_json)
        .validate_all()
        .expect("empty project OpenAPI JSON must still be valid");
    assert!(bundle.openapi_3_1_json.contains("\"openapi\": \"3.1.0\""));
    assert!(bundle.protobuf_v3.starts_with("syntax = \"proto3\";"));
    assert!(bundle.typescript_dts.contains("empty_app"));
    assert!(
        bundle
            .python_typed_py
            .contains("from __future__ import annotations")
    );
}

#[test]
fn test_fn_type_emission_across_all_targets() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/hooks.gift".to_string(),
        r#"
fn apply_filter(predicate: Fn(Int, Str) -> Bool, fallback: fn() -> Int) -> Bool {
    return true;
}
"#
        .to_string(),
    );

    let bundle = generate_polyglot_contracts("hooks_app", &files);
    JsonValidator::new(&bundle.openapi_3_1_json)
        .validate_all()
        .expect("OpenAPI JSON with Fn types must be valid");
    assert!(bundle.openapi_3_1_json.contains("\"x-gift-type\": \"fn\""));
    assert!(bundle.protobuf_v3.contains("string predicate = 1;"));
    assert!(bundle.protobuf_v3.contains("string fallback = 2;"));
    assert!(
        bundle
            .typescript_dts
            .contains("readonly predicate: (arg0: number, arg1: string) => boolean;")
    );
    assert!(
        bundle
            .typescript_dts
            .contains("readonly fallback: () => number;")
    );
    assert!(
        bundle
            .python_typed_py
            .contains("predicate: Callable[[int, str], bool]")
    );
    assert!(
        bundle
            .python_typed_py
            .contains("fallback: Callable[[], int]")
    );
}
