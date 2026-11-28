// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Pure-Rust Workspace Governance Primitives absorbed from legacy `sec` TS control plane.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LeaseState {
    Active,
    Committed { publish_digest: String },
    Aborted { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteLease {
    pub lease_id: String,
    pub owner: String,
    pub fencing_token: u64,
    pub owned_paths: BTreeSet<String>,
    pub state: LeaseState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GovernanceError {
    WriteConflict {
        requested_path: String,
        held_by_lease: String,
        held_by_owner: String,
    },
    UnknownLease {
        lease_id: String,
    },
    StaleFencingToken {
        lease_id: String,
        expected: u64,
        provided: u64,
    },
    LeaseNotActive {
        lease_id: String,
    },
    UnverifiedSessionSettlement {
        session_id: String,
    },
    InvalidSessionTransition {
        session_id: String,
        from: String,
        to: String,
    },
}

impl fmt::Display for GovernanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WriteConflict {
                requested_path,
                held_by_lease,
                held_by_owner,
            } => write!(
                f,
                "write conflict on `{requested_path}`: held by lease `{held_by_lease}` (owner `{held_by_owner}`)"
            ),
            Self::UnknownLease { lease_id } => write!(f, "unknown write lease `{lease_id}`"),
            Self::StaleFencingToken {
                lease_id,
                expected,
                provided,
            } => write!(
                f,
                "stale fencing token for `{lease_id}`: expected {expected}, got {provided}"
            ),
            Self::LeaseNotActive { lease_id } => write!(f, "lease `{lease_id}` is not active"),
            Self::UnverifiedSessionSettlement { session_id } => {
                write!(f, "cannot settle unverified session `{session_id}`")
            }
            Self::InvalidSessionTransition {
                session_id,
                from,
                to,
            } => write!(
                f,
                "invalid session `{session_id}` transition: {from} -> {to}"
            ),
        }
    }
}

impl std::error::Error for GovernanceError {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LeaseManager {
    next_fencing_token: u64,
    leases: BTreeMap<String, WriteLease>,
}

impl LeaseManager {
    pub fn new() -> Self {
        Self {
            next_fencing_token: 1,
            leases: BTreeMap::new(),
        }
    }

    pub fn acquire(
        &mut self,
        lease_id: impl Into<String>,
        owner: impl Into<String>,
        owned_paths: BTreeSet<String>,
    ) -> Result<WriteLease, GovernanceError> {
        for active in self
            .leases
            .values()
            .filter(|l| l.state == LeaseState::Active)
        {
            for path in &owned_paths {
                if active.owned_paths.contains(path) {
                    return Err(GovernanceError::WriteConflict {
                        requested_path: path.clone(),
                        held_by_lease: active.lease_id.clone(),
                        held_by_owner: active.owner.clone(),
                    });
                }
            }
        }
        let token = self.next_fencing_token;
        self.next_fencing_token = self.next_fencing_token.saturating_add(1);
        let lease = WriteLease {
            lease_id: lease_id.into(),
            owner: owner.into(),
            fencing_token: token,
            owned_paths,
            state: LeaseState::Active,
        };
        self.leases.insert(lease.lease_id.clone(), lease.clone());
        Ok(lease)
    }

    pub fn commit(
        &mut self,
        lease_id: &str,
        fencing_token: u64,
        publish_digest: impl Into<String>,
    ) -> Result<&WriteLease, GovernanceError> {
        let lease = self
            .leases
            .get_mut(lease_id)
            .ok_or_else(|| GovernanceError::UnknownLease {
                lease_id: lease_id.to_string(),
            })?;
        if lease.state != LeaseState::Active {
            return Err(GovernanceError::LeaseNotActive {
                lease_id: lease_id.to_string(),
            });
        }
        if lease.fencing_token != fencing_token {
            return Err(GovernanceError::StaleFencingToken {
                lease_id: lease_id.to_string(),
                expected: lease.fencing_token,
                provided: fencing_token,
            });
        }
        lease.state = LeaseState::Committed {
            publish_digest: publish_digest.into(),
        };
        Ok(lease)
    }

    pub fn abort(
        &mut self,
        lease_id: &str,
        fencing_token: u64,
        reason: impl Into<String>,
    ) -> Result<&WriteLease, GovernanceError> {
        let lease = self
            .leases
            .get_mut(lease_id)
            .ok_or_else(|| GovernanceError::UnknownLease {
                lease_id: lease_id.to_string(),
            })?;
        if lease.state != LeaseState::Active {
            return Err(GovernanceError::LeaseNotActive {
                lease_id: lease_id.to_string(),
            });
        }
        if lease.fencing_token != fencing_token {
            return Err(GovernanceError::StaleFencingToken {
                lease_id: lease_id.to_string(),
                expected: lease.fencing_token,
                provided: fencing_token,
            });
        }
        lease.state = LeaseState::Aborted {
            reason: reason.into(),
        };
        Ok(lease)
    }

    pub fn get(&self, lease_id: &str) -> Option<&WriteLease> {
        self.leases.get(lease_id)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImpactGraph {
    dependents: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactReport {
    pub changed_roots: BTreeSet<String>,
    pub impacted_nodes: BTreeSet<String>,
    pub bfs_order: Vec<String>,
    pub max_depth: usize,
}

impl ImpactGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_edge(&mut self, producer: impl Into<String>, consumer: impl Into<String>) {
        self.dependents
            .entry(producer.into())
            .or_default()
            .insert(consumer.into());
    }

    pub fn propagate(&self, roots: &BTreeSet<String>) -> ImpactReport {
        let mut visited = BTreeSet::new();
        let mut bfs_order = Vec::new();
        let mut queue: VecDeque<(String, usize)> = VecDeque::new();
        let mut max_depth = 0usize;

        for root in roots {
            if visited.insert(root.clone()) {
                queue.push_back((root.clone(), 0));
            }
        }

        while let Some((node, depth)) = queue.pop_front() {
            if depth > max_depth {
                max_depth = depth;
            }
            bfs_order.push(node.clone());
            if let Some(children) = self.dependents.get(&node) {
                for child in children {
                    if visited.insert(child.clone()) {
                        queue.push_back((child.clone(), depth + 1));
                    }
                }
            }
        }

        ImpactReport {
            changed_roots: roots.clone(),
            impacted_nodes: visited,
            bfs_order,
            max_depth,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Staged,
    Verified { evidence_digest: String },
    Rejected { failure_codes: Vec<String> },
    Settled { publish_digest: String },
    Recovered { rollback_reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReceipt {
    pub session_id: String,
    pub lease_id: String,
    pub terminal_state: SessionState,
    pub impacted_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationSession {
    pub session_id: String,
    pub lease_id: String,
    pub fencing_token: u64,
    pub impacted_nodes: BTreeSet<String>,
    pub state: SessionState,
}

impl VerificationSession {
    pub fn new(session_id: impl Into<String>, lease: &WriteLease, impact: &ImpactReport) -> Self {
        Self {
            session_id: session_id.into(),
            lease_id: lease.lease_id.clone(),
            fencing_token: lease.fencing_token,
            impacted_nodes: impact.impacted_nodes.clone(),
            state: SessionState::Staged,
        }
    }

    pub fn mark_verified(
        &mut self,
        evidence_digest: impl Into<String>,
    ) -> Result<(), GovernanceError> {
        if self.state != SessionState::Staged {
            return Err(GovernanceError::InvalidSessionTransition {
                session_id: self.session_id.clone(),
                from: format!("{:?}", self.state),
                to: "Verified".to_string(),
            });
        }
        self.state = SessionState::Verified {
            evidence_digest: evidence_digest.into(),
        };
        Ok(())
    }

    pub fn mark_rejected(&mut self, failure_codes: Vec<String>) -> Result<(), GovernanceError> {
        if self.state != SessionState::Staged {
            return Err(GovernanceError::InvalidSessionTransition {
                session_id: self.session_id.clone(),
                from: format!("{:?}", self.state),
                to: "Rejected".to_string(),
            });
        }
        self.state = SessionState::Rejected { failure_codes };
        Ok(())
    }

    pub fn settle(
        &mut self,
        leases: &mut LeaseManager,
        publish_digest: impl Into<String>,
    ) -> Result<RecoveryReceipt, GovernanceError> {
        if !matches!(self.state, SessionState::Verified { .. }) {
            return Err(GovernanceError::UnverifiedSessionSettlement {
                session_id: self.session_id.clone(),
            });
        }
        let digest = publish_digest.into();
        leases.commit(&self.lease_id, self.fencing_token, digest.clone())?;
        self.state = SessionState::Settled {
            publish_digest: digest,
        };
        Ok(RecoveryReceipt {
            session_id: self.session_id.clone(),
            lease_id: self.lease_id.clone(),
            terminal_state: self.state.clone(),
            impacted_count: self.impacted_nodes.len(),
        })
    }

    pub fn recover(
        &mut self,
        leases: &mut LeaseManager,
        rollback_reason: impl Into<String>,
    ) -> Result<RecoveryReceipt, GovernanceError> {
        let reason = rollback_reason.into();
        if matches!(self.state, SessionState::Settled { .. }) {
            return Err(GovernanceError::InvalidSessionTransition {
                session_id: self.session_id.clone(),
                from: "Settled".to_string(),
                to: "Recovered".to_string(),
            });
        }
        leases.abort(&self.lease_id, self.fencing_token, reason.clone())?;
        self.state = SessionState::Recovered {
            rollback_reason: reason,
        };
        Ok(RecoveryReceipt {
            session_id: self.session_id.clone(),
            lease_id: self.lease_id.clone(),
            terminal_state: self.state.clone(),
            impacted_count: self.impacted_nodes.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERR_VER_WALL2_REJECTED: &str = "E-VER-WALL2-REJECTED";

    #[test]
    fn write_lease_enforces_single_writer_and_fencing_tokens() {
        let mut mgr = LeaseManager::new();
        let mut paths = BTreeSet::new();
        paths.insert("docs/spec/M1_LEXER_PHYSICAL.md".to_string());

        let lease1 = mgr.acquire("lease-1", "agent-a", paths.clone()).unwrap();
        assert_eq!(lease1.fencing_token, 1);
        assert!(matches!(
            mgr.acquire("lease-2", "agent-b", paths.clone())
                .unwrap_err(),
            GovernanceError::WriteConflict { .. }
        ));
        assert!(matches!(
            mgr.commit("lease-1", 999, "blake3:deadbeef").unwrap_err(),
            GovernanceError::StaleFencingToken { .. }
        ));
        mgr.commit("lease-1", 1, "blake3:abc123").unwrap();
        let lease2 = mgr.acquire("lease-2", "agent-b", paths).unwrap();
        assert_eq!(lease2.fencing_token, 2);
    }

    #[test]
    fn semantic_impact_propagates_deterministically_and_handles_cycles() {
        let mut graph = ImpactGraph::new();
        graph.add_edge("SPEC-M2", "Gift14");
        graph.add_edge("SPEC-M2", "v27_unified_cst.rs");
        graph.add_edge("v27_unified_cst.rs", "spine_stage1_cst_hir.rs");
        graph.add_edge("spine_stage1_cst_hir.rs", "giftc");
        graph.add_edge("giftc", "SPEC-M2");

        let mut roots = BTreeSet::new();
        roots.insert("SPEC-M2".to_string());
        let report = graph.propagate(&roots);
        assert_eq!(report.impacted_nodes.len(), 5);
        assert_eq!(report.max_depth, 3);
        assert_eq!(report.bfs_order[0], "SPEC-M2");
    }

    #[test]
    fn verification_session_blocks_unverified_settlement_and_supports_recovery() {
        let mut mgr = LeaseManager::new();
        let mut paths = BTreeSet::new();
        paths.insert("crates/gift-v1-frontend/src/lib.rs".to_string());
        let lease = mgr.acquire("lease-v1", "compiler-bot", paths).unwrap();

        let mut graph = ImpactGraph::new();
        graph.add_edge("gift-v1-frontend", "gift-cli");
        let mut roots = BTreeSet::new();
        roots.insert("gift-v1-frontend".to_string());
        let impact = graph.propagate(&roots);

        let mut session = VerificationSession::new("sess-1", &lease, &impact);
        assert!(matches!(
            session.settle(&mut mgr, "blake3:bad").unwrap_err(),
            GovernanceError::UnverifiedSessionSettlement { .. }
        ));
        session
            .mark_rejected(vec![ERR_VER_WALL2_REJECTED.to_string()])
            .unwrap();
        let receipt = session.recover(&mut mgr, "wall2 failed").unwrap();
        assert_eq!(receipt.impacted_count, 2);
        assert!(matches!(
            mgr.get("lease-v1").unwrap().state,
            LeaseState::Aborted { .. }
        ));
    }
}
