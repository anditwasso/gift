#![no_std]
#![forbid(unsafe_code)]

//! Tier 2 Profile: RTIC/SRP priority-ceiling and single-stack deadlock audit micro-kernel.

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 10 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(10) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Maximum number of shared resources tracked in the static `#![no_std]` lock graph.
pub const MAX_RESOURCES: usize = 64;
/// Deterministic fixed-point iteration cap for Response-Time Analysis (RTA).
pub const MAX_RTA_ITERATIONS: u32 = 1024;

const VERDICT_DOMAIN_TAG: &[u8] = b"GIFT-MK-RTIC-SRP-V1\0";

/// Shared resource with its statically declared SRP priority ceiling.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedResource {
    pub id: u8,
    pub declared_ceiling: u8,
}

/// Resource lock acquisition with worst-case critical-section hold time.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResourceAccess {
    pub resource_id: u8,
    pub hold_time: u64,
}

/// Periodic/sporadic task under Stack Resource Policy (higher `priority` preempts lower).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SrpTask<'a> {
    pub id: u16,
    pub priority: u8,
    pub wcet: u64,
    pub period: u64,
    pub deadline: u64,
    pub accesses: &'a [ResourceAccess],
}

/// Directed nested lock acquisition edge (`held_resource` -> `acquired_resource`) within a task.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct LockEdge {
    pub task_id: u16,
    pub held_resource: u8,
    pub acquired_resource: u8,
}

/// Complete RTIC/SRP task and resource system submitted for audit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SrpSystem<'a> {
    pub tasks: &'a [SrpTask<'a>],
    pub resources: &'a [SharedResource],
    pub lock_edges: &'a [LockEdge],
}

/// Fail-closed rejection reason produced by SRP priority-ceiling and RTA verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SrpError {
    EmptyTaskSet,
    TooManyResources {
        count: usize,
        max: usize,
    },
    DuplicateTaskId {
        task_id: u16,
    },
    DuplicateResourceId {
        resource_id: u8,
    },
    InvalidTaskParams {
        task_id: u16,
    },
    UnknownTaskInEdge {
        task_id: u16,
    },
    UnknownResource {
        resource_id: u8,
    },
    HoldTimeExceedsWcet {
        task_id: u16,
        resource_id: u8,
    },
    UndeclaredEdgeAccess {
        task_id: u16,
        resource_id: u8,
    },
    UnderEstimatedCeiling {
        resource_id: u8,
        declared: u8,
        required: u8,
    },
    OverEstimatedCeiling {
        resource_id: u8,
        declared: u8,
        required: u8,
    },
    CircularLockDependency {
        resource_id: u8,
    },
    ArithmeticOverflow {
        task_id: u16,
    },
    DeadlineMiss {
        task_id: u16,
        response_time: u64,
        deadline: u64,
    },
    RtaDidNotConverge {
        task_id: u16,
    },
}

/// Attested verdict returned when SRP ceilings, lock acyclicity, and RTA schedulability hold.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SrpVerdict {
    pub evidence: EvidenceLevel,
    pub receipt: CoreReceipt,
    pub task_count: usize,
    pub resource_count: usize,
    pub max_response_time: u64,
}

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

/// Verifies SRP priority ceilings, acyclic lock ordering, and RTA fixed-point schedulability.
pub fn verify_srp(sys: &SrpSystem<'_>) -> Result<SrpVerdict, SrpError> {
    if sys.tasks.is_empty() {
        return Err(SrpError::EmptyTaskSet);
    }
    if sys.resources.len() > MAX_RESOURCES {
        return Err(SrpError::TooManyResources {
            count: sys.resources.len(),
            max: MAX_RESOURCES,
        });
    }
    validate_entities(sys)?;
    verify_ceilings(sys)?;
    verify_acyclic_locks(sys)?;
    let max_response_time = verify_rta_schedulability(sys)?;
    let receipt = CoreReceipt::seal(
        MK_ID,
        EvidenceLevel::Proven,
        &system_digest(sys, max_response_time),
    );
    Ok(SrpVerdict {
        evidence: EvidenceLevel::Proven,
        receipt,
        task_count: sys.tasks.len(),
        resource_count: sys.resources.len(),
        max_response_time,
    })
}

fn validate_entities(sys: &SrpSystem<'_>) -> Result<(), SrpError> {
    for (i, res) in sys.resources.iter().enumerate() {
        if sys.resources.iter().skip(i + 1).any(|o| o.id == res.id) {
            return Err(SrpError::DuplicateResourceId {
                resource_id: res.id,
            });
        }
    }
    for (i, task) in sys.tasks.iter().enumerate() {
        if task.priority == 0
            || task.wcet == 0
            || task.period == 0
            || task.deadline == 0
            || task.deadline > task.period
        {
            return Err(SrpError::InvalidTaskParams { task_id: task.id });
        }
        if sys.tasks.iter().skip(i + 1).any(|o| o.id == task.id) {
            return Err(SrpError::DuplicateTaskId { task_id: task.id });
        }
        for acc in task.accesses {
            if resource_index(sys.resources, acc.resource_id).is_none() {
                return Err(SrpError::UnknownResource {
                    resource_id: acc.resource_id,
                });
            }
            if acc.hold_time > task.wcet {
                return Err(SrpError::HoldTimeExceedsWcet {
                    task_id: task.id,
                    resource_id: acc.resource_id,
                });
            }
        }
    }
    Ok(())
}

fn verify_ceilings(sys: &SrpSystem<'_>) -> Result<(), SrpError> {
    for res in sys.resources {
        let mut max_prio: u8 = 0;
        for task in sys.tasks {
            if task.accesses.iter().any(|a| a.resource_id == res.id) && task.priority > max_prio {
                max_prio = task.priority;
            }
        }
        if res.declared_ceiling < max_prio {
            return Err(SrpError::UnderEstimatedCeiling {
                resource_id: res.id,
                declared: res.declared_ceiling,
                required: max_prio,
            });
        }
        if res.declared_ceiling > max_prio {
            return Err(SrpError::OverEstimatedCeiling {
                resource_id: res.id,
                declared: res.declared_ceiling,
                required: max_prio,
            });
        }
    }
    Ok(())
}

fn verify_acyclic_locks(sys: &SrpSystem<'_>) -> Result<(), SrpError> {
    let n = sys.resources.len();
    let mut adj = [0u64; MAX_RESOURCES];
    let mut in_degree = [0u8; MAX_RESOURCES];

    for edge in sys.lock_edges {
        let task =
            sys.tasks
                .iter()
                .find(|t| t.id == edge.task_id)
                .ok_or(SrpError::UnknownTaskInEdge {
                    task_id: edge.task_id,
                })?;
        let from =
            resource_index(sys.resources, edge.held_resource).ok_or(SrpError::UnknownResource {
                resource_id: edge.held_resource,
            })?;
        let to = resource_index(sys.resources, edge.acquired_resource).ok_or(
            SrpError::UnknownResource {
                resource_id: edge.acquired_resource,
            },
        )?;
        if !task
            .accesses
            .iter()
            .any(|a| a.resource_id == edge.held_resource)
        {
            return Err(SrpError::UndeclaredEdgeAccess {
                task_id: edge.task_id,
                resource_id: edge.held_resource,
            });
        }
        if !task
            .accesses
            .iter()
            .any(|a| a.resource_id == edge.acquired_resource)
        {
            return Err(SrpError::UndeclaredEdgeAccess {
                task_id: edge.task_id,
                resource_id: edge.acquired_resource,
            });
        }
        if from == to {
            return Err(SrpError::CircularLockDependency {
                resource_id: edge.held_resource,
            });
        }
        let bit = 1u64 << to;
        if (adj[from] & bit) == 0 {
            adj[from] |= bit;
            in_degree[to] += 1;
        }
    }

    let mut visited: u64 = 0;
    for _ in 0..n {
        let next = in_degree
            .iter()
            .enumerate()
            .take(n)
            .find(|(idx, deg)| (visited & (1u64 << *idx)) == 0 && **deg == 0)
            .map(|(idx, _)| idx);
        let Some(u) = next else {
            let cyc = (0..n)
                .find(|idx| (visited & (1u64 << *idx)) == 0)
                .unwrap_or(0);
            return Err(SrpError::CircularLockDependency {
                resource_id: sys.resources[cyc].id,
            });
        };
        visited |= 1u64 << u;
        let neighbors = adj[u];
        for (v, deg) in in_degree.iter_mut().enumerate().take(n) {
            if (neighbors & (1u64 << v)) != 0 {
                *deg -= 1;
            }
        }
    }
    Ok(())
}

fn verify_rta_schedulability(sys: &SrpSystem<'_>) -> Result<u64, SrpError> {
    let mut max_rt: u64 = 0;
    for (i, task_i) in sys.tasks.iter().enumerate() {
        let mut blocking: u64 = 0;
        for task_j in sys.tasks.iter().filter(|t| t.priority < task_i.priority) {
            for acc in task_j.accesses {
                if let Some(r_idx) = resource_index(sys.resources, acc.resource_id)
                    && sys.resources[r_idx].declared_ceiling >= task_i.priority
                    && acc.hold_time > blocking
                {
                    blocking = acc.hold_time;
                }
            }
        }
        let base = task_i
            .wcet
            .checked_add(blocking)
            .ok_or(SrpError::ArithmeticOverflow { task_id: task_i.id })?;
        if base > task_i.deadline {
            return Err(SrpError::DeadlineMiss {
                task_id: task_i.id,
                response_time: base,
                deadline: task_i.deadline,
            });
        }
        let mut r = base;
        let mut converged = false;
        for _ in 0..MAX_RTA_ITERATIONS {
            let mut interference: u64 = 0;
            for (j, task_j) in sys.tasks.iter().enumerate() {
                if j != i && task_j.priority >= task_i.priority {
                    let contrib = r
                        .div_ceil(task_j.period)
                        .checked_mul(task_j.wcet)
                        .ok_or(SrpError::ArithmeticOverflow { task_id: task_i.id })?;
                    interference = interference
                        .checked_add(contrib)
                        .ok_or(SrpError::ArithmeticOverflow { task_id: task_i.id })?;
                }
            }
            let next_r = base
                .checked_add(interference)
                .ok_or(SrpError::ArithmeticOverflow { task_id: task_i.id })?;
            if next_r > task_i.deadline {
                return Err(SrpError::DeadlineMiss {
                    task_id: task_i.id,
                    response_time: next_r,
                    deadline: task_i.deadline,
                });
            }
            if next_r == r {
                converged = true;
                break;
            }
            r = next_r;
        }
        if !converged {
            return Err(SrpError::RtaDidNotConverge { task_id: task_i.id });
        }
        max_rt = max_rt.max(r);
    }
    Ok(max_rt)
}

fn resource_index(resources: &[SharedResource], resource_id: u8) -> Option<usize> {
    resources.iter().position(|r| r.id == resource_id)
}

fn system_digest(sys: &SrpSystem<'_>, max_response_time: u64) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(VERDICT_DOMAIN_TAG);
    h.update(&(sys.tasks.len() as u64).to_le_bytes());
    for t in sys.tasks {
        h.update(&t.id.to_le_bytes());
        h.update(&[t.priority]);
        h.update(&t.wcet.to_le_bytes());
        h.update(&t.period.to_le_bytes());
        h.update(&t.deadline.to_le_bytes());
        h.update(&(t.accesses.len() as u64).to_le_bytes());
        for a in t.accesses {
            h.update(&[a.resource_id]);
            h.update(&a.hold_time.to_le_bytes());
        }
    }
    h.update(&(sys.resources.len() as u64).to_le_bytes());
    for r in sys.resources {
        h.update(&[r.id, r.declared_ceiling]);
    }
    h.update(&(sys.lock_edges.len() as u64).to_le_bytes());
    for e in sys.lock_edges {
        h.update(&e.task_id.to_le_bytes());
        h.update(&[e.held_resource, e.acquired_resource]);
    }
    h.update(&max_response_time.to_le_bytes());
    h.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mk_id_and_stub_fail_closed() {
        assert_eq!(MK_ID.get(), 10);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }

    #[test]
    fn schedulable_srp_task_set_attested() {
        let t0_acc = [ResourceAccess {
            resource_id: 0,
            hold_time: 1,
        }];
        let t2_acc = [ResourceAccess {
            resource_id: 0,
            hold_time: 2,
        }];
        let tasks = [
            SrpTask {
                id: 0,
                priority: 3,
                wcet: 2,
                period: 10,
                deadline: 10,
                accesses: &t0_acc,
            },
            SrpTask {
                id: 1,
                priority: 2,
                wcet: 3,
                period: 15,
                deadline: 15,
                accesses: &[],
            },
            SrpTask {
                id: 2,
                priority: 1,
                wcet: 4,
                period: 30,
                deadline: 30,
                accesses: &t2_acc,
            },
        ];
        let resources = [SharedResource {
            id: 0,
            declared_ceiling: 3,
        }];
        let sys = SrpSystem {
            tasks: &tasks,
            resources: &resources,
            lock_edges: &[],
        };
        let verdict = verify_srp(&sys).expect("task set must be schedulable");
        assert_eq!(verdict.evidence, EvidenceLevel::Proven);
        assert_eq!(verdict.receipt.mk_id(), MK_ID);
        assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
        assert_eq!(verdict.task_count, 3);
        assert_eq!(verdict.resource_count, 1);
        assert_eq!(verdict.max_response_time, 9);
    }

    #[test]
    fn rejects_under_estimated_ceiling() {
        let t0_acc = [ResourceAccess {
            resource_id: 0,
            hold_time: 1,
        }];
        let t1_acc = [ResourceAccess {
            resource_id: 0,
            hold_time: 1,
        }];
        let tasks = [
            SrpTask {
                id: 0,
                priority: 4,
                wcet: 2,
                period: 10,
                deadline: 10,
                accesses: &t0_acc,
            },
            SrpTask {
                id: 1,
                priority: 1,
                wcet: 2,
                period: 20,
                deadline: 20,
                accesses: &t1_acc,
            },
        ];
        let resources = [SharedResource {
            id: 0,
            declared_ceiling: 2,
        }];
        let sys = SrpSystem {
            tasks: &tasks,
            resources: &resources,
            lock_edges: &[],
        };
        assert_eq!(
            verify_srp(&sys),
            Err(SrpError::UnderEstimatedCeiling {
                resource_id: 0,
                declared: 2,
                required: 4
            })
        );
    }

    #[test]
    fn rejects_deadline_miss_and_circular_lock() {
        let tasks_miss = [
            SrpTask {
                id: 0,
                priority: 2,
                wcet: 6,
                period: 10,
                deadline: 10,
                accesses: &[],
            },
            SrpTask {
                id: 1,
                priority: 1,
                wcet: 6,
                period: 12,
                deadline: 12,
                accesses: &[],
            },
        ];
        let sys_miss = SrpSystem {
            tasks: &tasks_miss,
            resources: &[],
            lock_edges: &[],
        };
        assert_eq!(
            verify_srp(&sys_miss),
            Err(SrpError::DeadlineMiss {
                task_id: 1,
                response_time: 18,
                deadline: 12
            })
        );

        let both = [
            ResourceAccess {
                resource_id: 0,
                hold_time: 1,
            },
            ResourceAccess {
                resource_id: 1,
                hold_time: 1,
            },
        ];
        let tasks_cyc = [
            SrpTask {
                id: 0,
                priority: 2,
                wcet: 2,
                period: 20,
                deadline: 20,
                accesses: &both,
            },
            SrpTask {
                id: 1,
                priority: 1,
                wcet: 2,
                period: 20,
                deadline: 20,
                accesses: &both,
            },
        ];
        let res_cyc = [
            SharedResource {
                id: 0,
                declared_ceiling: 2,
            },
            SharedResource {
                id: 1,
                declared_ceiling: 2,
            },
        ];
        let edges = [
            LockEdge {
                task_id: 0,
                held_resource: 0,
                acquired_resource: 1,
            },
            LockEdge {
                task_id: 1,
                held_resource: 1,
                acquired_resource: 0,
            },
        ];
        let sys_cyc = SrpSystem {
            tasks: &tasks_cyc,
            resources: &res_cyc,
            lock_edges: &edges,
        };
        assert!(matches!(
            verify_srp(&sys_cyc),
            Err(SrpError::CircularLockDependency { .. })
        ));
    }
}
