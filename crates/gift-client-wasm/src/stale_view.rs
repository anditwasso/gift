// @spec(SPEC-M6)
//! `StaleView<E>` 4 态机（Fresh / Submitting / StaleConflict / Recovered）
//! 与确定性防重复提交幂等令牌（#![no_std]）。


use crate::{fnv1a64_u64, FNV1A64_OFFSET};


/// 4 态视图生命周期阶段。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPhase {
    Fresh = 0,
    Submitting = 1,
    StaleConflict = 2,
    Recovered = 3,
}


/// 128-bit 确定性防重复提交幂等令牌。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdempotencyToken(pub [u8; 16]);


impl IdempotencyToken {
    /// 由 schema_fp、entity_id、base_version、command_fp 与 client_nonce 确定性派生 128-bit 令牌。
    pub const fn derive(
        schema_fp: u64,
        entity_id: u64,
        base_version: u64,
        command_fp: u64,
        client_nonce: u64,
    ) -> Self {
        let mut hi = FNV1A64_OFFSET;
        hi = fnv1a64_u64(hi, schema_fp);
        hi = fnv1a64_u64(hi, entity_id);
        hi = fnv1a64_u64(hi, base_version);
        hi = fnv1a64_u64(hi, command_fp);
        hi = fnv1a64_u64(hi, client_nonce);


        // 域分离常量，派生独立低 64 位
        let mut lo = FNV1A64_OFFSET ^ 0x9e3779b97f4a7c15;
        lo = fnv1a64_u64(lo, client_nonce);
        lo = fnv1a64_u64(lo, command_fp);
        lo = fnv1a64_u64(lo, base_version);
        lo = fnv1a64_u64(lo, entity_id);
        lo = fnv1a64_u64(lo, schema_fp);


        let hb = hi.to_be_bytes();
        let lb = lo.to_be_bytes();
        Self([
            hb[0], hb[1], hb[2], hb[3], hb[4], hb[5], hb[6], hb[7],
            lb[0], lb[1], lb[2], lb[3], lb[4], lb[5], lb[6], lb[7],
        ])
    }


    /// 零分配编码为 32 字节小写十六进制 ASCII（可直接写入 `Idempotency-Key` HTTP 头）。
    pub const fn to_hex_bytes(&self) -> [u8; 32] {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 16 {
            let b = self.0[i];
            out[i * 2] = HEX[(b >> 4) as usize];
            out[i * 2 + 1] = HEX[(b & 0x0f) as usize];
            i += 1;
        }
        out
    }
}


/// 提交凭据：明确告知调用方本次是否为幂等重试复用令牌。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubmitTicket {
    pub token: IdempotencyToken,
    pub base_version: u64,
    pub attempt: u32,
    pub reused: bool,
}


/// 非法状态转换错误码（与 SPEC-M6 错误码一致）。
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    /// `Submitting` 期间尝试提交不同 `command_fp`（E-M6-INFLIGHT-CONFLICT）
    InFlightDifferentCommand = 2001,
    /// `StaleConflict` 未恢复直接提交（E-M6-MUST-RECOVER）
    MustRecoverBeforeSubmit = 2002,
    /// 仅在 `Submitting` 允许确认提交成功
    NotSubmitting = 2003,
    /// 服务端版本号未严格推进（防止乱序/回退污染）
    NonMonotonicVersion = 2004,
    /// 仅在 `StaleConflict` 允许执行恢复
    NotInConflict = 2005,
    /// 缺少服务端冲突快照
    MissingServerSnapshot = 2006,
}


/// 客户端 4 态视图状态机：`Fresh` / `Submitting` / `StaleConflict` / `Recovered`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleView<E> {
    entity_id: u64,
    schema_fp: u64,
    phase: ViewPhase,
    view_version: u64,
    server_version: u64,
    local_draft: E,
    server_snapshot: Option<E>,
    active_command_fp: Option<u64>,
    active_token: Option<IdempotencyToken>,
    submit_attempts: u32,
}


impl<E> StaleView<E> {
    pub const fn new(entity_id: u64, schema_fp: u64, initial_version: u64, entity: E) -> Self {
        Self {
            entity_id,
            schema_fp,
            phase: ViewPhase::Fresh,
            view_version: initial_version,
            server_version: initial_version,
            local_draft: entity,
            server_snapshot: None,
            active_command_fp: None,
            active_token: None,
            submit_attempts: 0,
        }
    }


    #[inline]
    pub const fn phase(&self) -> ViewPhase {
        self.phase
    }


    #[inline]
    pub const fn view_version(&self) -> u64 {
        self.view_version
    }


    #[inline]
    pub const fn server_version(&self) -> u64 {
        self.server_version
    }


    #[inline]
    pub const fn local_draft(&self) -> &E {
        &self.local_draft
    }


    #[inline]
    pub fn local_draft_mut(&mut self) -> Result<&mut E, TransitionError> {
        if self.phase == ViewPhase::Submitting {
            return Err(TransitionError::InFlightDifferentCommand);
        }
        Ok(&mut self.local_draft)
    }


    #[inline]
    pub const fn server_snapshot(&self) -> Option<&E> {
        self.server_snapshot.as_ref()
    }


    #[inline]
    pub const fn active_token(&self) -> Option<IdempotencyToken> {
        self.active_token
    }


    /// 发起或重试提交：
    /// - `Fresh` / `Recovered` → 签发新令牌并转入 `Submitting`
    /// - `Submitting`（相同 `command_fp`）→ 复用同一 `IdempotencyToken` 防重复提交
    /// - `Submitting`（不同 `command_fp`）→ 拒绝
    /// - `StaleConflict` → 强制拒绝，必须先恢复
    pub fn begin_submit(
        &mut self,
        command_fp: u64,
        client_nonce: u64,
    ) -> Result<SubmitTicket, TransitionError> {
        match self.phase {
            ViewPhase::Fresh | ViewPhase::Recovered => {
                let token = IdempotencyToken::derive(
                    self.schema_fp,
                    self.entity_id,
                    self.view_version,
                    command_fp,
                    client_nonce,
                );
                self.phase = ViewPhase::Submitting;
                self.active_command_fp = Some(command_fp);
                self.active_token = Some(token);
                self.submit_attempts = 1;
                Ok(SubmitTicket {
                    token,
                    base_version: self.view_version,
                    attempt: 1,
                    reused: false,
                })
            }
            ViewPhase::Submitting => {
                if self.active_command_fp == Some(command_fp) {
                    if let Some(token) = self.active_token {
                        self.submit_attempts = self.submit_attempts.saturating_add(1);
                        return Ok(SubmitTicket {
                            token,
                            base_version: self.view_version,
                            attempt: self.submit_attempts,
                            reused: true,
                        });
                    }
                }
                Err(TransitionError::InFlightDifferentCommand)
            }
            ViewPhase::StaleConflict => Err(TransitionError::MustRecoverBeforeSubmit),
        }
    }


    /// 服务端提交确认（`200/201`）：`Submitting` → `Fresh`。
    pub fn on_commit_ok(&mut self, new_version: u64, committed: E) -> Result<(), TransitionError> {
        if self.phase != ViewPhase::Submitting {
            return Err(TransitionError::NotSubmitting);
        }
        if new_version <= self.view_version {
            return Err(TransitionError::NonMonotonicVersion);
        }
        self.local_draft = committed;
        self.view_version = new_version;
        self.server_version = new_version;
        self.server_snapshot = None;
        self.active_command_fp = None;
        self.active_token = None;
        self.submit_attempts = 0;
        self.phase = ViewPhase::Fresh;
        Ok(())
    }


    /// 收到服务端版本冲突（`409 Conflict`）或推送通知视图过期：转入 `StaleConflict`。
    pub fn on_stale_conflict(
        &mut self,
        server_version: u64,
        server_snapshot: E,
    ) -> Result<(), TransitionError> {
        if server_version <= self.view_version {
            return Err(TransitionError::NonMonotonicVersion);
        }
        self.server_version = server_version;
        self.server_snapshot = Some(server_snapshot);
        // 旧基线版本的幂等令牌作废，防止恢复后误复用旧版本令牌
        self.active_command_fp = None;
        self.active_token = None;
        self.submit_attempts = 0;
        self.phase = ViewPhase::StaleConflict;
        Ok(())
    }


    /// 确定性重基恢复：`StaleConflict` → `Recovered`。
    /// `merge_fn(local_draft, server_snapshot) -> merged_draft`
    pub fn recover_with<F>(&mut self, merge_fn: F) -> Result<(), TransitionError>
    where
        F: FnOnce(&E, &E) -> E,
    {
        if self.phase != ViewPhase::StaleConflict {
            return Err(TransitionError::NotInConflict);
        }
        let Some(ref srv) = self.server_snapshot else {
            return Err(TransitionError::MissingServerSnapshot);
        };
        let merged = merge_fn(&self.local_draft, srv);
        self.local_draft = merged;
        self.view_version = self.server_version;
        self.server_snapshot = None;
        self.phase = ViewPhase::Recovered;
        Ok(())
    }


    /// 放弃本地草稿、直接采纳服务端快照：`StaleConflict` → `Recovered`。
    pub fn accept_server_snapshot(&mut self) -> Result<(), TransitionError> {
        if self.phase != ViewPhase::StaleConflict {
            return Err(TransitionError::NotInConflict);
        }
        let srv = self
            .server_snapshot
            .take()
            .ok_or(TransitionError::MissingServerSnapshot)?;
        self.local_draft = srv;
        self.view_version = self.server_version;
        self.phase = ViewPhase::Recovered;
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;


    #[derive(Debug, Clone, PartialEq, Eq)]
    struct OrderDraft {
        amount_cents: i64,
        note_code: u32,
    }


    #[test]
    fn duplicate_submit_reuses_exact_idempotency_token() {
        let mut view = StaleView::new(42, 0xdeadbeef, 1, OrderDraft { amount_cents: 500, note_code: 1 });
        let t1 = view.begin_submit(0x1111, 99).unwrap();
        assert!(!t1.reused);
        assert_eq!(t1.attempt, 1);
        assert_eq!(view.phase(), ViewPhase::Submitting);


        // 双击或网络超时重试（即使传入不同 nonce，同 command_fp 也严格复用同一令牌）
        let t2 = view.begin_submit(0x1111, 100).unwrap();
        assert!(t2.reused);
        assert_eq!(t2.attempt, 2);
        assert_eq!(t1.token, t2.token);


        // 在途期间不同命令被拦截
        assert_eq!(
            view.begin_submit(0x2222, 101),
            Err(TransitionError::InFlightDifferentCommand)
        );
    }


    #[test]
    fn full_4_state_conflict_recovery_and_resubmit_cycle() {
        let mut view = StaleView::new(7, 0xcafe, 3, OrderDraft { amount_cents: 1000, note_code: 10 });
        let t1 = view.begin_submit(0xaaaa, 1).unwrap();
        assert_eq!(view.phase(), ViewPhase::Submitting);


        // 服务端已推进至 version 5，返回 409 Conflict
        view.on_stale_conflict(5, OrderDraft { amount_cents: 1200, note_code: 10 }).unwrap();
        assert_eq!(view.phase(), ViewPhase::StaleConflict);
        assert_eq!(view.active_token(), None);


        // 未恢复前禁止重新提交
        assert_eq!(
            view.begin_submit(0xaaaa, 2),
            Err(TransitionError::MustRecoverBeforeSubmit)
        );


        // 合并恢复（保留本地 note_code，采用服务端 amount_cents）
        view.recover_with(|local, server| OrderDraft {
            amount_cents: server.amount_cents,
            note_code: local.note_code,
        })
        .unwrap();
        assert_eq!(view.phase(), ViewPhase::Recovered);
        assert_eq!(view.view_version(), 5);


        // 基于新基线版本 5 签发新令牌重新提交
        let t2 = view.begin_submit(0xaaaa, 2).unwrap();
        assert!(!t2.reused);
        assert_ne!(t1.token, t2.token);
        assert_eq!(t2.base_version, 5);


        // 最终提交成功回到 Fresh
        view.on_commit_ok(6, OrderDraft { amount_cents: 1200, note_code: 10 }).unwrap();
        assert_eq!(view.phase(), ViewPhase::Fresh);
        assert_eq!(view.view_version(), 6);
    }


    #[test]
    fn token_hex_encoding_is_lowercase_32_ascii() {
        let tok = IdempotencyToken::derive(1, 2, 3, 4, 5);
        let hex = tok.to_hex_bytes();
        let s = core::str::from_utf8(&hex).unwrap();
        assert_eq!(s.len(), 32);
        assert!(s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    }
}