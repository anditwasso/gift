// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Standalone Bitemporal Chisholm Deontic Obligation Ledger absorbed from `gift-author-kernel`.
//!
//! Tracks primary obligations (`Ought`) and Contrary-to-Duty (`CTD`) fallback obligations across
//! valid-time and transaction-time axes with deterministic `BTreeMap` state.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObligationStatus {
    Active,
    Fulfilled,
    ViolatedCtdTriggered,
    Compensated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitemporalObligation {
    pub id: String,
    pub valid_from_ms: u64,
    pub tx_recorded_ms: u64,
    pub deadline_ms: u64,
    pub status: ObligationStatus,
    pub ctd_action: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BitemporalChisholmLedger {
    obligations: BTreeMap<String, BitemporalObligation>,
}

impl BitemporalChisholmLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, ob: BitemporalObligation) {
        self.obligations.insert(ob.id.clone(), ob);
    }

    pub fn evaluate_at(&mut self, id: &str, now_ms: u64) -> Option<ObligationStatus> {
        let ob = self.obligations.get_mut(id)?;
        if ob.status == ObligationStatus::Active && now_ms > ob.deadline_ms {
            ob.status = ObligationStatus::ViolatedCtdTriggered;
        }
        Some(ob.status)
    }

    pub fn fulfill(&mut self, id: &str) -> bool {
        if let Some(ob) = self.obligations.get_mut(id) {
            if ob.status == ObligationStatus::Active {
                ob.status = ObligationStatus::Fulfilled;
                return true;
            }
        }
        false
    }
}
