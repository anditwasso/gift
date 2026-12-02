// SPDX-License-Identifier: MPL-2.0
use gift_mk_rtic_srp::*;
use gift_tcb_core::EvidenceLevel;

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
