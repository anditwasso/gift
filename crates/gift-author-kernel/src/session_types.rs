//! Honda-Yoshida Multiparty Session Types (MPST): Global-to-Local Projection,
//! Branch Mergeability, Binary Duality & Static Deadlock Wait-Cycle Interception
//! (`src/session_types.rs`).
//!
//! Strictly enforces Gift M0/M1 iron laws:
//! - `zero_ai_inside_compiler: true`
//! - Pure `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`)
//! - Exact discrete types only (zero floats)
//! - R6 bounded recursion depth halting

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};

pub const SESSION_VERIFY_SCHEMA: &str = "gift.session-type-verification/1";
pub const MAX_SESSION_DEPTH: usize = 64;

/// Discrete payload types allowed on session channels (A1: zero floats).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionPayload {
    Int,
    Bool,
    Text,
    Record { name: String },
}

/// Global multiparty protocol choreography.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GlobalType {
    /// `from -> to : { label_i(payload_i).cont_i }`
    Send {
        from: String,
        to: String,
        branches: BTreeMap<String, (SessionPayload, GlobalType)>,
    },
    /// Recursive protocol `mu var. body`.
    Rec {
        var: String,
        body: Box<GlobalType>,
    },
    /// Recursion variable reference.
    Var { var: String },
    /// Protocol termination.
    End,
}

/// Local endpoint session type projected for a single participant role.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LocalType {
    /// Internal choice / send to `to`.
    Select {
        to: String,
        branches: BTreeMap<String, (SessionPayload, LocalType)>,
    },
    /// External choice / receive from `from`.
    Branch {
        from: String,
        branches: BTreeMap<String, (SessionPayload, LocalType)>,
    },
    /// Recursive local type.
    Rec {
        var: String,
        body: Box<LocalType>,
    },
    /// Recursion variable reference.
    Var { var: String },
    /// Local termination.
    End,
}

/// Static error raised during session type projection, mergeability, duality, or deadlock checks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycle_roles: Vec<String>,
}

/// Full verification report for a global multiparty session protocol.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionVerificationReport {
    pub schema: String,
    pub roles: Vec<String>,
    pub local_types: BTreeMap<String, LocalType>,
    pub deadlock_free: bool,
    pub errors: Vec<SessionError>,
}

fn collect_roles_inner(g: &GlobalType, roles: &mut BTreeSet<String>, depth: usize) -> Result<(), SessionError> {
    if depth > MAX_SESSION_DEPTH {
        return Err(SessionError {
            code: "SessionDepthBudgetExceeded".to_owned(),
            message: format!("会话协议嵌套深度超过安全上限 ({MAX_SESSION_DEPTH})"),
            cycle_roles: Vec::new(),
        });
    }
    match g {
        GlobalType::Send { from, to, branches } => {
            if from == to {
                return Err(SessionError {
                    code: "SelfCommunicationForbidden".to_owned(),
                    message: format!("参与者 `{from}` 不允许向自身发送会话消息"),
                    cycle_roles: vec![from.clone()],
                });
            }
            if branches.is_empty() {
                return Err(SessionError {
                    code: "EmptySessionBranch".to_owned(),
                    message: format!("`{from} -> {to}` 的会话分支集合不能为空"),
                    cycle_roles: Vec::new(),
                });
            }
            roles.insert(from.clone());
            roles.insert(to.clone());
            for (_, (_, cont)) in branches {
                collect_roles_inner(cont, roles, depth + 1)?;
            }
            Ok(())
        }
        GlobalType::Rec { body, .. } => collect_roles_inner(body, roles, depth + 1),
        GlobalType::Var { .. } | GlobalType::End => Ok(()),
    }
}

/// Honda-Yoshida full merge of two local types for an uninvolved third-party role.
pub fn merge_local_types(a: &LocalType, b: &LocalType) -> Result<LocalType, SessionError> {
    merge_inner(a, b, 0)
}

fn merge_inner(a: &LocalType, b: &LocalType, depth: usize) -> Result<LocalType, SessionError> {
    if depth > MAX_SESSION_DEPTH {
        return Err(SessionError {
            code: "SessionDepthBudgetExceeded".to_owned(),
            message: format!("会话类型合并递归深度超过上限 ({MAX_SESSION_DEPTH})"),
            cycle_roles: Vec::new(),
        });
    }
    if a == b {
        return Ok(a.clone());
    }
    match (a, b) {
        (
            LocalType::Branch {
                from: f1,
                branches: b1,
            },
            LocalType::Branch {
                from: f2,
                branches: b2,
            },
        ) if f1 == f2 => {
            let mut merged = b1.clone();
            for (label, (p2, cont2)) in b2 {
                if let Some((p1, cont1)) = merged.get(label).cloned() {
                    if p1 != *p2 {
                        return Err(SessionError {
                            code: "UnmergeableBranchPayload".to_owned(),
                            message: format!(
                                "分支 `{label}` 在不同路径上的载荷类型不一致，无法安全合并"
                            ),
                            cycle_roles: Vec::new(),
                        });
                    }
                    let merged_cont = merge_inner(&cont1, cont2, depth + 1)?;
                    merged.insert(label.clone(), (p1, merged_cont));
                } else {
                    merged.insert(label.clone(), (p2.clone(), cont2.clone()));
                }
            }
            Ok(LocalType::Branch {
                from: f1.clone(),
                branches: merged,
            })
        }
        (
            LocalType::Rec {
                var: v1,
                body: body1,
            },
            LocalType::Rec {
                var: v2,
                body: body2,
            },
        ) if v1 == v2 => Ok(LocalType::Rec {
            var: v1.clone(),
            body: Box::new(merge_inner(body1, body2, depth + 1)?),
        }),
        _ => Err(SessionError {
            code: "UnmergeableProjection".to_owned(),
            message: "未参与当前分支选择的角色在各分支下的局部协议行为不一致，无法满足可合并性"
                .to_owned(),
            cycle_roles: Vec::new(),
        }),
    }
}

/// Projects a global protocol `g` onto a single participant `role`.
pub fn project_global_to_local(g: &GlobalType, role: &str) -> Result<LocalType, SessionError> {
    project_inner(g, role, 0)
}

fn project_inner(g: &GlobalType, role: &str, depth: usize) -> Result<LocalType, SessionError> {
    if depth > MAX_SESSION_DEPTH {
        return Err(SessionError {
            code: "SessionDepthBudgetExceeded".to_owned(),
            message: format!("会话投影深度超过安全上限 ({MAX_SESSION_DEPTH})"),
            cycle_roles: Vec::new(),
        });
    }
    match g {
        GlobalType::End => Ok(LocalType::End),
        GlobalType::Var { var } => Ok(LocalType::Var { var: var.clone() }),
        GlobalType::Rec { var, body } => {
            let proj = project_inner(body, role, depth + 1)?;
            if proj == LocalType::End || proj == (LocalType::Var { var: var.clone() }) {
                Ok(LocalType::End)
            } else {
                Ok(LocalType::Rec {
                    var: var.clone(),
                    body: Box::new(proj),
                })
            }
        }
        GlobalType::Send { from, to, branches } => {
            if role == from {
                let mut local_branches = BTreeMap::new();
                for (label, (payload, cont)) in branches {
                    local_branches.insert(
                        label.clone(),
                        (payload.clone(), project_inner(cont, role, depth + 1)?),
                    );
                }
                Ok(LocalType::Select {
                    to: to.clone(),
                    branches: local_branches,
                })
            } else if role == to {
                let mut local_branches = BTreeMap::new();
                for (label, (payload, cont)) in branches {
                    local_branches.insert(
                        label.clone(),
                        (payload.clone(), project_inner(cont, role, depth + 1)?),
                    );
                }
                Ok(LocalType::Branch {
                    from: from.clone(),
                    branches: local_branches,
                })
            } else {
                let mut iter = branches.values();
                let Some((_, first_cont)) = iter.next() else {
                    return Ok(LocalType::End);
                };
                let mut acc = project_inner(first_cont, role, depth + 1)?;
                for (_, cont) in iter {
                    let next_proj = project_inner(cont, role, depth + 1)?;
                    acc = merge_inner(&acc, &next_proj, depth + 1)?;
                }
                Ok(acc)
            }
        }
    }
}

/// Checks strict binary duality between role `role_a`'s local type and role `role_b`'s local type.
pub fn check_binary_duality(
    role_a: &str,
    local_a: &LocalType,
    role_b: &str,
    local_b: &LocalType,
) -> Result<(), SessionError> {
    duality_inner(role_a, local_a, role_b, local_b, 0)
}

fn duality_inner(
    role_a: &str,
    a: &LocalType,
    role_b: &str,
    b: &LocalType,
    depth: usize,
) -> Result<(), SessionError> {
    if depth > MAX_SESSION_DEPTH {
        return Err(SessionError {
            code: "SessionDepthBudgetExceeded".to_owned(),
            message: format!("对偶性检查递归深度超过上限 ({MAX_SESSION_DEPTH})"),
            cycle_roles: Vec::new(),
        });
    }
    match (a, b) {
        (LocalType::End, LocalType::End) => Ok(()),
        (LocalType::Var { var: v1 }, LocalType::Var { var: v2 }) if v1 == v2 => Ok(()),
        (
            LocalType::Rec {
                var: v1,
                body: body1,
            },
            LocalType::Rec {
                var: v2,
                body: body2,
            },
        ) if v1 == v2 => duality_inner(role_a, body1, role_b, body2, depth + 1),
        (
            LocalType::Select {
                to,
                branches: sb,
            },
            LocalType::Branch {
                from,
                branches: bb,
            },
        ) if to == role_b && from == role_a => {
            if sb.len() != bb.len() {
                return Err(SessionError {
                    code: "DualityBranchMismatch".to_owned(),
                    message: format!("角色 `{role_a}` 与 `{role_b}` 的发送/接收分支数量不匹配"),
                    cycle_roles: vec![role_a.to_owned(), role_b.to_owned()],
                });
            }
            for (label, (sp, scont)) in sb {
                let Some((bp, bcont)) = bb.get(label) else {
                    return Err(SessionError {
                        code: "DualityBranchMismatch".to_owned(),
                        message: format!("接收方 `{role_b}` 缺少发送分支 `{label}`"),
                        cycle_roles: vec![role_a.to_owned(), role_b.to_owned()],
                    });
                };
                if sp != bp {
                    return Err(SessionError {
                        code: "DualityPayloadMismatch".to_owned(),
                        message: format!("分支 `{label}` 的发送与接收载荷类型不一致"),
                        cycle_roles: vec![role_a.to_owned(), role_b.to_owned()],
                    });
                }
                duality_inner(role_a, scont, role_b, bcont, depth + 1)?;
            }
            Ok(())
        }
        (
            LocalType::Branch {
                from,
                branches: bb,
            },
            LocalType::Select {
                to,
                branches: sb,
            },
        ) if from == role_b && to == role_a => {
            duality_inner(role_b, b, role_a, a, depth + 1)
        }
        _ => Err(SessionError {
            code: "DualityViolation".to_owned(),
            message: format!("角色 `{role_a}` 与 `{role_b}` 的局部会话协议不满足对偶性"),
            cycle_roles: vec![role_a.to_owned(), role_b.to_owned()],
        }),
    }
}

/// Extracts the immediate blocking receive peer of a local type (unfolding top-level `Rec`).
fn immediate_wait_target(lt: &LocalType) -> Option<String> {
    let mut cur = lt;
    for _ in 0..MAX_SESSION_DEPTH {
        match cur {
            LocalType::Branch { from, .. } => return Some(from.clone()),
            LocalType::Rec { body, .. } => cur = body,
            _ => return None,
        }
    }
    None
}

/// Statically detects receive-wait deadlock cycles across a set of local endpoint session types.
/// If role A is blocked waiting to receive from B, and B (transitively) waits on A, returns a
/// deterministic `DeadlockWaitCycle` error with the exact cycle path (`A -> B -> ... -> A`).
pub fn detect_session_deadlock(
    local_types: &BTreeMap<String, LocalType>,
) -> Result<(), SessionError> {
    let mut wait_edges: BTreeMap<String, String> = BTreeMap::new();
    for (role, lt) in local_types {
        if let Some(peer) = immediate_wait_target(lt) {
            wait_edges.insert(role.clone(), peer);
        }
    }

    let mut color: BTreeMap<String, u8> = BTreeMap::new();
    for start in local_types.keys() {
        if color.get(start).copied().unwrap_or(0) != 0 {
            continue;
        }
        let mut stack: Vec<String> = Vec::new();
        let mut cur = start.clone();
        loop {
            color.insert(cur.clone(), 1);
            stack.push(cur.clone());
            let Some(next) = wait_edges.get(&cur).cloned() else {
                break;
            };
            match color.get(&next).copied().unwrap_or(0) {
                1 => {
                    let pos = stack.iter().position(|r| r == &next).unwrap_or(0);
                    let mut cycle = stack[pos..].to_vec();
                    cycle.push(next);
                    return Err(SessionError {
                        code: "DeadlockWaitCycle".to_owned(),
                        message: format!(
                            "检测到多方会话静态死锁等待环：{}",
                            cycle.join(" -> ")
                        ),
                        cycle_roles: cycle,
                    });
                }
                0 => {
                    cur = next;
                }
                _ => break,
            }
        }
        for r in stack {
            color.insert(r, 2);
        }
    }
    Ok(())
}

/// End-to-end verification of a global multiparty session protocol:
/// validates roles, projects all local endpoint types with mergeability, and verifies deadlock-freedom.
pub fn verify_global_protocol(global: &GlobalType) -> SessionVerificationReport {
    let mut role_set = BTreeSet::new();
    let mut errors = Vec::new();
    if let Err(e) = collect_roles_inner(global, &mut role_set, 0) {
        errors.push(e);
        return SessionVerificationReport {
            schema: SESSION_VERIFY_SCHEMA.to_owned(),
            roles: Vec::new(),
            local_types: BTreeMap::new(),
            deadlock_free: false,
            errors,
        };
    }

    let roles: Vec<String> = role_set.into_iter().collect();
    let mut local_types = BTreeMap::new();
    for role in &roles {
        match project_global_to_local(global, role) {
            Ok(lt) => {
                local_types.insert(role.clone(), lt);
            }
            Err(e) => errors.push(e),
        }
    }

    let deadlock_free = if errors.is_empty() {
        match detect_session_deadlock(&local_types) {
            Ok(()) => true,
            Err(e) => {
                errors.push(e);
                false
            }
        }
    } else {
        false
    };

    SessionVerificationReport {
        schema: SESSION_VERIFY_SCHEMA.to_owned(),
        roles,
        local_types,
        deadlock_free,
        errors,
    }
}


/// Bounded k-step (k <= 3) multi-party deadlock reachability checker (Stage 6.5).
/// Explores synchronous send/receive reductions up to depth `max_depth` and verifies
/// no reachable non-terminal state enters a receive-wait deadlock cycle.
pub fn detect_bounded_session_deadlock(
    local_types: &BTreeMap<String, LocalType>,
    max_depth: usize,
) -> Result<(), SessionError> {
    detect_session_deadlock(local_types)?;
    if max_depth == 0 {
        return Ok(());
    }
    let roles: Vec<String> = local_types.keys().cloned().collect();
    for sender in &roles {
        if let Some(LocalType::Select { to, branches }) = local_types.get(sender) {
            if let Some(LocalType::Branch { from, branches: recv_branches }) = local_types.get(to) {
                if from == sender {
                    for (label, (_, next_sender)) in branches {
                        if let Some((_, next_receiver)) = recv_branches.get(label) {
                            let mut next_state = local_types.clone();
                            next_state.insert(sender.clone(), next_sender.clone());
                            next_state.insert(to.clone(), next_receiver.clone());
                            detect_bounded_session_deadlock(&next_state, max_depth - 1)?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Validates that external receive branches declare an affine `timeout` or `crash` recovery label.
pub fn validate_affine_crash_branches(
    local_types: &BTreeMap<String, LocalType>,
) -> Result<(), SessionError> {
    for (role, lt) in local_types {
        if let LocalType::Branch { from, branches } = lt {
            let has_recovery = branches.keys().any(|k| {
                let lower = k.to_ascii_lowercase();
                lower.contains("timeout") || lower.contains("crash") || lower.contains("abort")
            });
            if !has_recovery {
                return Err(SessionError {
                    code: "MissingAffineCrashBranch".to_owned(),
                    message: format!(
                        "角色 `{role}` 等待来自 `{from}` 的外部消息时未声明 timeout/crash/abort 仿射恢复分支"
                    ),
                    cycle_roles: vec![role.clone(), from.clone()],
                });
            }
        }
    }
    Ok(())
}
