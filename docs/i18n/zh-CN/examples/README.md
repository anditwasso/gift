> **语言**: [English](../../../../examples/README.md) | **简体中文**

# Gift 示例集（`examples/`）

面向 [Clean Spec v1.0](../../../../spec/README.md) 编写的正向示范程序与语言安全（LangSec）规约目标。负向回归用例与对抗夹具统一存放在 `tests/` 中，与正向示例严格分离。

## 1. 目录结构

```text
examples/
├── README.md
├── v1_showcase/
│   ├── 01_payment_ledger.gift         # Zone A wire-tagged Ledger record + conservation contracts
│   ├── 02_fib_compute.gift            # Zone B deterministic compute & print_i64 output
│   ├── 03_outcome4_async.gift         # Zone B Outcome4 algebra & linear BufLease port workflow
│   ├── 04_ct_mac.gift                 # Zone A branchless constant-time 256-bit MacTag check
│   ├── 05_multifile_stdlib_app.gift   # Zone A std.core.math & std.core.num linking + tree-shaking
│   ├── 06_crypto_ledger_e2e.gift      # Zone A end-to-end authenticated crypto vault ledger
│   └── 07_full_stack_runtime_app.gift # Zone A full-stack stdlib quota & settlement pipeline
└── langsec_http1_framer/
    ├── README.md                      # RFC 9110/9112 anti-smuggling invariants & 5 CVE negative specs
    ├── http1_framer_spec.gift         # Zone A zero-copy Sans-I/O HTTP/1.1 framer target
    └── vectors.json                   # Positive & adversarial HTTP/1.1 test vectors
```

## 2. 可运行示范程序（`examples/v1_showcase/` —— 7 个程序）

核心示范程序的逐步验证演练与确定性虚拟机输出请参阅[60 秒速通快速上手](../docs/tutorials/QUICKSTART.md)；行业领域映射请参阅[领域架构图谱（`D01`–`D10`）](../../../domains/README.md)：

- [`01_payment_ledger.gift`](../../../../examples/v1_showcase/01_payment_ledger.gift)（**Zone A** · [`D01`](../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) · 预期 `main()` = `400`）：带线协议标签（`#1`–`#3`）的 `Ledger` 记录与内联 `always`/`keep`/`never` 守恒不变量。
- [`02_fib_compute.gift`](../../../../examples/v1_showcase/02_fib_compute.gift)（**Zone B** · [`D06`](../../../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) · 预期 `main()` = `42`）：辅助函数组合、递归 `fib(8)` 与确定性 `print_i64` 输出。
- [`03_outcome4_async.gift`](../../../../examples/v1_showcase/03_outcome4_async.gift)（**Zone B** · [`D02`](../../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)、[`D09`](../../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) · 预期 `main()` = `64`）：0 索引四态 `Outcome4` 半格（`0=Ok < 1=Fail < 2=Cancel < 3=Halt`）与线性 `BufLease` 端口工作流。
- [`04_ct_mac.gift`](../../../../examples/v1_showcase/04_ct_mac.gift)（**Zone A** · [`D03`](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · 预期 `main()` = `1`）：基于 XOR-OR 累积的恒定时间 256 位 `MacTag` 校验（零秘密相关分支）。
- [`05_multifile_stdlib_app.gift`](../../../../examples/v1_showcase/05_multifile_stdlib_app.gift)（**Zone A** · [`D04`](../../../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md)、[`D10`](../../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) · 预期 `main()` = `57`）：多文件标准库链接（`std.core.math`、`std.core.num`）、可达性树摇优化与内联契约。
- [`06_crypto_ledger_e2e.gift`](../../../../examples/v1_showcase/06_crypto_ledger_e2e.gift)（**Zone A** · [`D01`](../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)、[`D03`](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · 预期 `main()` = `998`）：端到端认证 `VaultLedger`，融合线协议标签记录、穷尽 `match`、有界 `for` 循环、守恒契约与恒定时间 `AuthTag` 校验。
- [`07_full_stack_runtime_app.gift`](../../../../examples/v1_showcase/07_full_stack_runtime_app.gift)（**Zone A** · [`D01`](../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)、[`D02`](../../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)、[`D05`](../../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) · 预期 `main()` = `215`）：全栈配额与结算管线，融合 `std.core.math` / `std.core.num` 导入、线协议标签结构体、穷尽 `match`、有界 `for` 循环与内联契约。

## 3. 旗舰语言安全（LangSec）规约目标（`examples/langsec_http1_framer/`）

| 文件 | 分区 | 领域映射 | 状态与重点 |
| :--- | :---: | :---: | :--- |
| [`langsec_http1_framer/http1_framer_spec.gift`](../../../../examples/langsec_http1_framer/http1_framer_spec.gift)（[`README.md`](langsec_http1_framer/README.md)、[`vectors.json`](../../../../examples/langsec_http1_framer/vectors.json)） | Zone A | [`D03`](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)、[`D09`](../../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | 零拷贝、Sans-I/O 的 RFC 9110 / RFC 9112 HTTP/1.1 请求成帧与反走私状态机，附带 5 项 CVE 负向变异规约（`CVE-2022-32213`、`CVE-2023-30589`、`CVE-2022-32214`/`32215`、`CVE-2021-40346`、`CVE-2023-25725`）。完整原生降级与任意契约 Wall 2 验证条件（VC）生成追踪于 [`OPEN_GAPS.md`](../../../../OPEN_GAPS.md)。 |

## 4. 已验证的 CLI 工作流（`giftc check`、`giftc verify`、`giftc run`）

可直接对任意示范程序运行静态检查、Wall 2 `GFC3-v1` 证书生成/校验以及 `UpqVm` 确定性虚拟机执行：

```sh
# 1. Static type, memory, effect, and contract checking
giftc check examples/v1_showcase/01_payment_ledger.gift
giftc check examples/v1_showcase/06_crypto_ledger_e2e.gift --llm-compact

# 2. Emit a GFC3-v1 proof certificate and validate with the isolated Wall 2 verifier
giftc verify examples/v1_showcase/01_payment_ledger.gift --emit-gfc3 target/01_payment_ledger.gfc3
gift-verifier --verify-gfc3 target/01_payment_ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift

# 3. Execute deterministically inside UpqVm (deny-by-default CapabilityGate)
giftc run examples/v1_showcase/02_fib_compute.gift
giftc run examples/v1_showcase/05_multifile_stdlib_app.gift
giftc run examples/v1_showcase/06_crypto_ledger_e2e.gift
giftc run examples/v1_showcase/07_full_stack_runtime_app.gift

# 4. Build native/Wasm targets or inspect IR and causal quadruples
giftc build examples/v1_showcase/03_outcome4_async.gift --target elf64 -o target/03_outcome4.out
giftc build examples/v1_showcase/04_ct_mac.gift --target wasm -o target/04_ct_mac.wasm
giftc inspect examples/v1_showcase/01_payment_ledger.gift
```

## 5. 配套教程与领域蓝图

- **教程**：[5 分钟快速上手](../docs/tutorials/01_five_minute_quickstart.md) · [你的第一个可验证状态机](../docs/tutorials/02_your_first_verified_state_machine.md) · [60 秒速通快速上手](../docs/tutorials/QUICKSTART.md)
- **领域架构图谱（`D01`–`D10`）**：[`docs/domains/README.md`](../../../domains/README.md)（另参见 [`D07`](../../../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) 与 [`D08`](../../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) 中的仿真/DSP 与临床安全蓝图）
- **CLI 与信任边界**：[CLI 参考](../../../reference/CLI_REFERENCE.md) · [信任边界](../../../../TRUST_BOUNDARY.md)
