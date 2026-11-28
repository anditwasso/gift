// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// 诊断码「实现 / 声明 / 豁免」三方绑定门禁（D1–D5）与扫描器边界的对抗性测试。
#![cfg(test)]

use super::*;

#[test]
fn scanner_rejects_adr_identifier_false_positive() {
    // 真实误判来源：`id: ADR-LINEAGE-MASTER-001-065` 曾被朴素正则捕获成 `E-MASTER-001-065`。
    let found = scan_diagnostic_codes("id: ADR-LINEAGE-MASTER-001-065\n- [x](./ADR-001.md)");
    assert!(found.is_empty(), "ADR 标识符不得被当作诊断码：{found:?}");
}

#[test]
fn scanner_accepts_canonical_diagnostic_shapes() {
    let text = "`E-SYN-BLOCK-BRACE-ONLY` 与 E-M6-WASM-BUDGET，以及 E-W2-HEAP-ALLOC。";
    let found = scan_diagnostic_codes(text);
    let expected: BTreeSet<String> = [
        "E-SYN-BLOCK-BRACE-ONLY",
        "E-M6-WASM-BUDGET",
        "E-W2-HEAP-ALLOC",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(found, expected);
}

#[test]
fn scanner_rejects_degenerate_tokens() {
    for text in ["E-SYN", "E-01", "E--SYN", "E-SYN-", "xE-SYN-A"] {
        let found = scan_diagnostic_codes(text);
        assert!(found.is_empty(), "`{text}` 不应被识别为诊断码：{found:?}");
    }
}

#[test]
fn implemented_scan_counts_quoted_literals_only() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let implemented = collect_implemented_diagnostic_codes(repo_root).expect("扫描 crates/ 失败");
    assert!(
        implemented.contains("E-SYN-BLOCK-BRACE-ONLY"),
        "`E-SYN-BLOCK-BRACE-ONLY` 是已落地诊断，必须被识别为已实现"
    );
    assert!(
        implemented.len() >= 300,
        "实现侧诊断码实测仅 {} 条，低于历史基线 300，疑似扫描规则被削弱",
        implemented.len()
    );
    // 文档注释不是实现判据：`E-M6-INFLIGHT-CONFLICT` 仅出现在 `///` 注释中时应判为未实现。
    // 使用 `concat!` 避免在测试文件自身引入完整双引号字面量污染实现侧扫描。
    let comment_only_code = concat!("E-M6-", "INFLIGHT-CONFLICT");
    assert!(
        !implemented.contains(comment_only_code),
        "`{comment_only_code}` 仅出现在文档注释中，不得被扫描器当作已实现字面量"
    );

    // 独立夹具验证：仅双引号字面量被计入实现集，注释中的反引号/裸诊断码不被计入。
    let dir = std::env::temp_dir().join(format!(
        "gift_diag_scan_only_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("crates/demo/src")).unwrap();
    let fixture_quoted = concat!("E-SYN-", "FIXTURE-QUOTED");
    let fixture_comment = concat!("E-SYN-", "FIXTURE-COMMENT");
    fs::write(
        dir.join("crates/demo/src/lib.rs"),
        format!(
            "/// 文档注释仅提及 `{fixture_comment}`，不是实现判据。\n\
             // 行注释提及 {fixture_comment}\n\
             pub fn emit() -> &'static str {{ \"{fixture_quoted}\" }}\n"
        ),
    )
    .unwrap();
    let scanned = collect_implemented_diagnostic_codes(&dir).expect("扫描夹具 crates/ 失败");
    assert!(
        scanned.contains(fixture_quoted),
        "双引号字面量 `{fixture_quoted}` 必须被识别为已实现：{scanned:?}"
    );
    assert!(
        !scanned.contains(fixture_comment),
        "注释中的 `{fixture_comment}` 不得被识别为已实现：{scanned:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn real_repo_diagnostic_bindings_are_consistent() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    assert!(
        repo_root.join(DIAGNOSTICS_REL).is_file(),
        "`{DIAGNOSTICS_REL}` 是受管基准文件，不得缺失（其存在性同时由 verify_spec_ref_artifacts 强制）"
    );
    let errors = verify_diagnostic_bindings(repo_root);
    assert!(
        errors.is_empty(),
        "真实仓库的诊断三方绑定必须自洽：{errors:#?}"
    );
}

fn write_ledger(dir: &Path, entries: &[(&str, &str, &str)]) {
    let value = serde_json::json!({
        "schema": "gift.diagnostics/1",
        "version": "0.1.0",
        "total": entries.len(),
        "codes": entries
            .iter()
            .map(|(code, owner, declared_in)| serde_json::json!({
                "code": code,
                "status": "pending",
                "owner_spec": owner,
                "declared_in": [declared_in],
                "reason": "测试夹具：规划态",
            }))
            .collect::<Vec<_>>(),
    });
    fs::write(
        dir.join(DIAGNOSTICS_REL),
        serde_json::to_string_pretty(&value).expect("序列化夹具账本失败") + "\n",
    )
    .expect("写入夹具账本失败");
}

#[test]
fn diagnostic_bindings_gate_detects_fabricated_code() {
    // 端到端负例：在一份临时单仓里让层 1 文档声明一个既未实现、也未豁免的码，D3 必须命中。
    let dir = std::env::temp_dir().join(format!(
        "gift_diag_gate_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("docs/spec/ref")).unwrap();
    fs::create_dir_all(dir.join("crates/demo/src")).unwrap();
    fs::write(
        dir.join("docs/spec/M1_TEST.md"),
        "---\nid: SPEC-M1\nstatus: frozen\ncell: c\ndiscipline: d\naxis: a\nowns_goals: []\ncovers_goals: []\n---\n# T\n\n本规范引用 `E-SYN-REAL` 与 `E-SYN-FABRICATED`。\n\n## 1\n",
    )
    .unwrap();
    fs::write(
        dir.join("crates/demo/src/lib.rs"),
        "pub fn f() -> &'static str { \"E-SYN-REAL\" }\n",
    )
    .unwrap();
    write_ledger(&dir, &[]);

    let errors = verify_diagnostic_bindings(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[D3]") && e.contains("E-SYN-FABRICATED")),
        "伪造诊断码必须被 D3 点名：{errors:#?}"
    );
    assert!(
        !errors.iter().any(|e| e.contains("E-SYN-REAL")),
        "已实现诊断不得被误报：{errors:#?}"
    );

    // 把它登记进豁免账本后 D3 消失；再在源码中实现它，D2 必须立刻报"已实现仍豁免"。
    write_ledger(
        &dir,
        &[("E-SYN-FABRICATED", "SPEC-M1", "docs/spec/M1_TEST.md")],
    );
    let after_ledger = verify_diagnostic_bindings(&dir);
    assert!(
        !after_ledger.iter().any(|e| e.starts_with("[D3]")),
        "登记豁免后不应再有 D3：{after_ledger:#?}"
    );

    fs::write(
        dir.join("crates/demo/src/lib.rs"),
        "pub fn f() -> &'static str { \"E-SYN-REAL\" }\npub fn g() -> &'static str { \"E-SYN-FABRICATED\" }\n",
    )
    .unwrap();
    let after_impl = verify_diagnostic_bindings(&dir);
    assert!(
        after_impl
            .iter()
            .any(|e| e.starts_with("[D2]") && e.contains("E-SYN-FABRICATED")),
        "实现后必须强制清理豁免账本（D2）：{after_impl:#?}"
    );

    let _ = fs::remove_dir_all(&dir);
}
