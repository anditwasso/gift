// @spec(SPEC-M5)


//! `gate74`：v2.4 双后端对拍门禁（`ADR-068` §5）。
//!
//! 判据链（每一环都必须独立成立，不接受"总之一致就行"）：
//!
//! 1. `examples/basics/` 的**正例**在默认 `giftc check` 下零诊断；
//! 2. `tests/ui/fail/reject_*.gift` 的**负例**各自命中其声明的诊断码——且该码必须在实现中存在，
//!    不允许用"任意错误"充数；
//! 3. 正例中带执行入口者，`giftc run`（HIR 参考解释器）与 `emit_rust0 → rustc → 运行`
//!    （Rust-0 后端）给出**同一整数结果**。两个后端独立实现同一语义，任一漂移即失败。
//!
//! 为什么这比逐个手写 Rust 参照实现更强：参照实现会与 Gift 源码一起演化，容易"两边同时改错"；
//! 而解释器与 Rust 发射器是两条完全不同的执行路径，只有语义真的一致才会重合。


use std::path::{Path, PathBuf};
use std::process::Command;

use gift_cli::{cmd_check, cmd_run, compile_v24};
use gift_v1_frontend::v27_unified_direct_lower::{emit_rust0, rename_decide};


fn programs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/basics")
}


fn negative_fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/ui/fail")
}


fn negative_programs() -> Vec<PathBuf> {
    let dir = negative_fixtures_dir();
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().and_then(|s| s.to_str()) == Some("gift")
                && name_of(p).starts_with("reject_")
        })
        .collect();
    out.sort();
    out
}


fn programs() -> Vec<PathBuf> {
    let dir = programs_dir();
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
}


fn name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("<unnamed>")
        .to_string()
}


fn is_negative(path: &Path) -> bool {
    let name = name_of(path);
    name.starts_with("reject_") || name.contains("_reject_")
}


/// 负例文件名 → 期望诊断码。新增负例必须在此登记，否则下面的完备性断言会失败。
const NEGATIVE_CODES: &[(&str, &str)] = &[
    ("reject_at_attr.gift", "E-SYN-NO-AT-ATTR"),
    ("reject_undeclared_effect.gift", "E-LOW-UNKNOWN-CALLEE"),
    ("reject_type_mismatch.gift", "E-TYP-MISMATCH"),
    ("reject_non_exhaustive_match.gift", "E-TYP-NON-EXHAUSTIVE-MATCH"),
    ("reject_duration_unit.gift", "E-TYP-UNBOUND-VAR"),
    ("reject_unknown_type.gift", "E-TYP-UNKNOWN-TYPE"),
];


/// 不参与执行对拍的正例：`03` 的入口要穿过 Zone C 端口，解释器按设计拒绝未绑定宿主。
const NON_EXECUTABLE: &[&str] = &["03_port_boundary_audit.gift"];


#[test]
fn gate74_1_positive_programs_check_clean() {
    let mut positives = 0usize;
    for path in programs() {
        if is_negative(&path) {
            continue;
        }
        positives += 1;
        let out = cmd_check(&path, false);
        assert!(
            out.is_ok(),
            "`{}` 必须零诊断通过默认入口，实际：{:?}",
            name_of(&path),
            out.err()
        );
    }
    assert!(
        positives >= 8,
        "正例不足 8 个（实际 {positives}），门禁已退化"
    );
}


#[test]
fn gate74_2_negative_programs_hit_declared_codes() {
    let mut seen: Vec<String> = Vec::new();
    for path in negative_programs() {
        let name = name_of(&path);
        let expected = NEGATIVE_CODES
            .iter()
            .find(|(file, _)| *file == name)
            .map(|(_, code)| *code)
            .unwrap_or_else(|| panic!("负例 `{name}` 未在 NEGATIVE_CODES 登记"));
        let err = cmd_check(&path, false)
            .err()
            .unwrap_or_else(|| panic!("负例 `{name}` 必须被拒绝，实际通过"));
        assert!(
            err.contains(expected),
            "负例 `{name}` 必须命中 `{expected}`，实际诊断：\n{err}"
        );
        seen.push(name);
    }
    assert_eq!(
        seen.len(),
        NEGATIVE_CODES.len(),
        "登记的负例与实际文件数不一致：实际 {seen:?}"
    );
}


#[test]
fn gate74_3_interpreter_and_rust_backend_agree() {
    let sources: Vec<PathBuf> = programs()
        .into_iter()
        .filter(|p| !is_negative(p))
        .filter(|p| !NON_EXECUTABLE.contains(&name_of(p).as_str()))
        .collect();
    assert!(
        sources.len() >= 6,
        "可执行正例不足 6 个（实际 {}）",
        sources.len()
    );

    if Command::new("rustc").arg("--version").output().is_err() {
        println!("HONEST-SKIP: 本机无 rustc，无法做双后端对拍");
        return;
    }

    let work = std::env::temp_dir().join(format!(
        "gift_gate74_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("创建临时目录");

    for path in &sources {
        let name = name_of(path);
        let via_interp = cmd_run(path, 100_000)
            .unwrap_or_else(|e| panic!("`{name}` 解释执行失败：{e}"));

        let src = std::fs::read_to_string(path).expect("读取源码");
        let mut module = compile_v24(&name, &src).unwrap_or_else(|e| panic!("`{name}` 编译失败：{e}"));
        // 合成 `fn main()` 必须与程序内入口同名空间隔离，故先把 `main` 改名。
        rename_decide(&mut module, "main", "gift_entry");
        let emitted = emit_rust0(&module);
        let file = work.join(format!("{name}.rs"));
        let program = format!(
            "#![forbid(unsafe_code)]\n\n{emitted}\nfn main() {{\n    println!(\"{{}}\", gift_entry());\n}}\n"
        );
        std::fs::write(&file, program).expect("写入发射源码");

        let exe = work.join(format!("{name}.exe"));
        let compile = Command::new("rustc")
            .arg("--edition")
            .arg("2024")
            // 文件名以数字开头且含 `.`，不能用作 crate 名；显式指定避免 E0701 类错误。
            .arg("--crate-name")
            .arg("gate74_case")
            .arg("-o")
            .arg(&exe)
            .arg(&file)
            .output()
            .expect("调用 rustc");
        assert!(
            compile.status.success(),
            "`{name}` 的 Rust-0 产物无法编译：\n{}",
            String::from_utf8_lossy(&compile.stderr)
        );

        let run = Command::new(&exe).output().expect("运行编译产物");
        assert!(run.status.success(), "`{name}` 编译产物运行失败：{:?}", run.status);
        let text = String::from_utf8_lossy(&run.stdout);
        let backend: i128 = text
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("`{name}` 后端输出非整数：{text:?}"));
        assert_eq!(
            via_interp, backend,
            "`{name}` 双后端结果不一致：解释器 {via_interp} vs Rust-0 {backend}"
        );
    }

    let _ = std::fs::remove_dir_all(&work);
}


#[test]
fn gate74_4_legacy_surface_is_gone() {
    // 30 关键字表层必须被唯一拒绝码挡下，且**不存在**任何放行开关。
    let dir = std::env::temp_dir().join(format!("gift_gate74_legacy_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("legacy.gift");
    std::fs::write(&file, "fn main() -> Int {\n    return 1200 +? 1;\n}\n").expect("写入 legacy 夹具");
    let err = cmd_check(&file, false)
        .err()
        .expect("legacy 表层必须被拒绝");
    assert!(
        err.contains("E-MIG-LEGACY-SURFACE-REMOVED"),
        "legacy 拒绝码必须为 E-MIG-LEGACY-SURFACE-REMOVED，实际：\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
