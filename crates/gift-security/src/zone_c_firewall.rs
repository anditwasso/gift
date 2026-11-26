// @spec(SPEC-M4)
//! Gift Rust-0 (#20): Zone C 自动防火墙包装器、代码生成模板与 Panic Containment / 零污染定理断言
//!
//! 可直接独立编译测试：`rustc --edition 2024 --test crates/gift-security/src/zone_c_firewall.rs`


use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex};


/// Zone C 外部原生调用后端分类
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeBackendKind {
    RustCrate,
    CFfi,
    ZigFfi,
    InlineAsm,
    CudaKernel,
}


impl NativeBackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RustCrate => "RustCrate",
            Self::CFfi => "CFfi",
            Self::ZigFfi => "ZigFfi",
            Self::InlineAsm => "InlineAsm",
            Self::CudaKernel => "CudaKernel",
        }
    }
}


/// 封闭且脱敏的 Panic 分类枚举（彻底阻断动态字符串中的 Secret<T> 泄漏）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicKind {
    AssertionFailed,
    IndexOutOfBounds,
    ArithmeticOverflow,
    ExplicitPanic,
    ForeignAbort,
    UnknownNonStringPayload,
}


/// 跨边界确定性 Panic 错误描述符（不含任何动态用户字符串）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostPanicErr {
    pub adapter_id: u32,
    pub op_id: u32,
    pub span_id: u64,
    pub backend: NativeBackendKind,
    pub panic_kind: PanicKind,
}


/// Zone C 统一失败代数类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostFailure {
    Panic(HostPanicErr),
    Timeout { deadline_ms: u64, elapsed_ms: u64 },
    FuelExhausted { remaining: u64, required: u64 },
    TaintRejected { reason: &'static str },
    AdapterError { code: u32, message: &'static str },
}


/// 污点隔离容器：Zone C 所有外部返回值强制包裹此类型，禁止直接解包进入 core_m0 / dist_m2
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untrusted<T> {
    inner: T,
    origin: NativeBackendKind,
    taint_id: u64,
}


/// 经显式验证器净化后的密封类型（仅能通过 `Untrusted::validate` 构造）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validated<T> {
    inner: T,
    origin: NativeBackendKind,
    taint_id: u64,
}


/// 允许进入 `core_m0` 的类型见证（仅接受 `Validated<T>`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreM0Ingress<T> {
    value: T,
    taint_id: u64,
}


/// 允许进入 `dist_m2` 的类型见证（仅接受 `Validated<T>`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistM2Ingress<T> {
    value: T,
    taint_id: u64,
}


impl<T> Untrusted<T> {
    fn new(inner: T, origin: NativeBackendKind, taint_id: u64) -> Self {
        Self {
            inner,
            origin,
            taint_id,
        }
    }


    pub fn origin(&self) -> NativeBackendKind {
        self.origin
    }


    pub fn taint_id(&self) -> u64 {
        self.taint_id
    }


    /// 唯一合法净化通道：必须经显式 `validate` 校验通过后才能脱污
    pub fn validate<F, E>(self, validator: F) -> Result<Validated<T>, E>
    where
        F: FnOnce(&T) -> Result<(), E>,
    {
        validator(&self.inner)?;
        Ok(Validated {
            inner: self.inner,
            origin: self.origin,
            taint_id: self.taint_id,
        })
    }
}


impl<T> Validated<T> {
    pub fn as_ref(&self) -> &T {
        &self.inner
    }


    pub fn origin(&self) -> NativeBackendKind {
        self.origin
    }


    pub fn into_core_m0(self) -> CoreM0Ingress<T> {
        CoreM0Ingress {
            value: self.inner,
            taint_id: self.taint_id,
        }
    }


    pub fn into_dist_m2(self) -> DistM2Ingress<T> {
        DistM2Ingress {
            value: self.inner,
            taint_id: self.taint_id,
        }
    }
}


impl<T> CoreM0Ingress<T> {
    pub fn into_inner(self) -> T {
        self.value
    }


    pub fn taint_id(&self) -> u64 {
        self.taint_id
    }
}


impl<T> DistM2Ingress<T> {
    pub fn into_inner(self) -> T {
        self.value
    }


    pub fn taint_id(&self) -> u64 {
        self.taint_id
    }
}


/// `within` 截止时间预算（支持确定性虚拟时钟推进，杜绝测试抖动）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeadlineBudget {
    pub deadline_ms: u64,
    pub elapsed_ms: u64,
}


impl DeadlineBudget {
    pub fn new(deadline_ms: u64) -> Self {
        Self {
            deadline_ms,
            elapsed_ms: 0,
        }
    }


    pub fn advance(&mut self, delta_ms: u64) {
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
    }


    pub fn check(&self) -> Result<(), HostFailure> {
        if self.elapsed_ms > self.deadline_ms {
            Err(HostFailure::Timeout {
                deadline_ms: self.deadline_ms,
                elapsed_ms: self.elapsed_ms,
            })
        } else {
            Ok(())
        }
    }
}


/// 确定性燃料预算
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FuelBudget {
    pub remaining: u64,
    pub consumed: u64,
}


impl FuelBudget {
    pub fn new(initial: u64) -> Self {
        Self {
            remaining: initial,
            consumed: 0,
        }
    }


    pub fn try_consume(&mut self, cost: u64) -> Result<(), HostFailure> {
        if cost > self.remaining {
            return Err(HostFailure::FuelExhausted {
                remaining: self.remaining,
                required: cost,
            });
        }
        self.remaining -= cost;
        self.consumed = self.consumed.saturating_add(cost);
        Ok(())
    }
}


/// 资源隔离事件日志（验证 Panic / Timeout / FuelExhausted 时自动回滚或隔离外部句柄）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineEvent {
    pub resource_id: u64,
    pub adapter_id: u32,
    pub reason: &'static str,
}


#[derive(Debug, Clone, Default)]
pub struct QuarantineLedger {
    events: Arc<Mutex<Vec<QuarantineEvent>>>,
}


impl QuarantineLedger {
    pub fn new() -> Self {
        Self::default()
    }


    pub fn record(&self, event: QuarantineEvent) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(event);
        }
    }


    pub fn snapshot(&self) -> Vec<QuarantineEvent> {
        self.events
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}


/// RAII 隔离守卫：若未显式 `commit()`，Drop（含 unwind 路径）自动隔离/回滚外部资源
#[derive(Debug)]
pub struct QuarantineGuard {
    resource_id: u64,
    adapter_id: u32,
    reason: &'static str,
    committed: bool,
    ledger: QuarantineLedger,
}


impl QuarantineGuard {
    pub fn new(resource_id: u64, adapter_id: u32, ledger: QuarantineLedger) -> Self {
        Self {
            resource_id,
            adapter_id,
            reason: "panic-or-uncommitted-drop",
            committed: false,
            ledger,
        }
    }


    pub fn set_abort_reason(&mut self, reason: &'static str) {
        self.reason = reason;
    }


    pub fn commit(mut self) {
        self.committed = true;
    }
}


impl Drop for QuarantineGuard {
    fn drop(&mut self) {
        if !self.committed {
            self.ledger.record(QuarantineEvent {
                resource_id: self.resource_id,
                adapter_id: self.adapter_id,
                reason: self.reason,
            });
        }
    }
}


/// 单次防火墙调用上下文
#[derive(Debug, Clone)]
pub struct FirewallCallCtx {
    pub adapter_id: u32,
    pub op_id: u32,
    pub span_id: u64,
    pub taint_id: u64,
    pub backend: NativeBackendKind,
    pub base_fuel_cost: u64,
    pub deadline: DeadlineBudget,
    pub fuel: FuelBudget,
}


/// 将任意 panic payload 脱敏归类为封闭 `PanicKind`（绝不保留原始字符串）
fn classify_and_redact_panic(payload: Box<dyn Any + Send>) -> PanicKind {
    if let Some(s) = payload.downcast_ref::<&str>() {
        classify_str_only(s)
    } else if let Some(s) = payload.downcast_ref::<String>() {
        classify_str_only(s)
    } else {
        PanicKind::UnknownNonStringPayload
    }
}


fn classify_str_only(msg: &str) -> PanicKind {
    if msg.contains("assertion") {
        PanicKind::AssertionFailed
    } else if msg.contains("index out of bounds") {
        PanicKind::IndexOutOfBounds
    } else if msg.contains("overflow") {
        PanicKind::ArithmeticOverflow
    } else if msg.contains("SIGABRT") || msg.contains("foreign abort") {
        PanicKind::ForeignAbort
    } else {
        PanicKind::ExplicitPanic
    }
}


/// Zone C 自动防火墙执行器
#[derive(Debug)]
pub struct ZoneCFirewall {
    ledger: QuarantineLedger,
}


impl ZoneCFirewall {
    pub fn new(ledger: QuarantineLedger) -> Self {
        Self { ledger }
    }


    pub fn ledger(&self) -> &QuarantineLedger {
        &self.ledger
    }


    /// 强制包裹 `catch_unwind` + `QuarantineGuard` + `within` 截止时间 + 燃料预算 + `Untrusted<T>`
    pub fn invoke<T, F>(
        &self,
        ctx: &mut FirewallCallCtx,
        resource_id: u64,
        simulated_elapsed_ms: u64,
        dynamic_fuel_cost: u64,
        f: F,
    ) -> Result<Untrusted<T>, HostFailure>
    where
        F: FnOnce() -> T,
    {
        // 1. 调用前燃料与截止时间检查
        ctx.fuel.try_consume(ctx.base_fuel_cost)?;
        ctx.deadline.check()?;


        // 2. 启动资源隔离守卫
        let mut guard = QuarantineGuard::new(resource_id, ctx.adapter_id, self.ledger.clone());


        // 3. 强制 catch_unwind 阻断任何 panic 跨出 Zone C
        let outcome = panic::catch_unwind(AssertUnwindSafe(f));


        match outcome {
            Err(payload) => {
                guard.set_abort_reason("panic-contained");
                drop(guard);
                let panic_kind = classify_and_redact_panic(payload);
                Err(HostFailure::Panic(HostPanicErr {
                    adapter_id: ctx.adapter_id,
                    op_id: ctx.op_id,
                    span_id: ctx.span_id,
                    backend: ctx.backend,
                    panic_kind,
                }))
            }
            Ok(raw_val) => {
                // 4. 调用后截止时间与动态燃料结算
                ctx.deadline.advance(simulated_elapsed_ms);
                if let Err(err) = ctx.deadline.check() {
                    guard.set_abort_reason("within-deadline-exceeded");
                    drop(guard);
                    return Err(err);
                }
                if let Err(err) = ctx.fuel.try_consume(dynamic_fuel_cost) {
                    guard.set_abort_reason("fuel-budget-exhausted");
                    drop(guard);
                    return Err(err);
                }
                // 5. 提交守卫并强制包裹 Untrusted<T>
                guard.commit();
                Ok(Untrusted::new(raw_val, ctx.backend, ctx.taint_id))
            }
        }
    }
}


// ============================================================================
// Zone C 自动防火墙代码生成模板与静态自审计
// ============================================================================


/// 外部原生调用声明规格（供代码生成器产出标准防火墙包装函数）
#[derive(Debug, Clone)]
pub struct ForeignCallSpec {
    pub wrapper_fn_name: String,
    pub target_symbol: String,
    pub backend: NativeBackendKind,
    pub adapter_id: u32,
    pub op_id: u32,
    pub deadline_ms: u64,
    pub base_fuel_cost: u64,
    pub dynamic_fuel_cost: u64,
    pub arg_signature: String,
    pub call_args: String,
    pub return_type: String,
}


#[derive(Debug)]
pub struct ZoneCFirewallCodegen;


impl ZoneCFirewallCodegen {
    /// 为 Rust / C / Zig / ASM / CUDA 外部调用生成带强制防火墙保护的 Rust 2024 包装模板
    pub fn emit_wrapper(spec: &ForeignCallSpec) -> String {
        let invocation_expr = match spec.backend {
            NativeBackendKind::RustCrate => {
                format!("{}({})", spec.target_symbol, spec.call_args)
            }
            NativeBackendKind::CFfi => format!(
                "// C FFI ABI 边界（禁止跨 extern \"C\" unwind）\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
            NativeBackendKind::ZigFfi => format!(
                "// Zig C-ABI 边界（显式错误码返回，零 unwind）\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
            NativeBackendKind::InlineAsm => format!(
                "// 内联汇编隔离边界（仅限 Zone C Trusted Native Lock 覆盖）\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
            NativeBackendKind::CudaKernel => format!(
                "// CUDA 设备核启动与同步屏障（受 within 超时与燃料预算约束）\n            \
                 unsafe {{ {}({}) }}",
                spec.target_symbol, spec.call_args
            ),
        };


        format!(
            r#"/// Auto-generated Zone C Firewall Wrapper [{backend}]
pub fn {wrapper_fn}(
    firewall: &ZoneCFirewall,
    ctx: &mut FirewallCallCtx,
    resource_id: u64,
    {arg_sig}
) -> Result<Untrusted<{ret_ty}>, HostFailure> {{
    // 强制覆盖适配器元数据、within 截止时间与燃料下限
    ctx.adapter_id = {adapter_id};
    ctx.op_id = {op_id};
    ctx.backend = NativeBackendKind::{backend};
    ctx.base_fuel_cost = ctx.base_fuel_cost.max({base_fuel});
    ctx.deadline.deadline_ms = ctx.deadline.deadline_ms.min({deadline_ms});


    firewall.invoke(ctx, resource_id, 0, {dyn_fuel}, || {{
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{
            {invocation}
        }}))
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    }})
}}
"#,
            backend = spec.backend.as_str(),
            wrapper_fn = spec.wrapper_fn_name,
            arg_sig = spec.arg_signature,
            ret_ty = spec.return_type,
            adapter_id = spec.adapter_id,
            op_id = spec.op_id,
            base_fuel = spec.base_fuel_cost,
            deadline_ms = spec.deadline_ms,
            dyn_fuel = spec.dynamic_fuel_cost,
            invocation = invocation_expr,
        )
    }


    /// 静态审计生成代码：核验是否完整包含 catch_unwind、Untrusted、within、燃料预算
    pub fn audit_generated_wrapper(src: &str) -> Result<(), Vec<&'static str>> {
        let mut missing = Vec::new();
        if !src.contains("catch_unwind") {
            missing.push("MISSING_CATCH_UNWIND");
        }
        if !src.contains("Result<Untrusted<") {
            missing.push("MISSING_UNTRUSTED_RETURN_WRAPPER");
        }
        if !src.contains("deadline_ms") {
            missing.push("MISSING_WITHIN_DEADLINE");
        }
        if !src.contains("base_fuel_cost") {
            missing.push("MISSING_FUEL_BUDGET");
        }
        if !src.contains("firewall.invoke") {
            missing.push("MISSING_FIREWALL_INVOKE");
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(missing)
        }
    }
}


// ============================================================================
// 定理运行时断言：Panic Containment 定理 + 零污染定理（Zero Contamination）
// ============================================================================


/// 模拟 `core_m0` 确定性状态内核（仅接受经 `Validated<T>` 净化的 `CoreM0Ingress<T>`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreM0State {
    pub balance: i64,
    pub accepted_taints: Vec<u64>,
}


impl CoreM0State {
    pub fn new(balance: i64) -> Self {
        Self {
            balance,
            accepted_taints: Vec::new(),
        }
    }


    pub fn apply_ingress(&mut self, ingress: CoreM0Ingress<i64>) {
        self.accepted_taints.push(ingress.taint_id());
        self.balance = self.balance.saturating_add(ingress.into_inner());
    }


    /// 确定性状态指纹，用于验证零污染定理
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        h ^= self.balance as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
        for &t in &self.accepted_taints {
            h ^= t;
            h = h.wrapping_mul(0x1000_0000_01b3);
        }
        h
    }
}


/// Panic Containment 定理运行时断言：
/// 1) 外部 panic 必须 100% 捕获并转为 `HostFailure::Panic`；
/// 2) 原始 panic 字符串中的敏感凭证绝不出现在调试输出中；
/// 3) `QuarantineGuard` 必须触发资源隔离。
pub fn assert_panic_containment_theorem<F>(
    firewall: &ZoneCFirewall,
    ctx: &mut FirewallCallCtx,
    resource_id: u64,
    secret_needle: &str,
    panicking_fn: F,
) -> HostPanicErr
where
    F: FnOnce() -> i64,
{
    let before_events = firewall.ledger().snapshot().len();
    let res = firewall.invoke(ctx, resource_id, 0, 0, panicking_fn);
    let after_events = firewall.ledger().snapshot();


    let panic_err = match res {
        Err(HostFailure::Panic(err)) => err,
        other => panic!("Panic Containment violated: expected HostFailure::Panic, got {other:?}"),
    };


    let formatted = format!("{panic_err:?}");
    assert!(
        !formatted.contains(secret_needle),
        "Secret leakage detected in HostPanicErr: {formatted}"
    );
    assert_eq!(
        after_events.len(),
        before_events + 1,
        "QuarantineGuard must record quarantine event on panic"
    );
    assert_eq!(after_events.last().unwrap().resource_id, resource_id);


    panic_err
}


/// 零污染定理（Zero Contamination Theorem）运行时断言：
/// 1) Zone C 故障（Panic/Timeout/FuelExhausted/污点验证失败）前后 `core_m0` 状态指纹逐字节不变；
/// 2) `core_m0` / `dist_m2` 源码令牌审计必须保证 0 `unsafe`、0 `extern "C"`、0 `#[link]`、0 `tokio::`。
pub fn assert_zero_contamination_theorem(
    before_fingerprint: u64,
    core_state: &CoreM0State,
    core_m0_source: &str,
    dist_m2_source: &str,
) -> Result<(), Vec<&'static str>> {
    assert_eq!(
        before_fingerprint,
        core_state.fingerprint(),
        "Zero Contamination violated: core_m0 state mutated by failed/untrusted Zone C call"
    );


    let forbidden = ["unsafe", "extern \"C\"", "#[link", "tokio::"];
    let mut violations = Vec::new();
    for token in forbidden {
        if core_m0_source.contains(token) || dist_m2_source.contains(token) {
            violations.push(token);
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}


#[cfg(test)]
mod tests {
    use super::*;


    fn sample_ctx(backend: NativeBackendKind) -> FirewallCallCtx {
        FirewallCallCtx {
            adapter_id: 101,
            op_id: 7,
            span_id: 0xABCD,
            taint_id: 42,
            backend,
            base_fuel_cost: 10,
            deadline: DeadlineBudget::new(100),
            fuel: FuelBudget::new(50),
        }
    }


    #[test]
    fn test_taint_isolation_requires_explicit_validate() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let mut ctx = sample_ctx(NativeBackendKind::CFfi);
        let mut state = CoreM0State::new(1000);
        let fp_before = state.fingerprint();


        // 外部调用返回负数（非法业务输入）
        let tainted = fw.invoke(&mut ctx, 1, 5, 5, || -500).expect("call ok");
        assert_eq!(tainted.origin(), NativeBackendKind::CFfi);


        // 验证失败：拒绝进入 core_m0，状态零污染
        let rejected = tainted.validate(|&v| {
            if v > 0 {
                Ok(())
            } else {
                Err(HostFailure::TaintRejected {
                    reason: "amount-must-be-positive",
                })
            }
        });
        assert!(matches!(rejected, Err(HostFailure::TaintRejected { .. })));
        assert_eq!(state.fingerprint(), fp_before);


        // 验证通过：经 Validated -> CoreM0Ingress 安全进入 core_m0
        let mut ctx2 = sample_ctx(NativeBackendKind::ZigFfi);
        let tainted_ok = fw.invoke(&mut ctx2, 2, 5, 5, || 250).expect("call ok");
        let validated = tainted_ok
            .validate(|&v| if v > 0 { Ok(()) } else { Err("bad") })
            .expect("valid");
        state.apply_ingress(validated.into_core_m0());
        assert_eq!(state.balance, 1250);
    }


    #[test]
    fn test_panic_containment_and_secret_redaction() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let mut ctx = sample_ctx(NativeBackendKind::RustCrate);
        let secret = "sk_live_SUPER_SECRET_TOKEN_999";


        let err = assert_panic_containment_theorem(&fw, &mut ctx, 77, secret, || {
            panic!("assertion failed while auth header={secret}");
        });
        assert_eq!(err.panic_kind, PanicKind::AssertionFailed);
        assert_eq!(err.adapter_id, 101);
        assert_eq!(err.backend, NativeBackendKind::RustCrate);
    }


    #[test]
    fn test_within_deadline_and_fuel_exhaustion_quarantine() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());


        // 超时路径
        let mut ctx_timeout = sample_ctx(NativeBackendKind::CudaKernel);
        let res_timeout = fw.invoke(&mut ctx_timeout, 88, 150, 5, || 123);
        assert!(matches!(
            res_timeout,
            Err(HostFailure::Timeout {
                deadline_ms: 100,
                elapsed_ms: 150
            })
        ));


        // 燃料耗尽路径
        let mut ctx_fuel = sample_ctx(NativeBackendKind::InlineAsm);
        let res_fuel = fw.invoke(&mut ctx_fuel, 89, 10, 100, || 456);
        assert!(matches!(
            res_fuel,
            Err(HostFailure::FuelExhausted {
                remaining: 40,
                required: 100
            })
        ));


        // 两次失败均必须触发 QuarantineGuard
        let events = fw.ledger().snapshot();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].resource_id, 88);
        assert_eq!(events[1].resource_id, 89);
    }


    #[test]
    fn test_zero_contamination_theorem_and_token_audit() {
        let fw = ZoneCFirewall::new(QuarantineLedger::new());
        let state = CoreM0State::new(500);
        let fp = state.fingerprint();


        let mut ctx = sample_ctx(NativeBackendKind::CFfi);
        let _ = assert_panic_containment_theorem(&fw, &mut ctx, 91, "SECRET", || {
            panic!("foreign abort SIGABRT SECRET");
        });


        let clean_core_m0 = "pub fn step(balance: i64, delta: i64) -> i64 { balance + delta }";
        let clean_dist_m2 = "pub fn workflow() -> Result<i64, u32> { Ok(1) }";
        assert!(assert_zero_contamination_theorem(fp, &state, clean_core_m0, clean_dist_m2).is_ok());


        // 若 core_m0 混入 unsafe 或 tokio，零污染审计必须报错
        let polluted = "unsafe { tokio::spawn(async {}) }";
        let audit_err =
            assert_zero_contamination_theorem(fp, &state, polluted, clean_dist_m2).unwrap_err();
        assert!(audit_err.contains(&"unsafe"));
        assert!(audit_err.contains(&"tokio::"));
    }


    #[test]
    fn test_codegen_templates_for_all_five_native_backends() {
        let backends = [
            NativeBackendKind::RustCrate,
            NativeBackendKind::CFfi,
            NativeBackendKind::ZigFfi,
            NativeBackendKind::InlineAsm,
            NativeBackendKind::CudaKernel,
        ];
        for (i, backend) in backends.into_iter().enumerate() {
            let spec = ForeignCallSpec {
                wrapper_fn_name: format!("wrap_native_{i}"),
                target_symbol: format!("native_sym_{i}"),
                backend,
                adapter_id: 200 + i as u32,
                op_id: i as u32,
                deadline_ms: 250,
                base_fuel_cost: 15,
                dynamic_fuel_cost: 5,
                arg_signature: "input: i64".to_string(),
                call_args: "input".to_string(),
                return_type: "i64".to_string(),
            };
            let code = ZoneCFirewallCodegen::emit_wrapper(&spec);
            assert!(
                ZoneCFirewallCodegen::audit_generated_wrapper(&code).is_ok(),
                "Generated wrapper failed audit for {backend:?}:\n{code}"
            );
        }
    }
}