// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! 4-state `StaleView<E>` state machine (`Fresh` / `Submitting` / `StaleConflict` / `Recovered`)
//! and deterministic deduplicating idempotency tokens (`#![no_std]`).

use crate::sha256_nostd;

/// Lifecycle phase of the 4-state client view.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPhase {
    Fresh = 0,
    Submitting = 1,
    StaleConflict = 2,
    Recovered = 3,
}

#[inline(always)]
const fn nibble_to_hex(n: u8) -> u8 {
    if n < 10 { b'0' + n } else { b'a' + (n - 10) }
}

/// Deterministic 128-bit idempotency token preventing duplicate submissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdempotencyToken(pub [u8; 16]);

impl IdempotencyToken {
    /// Deterministically derives a 128-bit token from `schema_fp`, `entity_id`, `base_version`, `command_fp`, and `client_nonce`.
    pub const fn derive(
        schema_fp: u64,
        entity_id: u64,
        base_version: u64,
        command_fp: u64,
        client_nonce: u64,
    ) -> Self {
        const DOMAIN: &[u8; 16] = b"gift.m6.idemp.v1";
        let b0 = schema_fp.to_be_bytes();
        let b1 = entity_id.to_be_bytes();
        let b2 = base_version.to_be_bytes();
        let b3 = command_fp.to_be_bytes();
        let b4 = client_nonce.to_be_bytes();
        let mut buf = [0u8; 56];
        let mut i = 0;
        while i < 16 {
            buf[i] = DOMAIN[i];
            i += 1;
        }
        let mut j = 0;
        while j < 8 {
            buf[16 + j] = b0[j];
            buf[24 + j] = b1[j];
            buf[32 + j] = b2[j];
            buf[40 + j] = b3[j];
            buf[48 + j] = b4[j];
            j += 1;
        }
        let digest = sha256_nostd(&buf);
        Self([
            digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
            digest[8], digest[9], digest[10], digest[11], digest[12], digest[13], digest[14],
            digest[15],
        ])
    }

    /// Zero-allocation encoding into 32 lowercase hexadecimal ASCII bytes (suitable for an `Idempotency-Key` HTTP header).
    pub const fn to_hex_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 16 {
            let b = self.0[i];
            out[i * 2] = nibble_to_hex(b >> 4);
            out[i * 2 + 1] = nibble_to_hex(b & 0x0f);
            i += 1;
        }
        out
    }
}

/// Submission ticket indicating whether the caller is reusing an existing token for an idempotent retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubmitTicket {
    pub token: IdempotencyToken,
    pub base_version: u64,
    pub attempt: u32,
    pub reused: bool,
}

/// Error codes for invalid view state transitions.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    /// Attempted to submit a different `command_fp` while in `Submitting` (`E-M6-INFLIGHT-CONFLICT`).
    InFlightDifferentCommand = 2001,
    /// Attempted to submit directly from `StaleConflict` without recovering first (`E-M6-MUST-RECOVER`).
    MustRecoverBeforeSubmit = 2002,
    /// Submission acknowledgement is only permitted while in `Submitting`.
    NotSubmitting = 2003,
    /// Server version did not strictly advance (guards against out-of-order or regressed updates).
    NonMonotonicVersion = 2004,
    /// Recovery is only permitted while in `StaleConflict`.
    NotInConflict = 2005,
    /// Missing server conflict snapshot.
    MissingServerSnapshot = 2006,
}

/// Non-generic state metadata factored out of `StaleView<E>` so state-machine
/// transitions and SHA-256 token derivation compile once per Wasm module
/// regardless of how many entity types `E` are instantiated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewMeta {
    entity_id: u64,
    schema_fp: u64,
    phase: ViewPhase,
    view_version: u64,
    server_version: u64,
    active_command_fp: Option<u64>,
    active_token: Option<IdempotencyToken>,
    submit_attempts: u32,
}

impl ViewMeta {
    const fn new(entity_id: u64, schema_fp: u64, initial_version: u64) -> Self {
        Self {
            entity_id,
            schema_fp,
            phase: ViewPhase::Fresh,
            view_version: initial_version,
            server_version: initial_version,
            active_command_fp: None,
            active_token: None,
            submit_attempts: 0,
        }
    }

    #[inline(never)]
    fn begin_submit(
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
                if self.active_command_fp == Some(command_fp)
                    && let Some(token) = self.active_token
                {
                    self.submit_attempts = self.submit_attempts.saturating_add(1);
                    return Ok(SubmitTicket {
                        token,
                        base_version: self.view_version,
                        attempt: self.submit_attempts,
                        reused: true,
                    });
                }
                Err(TransitionError::InFlightDifferentCommand)
            }
            ViewPhase::StaleConflict => Err(TransitionError::MustRecoverBeforeSubmit),
        }
    }

    #[inline(never)]
    fn on_commit_ok(&mut self, new_version: u64) -> Result<(), TransitionError> {
        if self.phase != ViewPhase::Submitting {
            return Err(TransitionError::NotSubmitting);
        }
        if new_version <= self.view_version {
            return Err(TransitionError::NonMonotonicVersion);
        }
        self.view_version = new_version;
        self.server_version = new_version;
        self.active_command_fp = None;
        self.active_token = None;
        self.submit_attempts = 0;
        self.phase = ViewPhase::Fresh;
        Ok(())
    }

    #[inline(never)]
    fn on_stale_conflict(&mut self, server_version: u64) -> Result<(), TransitionError> {
        if server_version <= self.view_version {
            return Err(TransitionError::NonMonotonicVersion);
        }
        self.server_version = server_version;
        // Invalidate the previous base-version idempotency token so it cannot be reused after recovery.
        self.active_command_fp = None;
        self.active_token = None;
        self.submit_attempts = 0;
        self.phase = ViewPhase::StaleConflict;
        Ok(())
    }

    #[inline]
    fn finish_recover(&mut self) {
        self.view_version = self.server_version;
        self.phase = ViewPhase::Recovered;
    }
}

/// Client-side 4-state view machine: `Fresh` / `Submitting` / `StaleConflict` / `Recovered`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleView<E> {
    meta: ViewMeta,
    local_draft: E,
    server_snapshot: Option<E>,
}

impl<E> StaleView<E> {
    pub const fn new(entity_id: u64, schema_fp: u64, initial_version: u64, entity: E) -> Self {
        Self {
            meta: ViewMeta::new(entity_id, schema_fp, initial_version),
            local_draft: entity,
            server_snapshot: None,
        }
    }

    #[inline]
    pub const fn phase(&self) -> ViewPhase {
        self.meta.phase
    }

    #[inline]
    pub const fn view_version(&self) -> u64 {
        self.meta.view_version
    }

    #[inline]
    pub const fn server_version(&self) -> u64 {
        self.meta.server_version
    }

    #[inline]
    pub const fn local_draft(&self) -> &E {
        &self.local_draft
    }

    #[inline]
    pub fn local_draft_mut(&mut self) -> Result<&mut E, TransitionError> {
        if self.meta.phase == ViewPhase::Submitting {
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
        self.meta.active_token
    }

    /// Initiates or retries a submission:
    /// - `Fresh` / `Recovered` -> issues a new token and transitions to `Submitting`
    /// - `Submitting` (same `command_fp`) -> reuses the same `IdempotencyToken` to prevent duplicates
    /// - `Submitting` (different `command_fp`) -> rejected
    /// - `StaleConflict` -> rejected; recovery must be performed first
    #[inline]
    pub fn begin_submit(
        &mut self,
        command_fp: u64,
        client_nonce: u64,
    ) -> Result<SubmitTicket, TransitionError> {
        self.meta.begin_submit(command_fp, client_nonce)
    }

    /// Server commit acknowledgement (`200`/`201`): `Submitting` -> `Fresh`.
    #[inline]
    pub fn on_commit_ok(&mut self, new_version: u64, committed: E) -> Result<(), TransitionError> {
        self.meta.on_commit_ok(new_version)?;
        self.local_draft = committed;
        self.server_snapshot = None;
        Ok(())
    }

    /// Handles a server version conflict (`409 Conflict`) or stale-view push notification, transitioning to `StaleConflict`.
    #[inline]
    pub fn on_stale_conflict(
        &mut self,
        server_version: u64,
        server_snapshot: E,
    ) -> Result<(), TransitionError> {
        self.meta.on_stale_conflict(server_version)?;
        self.server_snapshot = Some(server_snapshot);
        Ok(())
    }

    /// Deterministic rebase recovery: `StaleConflict` -> `Recovered`.
    /// `merge_fn(local_draft, server_snapshot) -> merged_draft`
    pub fn recover_with<F>(&mut self, merge_fn: F) -> Result<(), TransitionError>
    where
        F: FnOnce(&E, &E) -> E,
    {
        if self.meta.phase != ViewPhase::StaleConflict {
            return Err(TransitionError::NotInConflict);
        }
        let Some(ref srv) = self.server_snapshot else {
            return Err(TransitionError::MissingServerSnapshot);
        };
        let merged = merge_fn(&self.local_draft, srv);
        self.local_draft = merged;
        self.server_snapshot = None;
        self.meta.finish_recover();
        Ok(())
    }

    /// Discards the local draft and adopts the server snapshot directly: `StaleConflict` -> `Recovered`.
    pub fn accept_server_snapshot(&mut self) -> Result<(), TransitionError> {
        if self.meta.phase != ViewPhase::StaleConflict {
            return Err(TransitionError::NotInConflict);
        }
        let srv = self
            .server_snapshot
            .take()
            .ok_or(TransitionError::MissingServerSnapshot)?;
        self.local_draft = srv;
        self.meta.finish_recover();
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
        let mut view = StaleView::new(
            42,
            0xdeadbeef,
            1,
            OrderDraft {
                amount_cents: 500,
                note_code: 1,
            },
        );
        let t1 = view.begin_submit(0x1111, 99).unwrap();
        assert!(!t1.reused);
        assert_eq!(t1.attempt, 1);
        assert_eq!(view.phase(), ViewPhase::Submitting);

        // Double-click or network timeout retry (reuses the exact same token for the same `command_fp` even with a different nonce).
        let t2 = view.begin_submit(0x1111, 100).unwrap();
        assert!(t2.reused);
        assert_eq!(t2.attempt, 2);
        assert_eq!(t1.token, t2.token);

        // A different command is rejected while a submission is in flight.
        assert_eq!(
            view.begin_submit(0x2222, 101),
            Err(TransitionError::InFlightDifferentCommand)
        );
    }

    #[test]
    fn full_4_state_conflict_recovery_and_resubmit_cycle() {
        let mut view = StaleView::new(
            7,
            0xcafe,
            3,
            OrderDraft {
                amount_cents: 1000,
                note_code: 10,
            },
        );
        let t1 = view.begin_submit(0xaaaa, 1).unwrap();
        assert_eq!(view.phase(), ViewPhase::Submitting);

        // Server has advanced to version 5 and returns 409 Conflict.
        view.on_stale_conflict(
            5,
            OrderDraft {
                amount_cents: 1200,
                note_code: 10,
            },
        )
        .unwrap();
        assert_eq!(view.phase(), ViewPhase::StaleConflict);
        assert_eq!(view.active_token(), None);

        // Resubmission is forbidden until recovery completes.
        assert_eq!(
            view.begin_submit(0xaaaa, 2),
            Err(TransitionError::MustRecoverBeforeSubmit)
        );

        // Merge recovery (keep local `note_code`, adopt server `amount_cents`).
        view.recover_with(|local, server| OrderDraft {
            amount_cents: server.amount_cents,
            note_code: local.note_code,
        })
        .unwrap();
        assert_eq!(view.phase(), ViewPhase::Recovered);
        assert_eq!(view.view_version(), 5);

        // Issue a new token based on the updated base version 5 and resubmit.
        let t2 = view.begin_submit(0xaaaa, 2).unwrap();
        assert!(!t2.reused);
        assert_ne!(t1.token, t2.token);
        assert_eq!(t2.base_version, 5);

        // Final submission succeeds and returns to `Fresh`.
        view.on_commit_ok(
            6,
            OrderDraft {
                amount_cents: 1200,
                note_code: 10,
            },
        )
        .unwrap();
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
