> **语言**: [English](../../../../benchmarks/README.md) | **简体中文**

# Gift 四维可证伪基准测试套件（`benchmarks/`）

本目录面向 Gift 程序与验证管线，提供非玩具级四维可证伪评测框架与 Tier-2 配对统计显著性检验套件。规范性协议规则、硬件锁定与发布门禁（`G1`–`G3`）见 [`docs/benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md`](../../../benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md)；行业领域映射（`D01`–`D10`）见 [`docs/domains/README.md`](../../../domains/README.md)。

## 四个评测维度

1. **`D1_compile_and_verify_pass_at_1`**：Wall-2 下首次尝试即通过编译与形式化契约验证的比率。
2. **`D2_mutation_kill_rate`**：单行注入安全缺陷（如 HTTP/1.1 请求走私变异、路径遍历绕过或溢出守卫移除）在编译/验证阶段被拦截的比率。
3. **`D3_adversarial_vector_rejection`**：对抗性线协议或运行时输入被失败关闭拒绝并返回结构化错误的比率。
4. **`D4_determinism_and_zero_panic`**：零 panic、Zone A 目标零堆分配以及跨随机种子的确定性输出。

## 任务清单（`tasks_manifest.json`）

| 任务 ID | 领域蓝图（`docs/domains/`） | 标准 / 参考 | 最小正向 / 对抗 / 变异用例数 |
| :--- | :--- | :--- | :---: |
| `T01_http1_langsec_framer` | [`D03` 密码学与 LangSec](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | RFC 9110 / RFC 9112（[`http1_framer_spec.gift`](../../../../examples/langsec_http1_framer/http1_framer_spec.gift)） | 10 / 12 / 5 |
| `T02_tar_path_traversal_guard` | [`D03` 密码学与 LangSec](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | IEEE Std 1003.1-2001 (ustar/PAX) | 8 / 10 / 4 |
| `T03_policy_rbac_eval` | [`D02` 云后端与鉴权](../../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) | NIST RBAC / Deny-Overrides | 8 / 8 / 4 |
| `T04_double_entry_conservation` | [`D01` 金融与清算](../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) | [`06_crypto_ledger_e2e.gift`](../../../../examples/v1_showcase/06_crypto_ledger_e2e.gift) | 8 / 8 / 4 |
| `T05_ct_mac_constant_time` | [`D03` 密码学与 LangSec](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | [`04_ct_mac.gift`](../../../../examples/v1_showcase/04_ct_mac.gift) | 6 / 6 / 3 |
| `T06_gfc3_varint_wire_decoder` | [`D09` 网络与存储](../../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | [`gfc3.rs`](../../../../crates/gift-tcb-core/src/gfc3.rs) | 8 / 10 / 4 |

## 反作弊门禁与 Tier-2 McNemar 显著性检验

[`run_4d_falsifiable_eval.py`](../../../../benchmarks/run_4d_falsifiable_eval.py) 与 [`mcnemar_significance.py`](../../../../benchmarks/mcnemar_significance.py) 在计算配对统计量之前，均强制执行 [`FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md`](../../../benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md) 规定的失败关闭反作弊门禁：

- 拒绝不对齐的 `(task_id, seed)` 配对或重复配对键。
- 拒绝 `unsafe`、`sorry`/`admit`、`.unwrap()`/`.expect()`/`panic!` 以及空真契约（`always ...: true`、`keep ...: true`、`never ...: false`）。
- 拒绝硬编码查表背题或缺失反例见证。
- 通过对数空间二项求和（`exact_binomial_two_sided_p`）计算精确双侧 McNemar p 值，同时输出连续性校正卡方值与配对差值率。

## 使用方法

```sh
python3 benchmarks/mcnemar_significance.py --self-test
python3 benchmarks/run_4d_falsifiable_eval.py --audit-only
```
