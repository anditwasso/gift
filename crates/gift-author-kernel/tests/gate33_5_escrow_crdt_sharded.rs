#![forbid(unsafe_code)]
//! Gate 33.5 Integration Tests:
//! - Escrow Coordination-Free Bounded Counter (`EscrowCluster`: `local_spend`,
//!   `local_deposit`, `transfer_right`, `global_balance() >= 0` without global lock)
//! - G-Counter & PN-Counter CRDT Join-Semilattice Laws (`GCounter`: `inc`, `merge`
//!   commutativity, associativity, idempotence, LUB, and Escrow+CRDT merge safety)
//! - Sharded Ledger Global Conservation (`ShardedLedger`: `transfer_shard` and
//!   arbitrary batches conserving `total_supply()`)
//!
//! 1:1 aligned with Lean 4 `Gift24` (Part 3) & `Gift29`.

use std::collections::BTreeMap;

use gift_author_kernel::escrow_crdt::{
    EscrowCluster, EscrowError, EscrowOp, GCounter, LedgerError, PNCounter, ShardTransfer,
    ShardedLedger, escrow_crdt_merge,
};

// ============================================================================
// Invariant 1: Escrow Coordination-Free Bounded Counter (Gift29 Section 2)
// ============================================================================

#[test]
fn gate33_5_escrow_local_spend_zero_coord_preserves_global_nonneg() {
    let mut cluster = EscrowCluster::from_replicas([("us-east", 500), ("eu-west", 300), ("ap-sg", 200)]);
    assert!(cluster.check_invariant());
    assert_eq!(cluster.total_rights(), 1_000);
    assert_eq!(cluster.total_spent(), 0);
    assert_eq!(cluster.global_balance(), 1_000);

    // Coordination-free local spends across independent replicas.
    assert_eq!(cluster.local_spend("us-east", 400), Ok(100));
    assert_eq!(cluster.local_spend("eu-west", 300), Ok(0));
    assert_eq!(cluster.local_spend("ap-sg", 150), Ok(50));
    assert!(cluster.check_invariant());
    assert_eq!(cluster.total_rights(), 1_000);
    assert_eq!(cluster.total_spent(), 850);
    assert_eq!(cluster.global_balance(), 150);

    // Overspending a replica's local escrow is rejected without touching other replicas.
    assert_eq!(
        cluster.local_spend("us-east", 101),
        Err(EscrowError::InsufficientLocalRights {
            replica: "us-east".to_string(),
            requested: 101,
            available: 100,
        })
    );
    assert_eq!(
        cluster.local_spend("eu-west", 1),
        Err(EscrowError::InsufficientLocalRights {
            replica: "eu-west".to_string(),
            requested: 1,
            available: 0,
        })
    );

    // Exact exhaustion reaches global_balance == 0 and rejects any further spend.
    assert_eq!(cluster.local_spend("us-east", 100), Ok(0));
    assert_eq!(cluster.local_spend("ap-sg", 50), Ok(0));
    assert_eq!(cluster.global_balance(), 0);
    assert!(cluster.check_invariant());
    assert!(cluster.local_spend("ap-sg", 1).is_err());
    assert!(cluster.global_balance() >= 0);
}

#[test]
fn gate33_5_escrow_transfer_right_conserves_total_rights_and_safety() {
    let mut cluster = EscrowCluster::from_replicas([("r0", 1_000), ("r1", 250), ("r2", 0)]);
    assert_eq!(cluster.local_spend("r0", 600), Ok(400));

    let rights_before = cluster.total_rights();
    let spent_before = cluster.total_spent();

    // Transferring more than unspent local rights (400) must fail atomically.
    assert_eq!(
        cluster.transfer_right("r0", "r2", 401),
        Err(EscrowError::InsufficientLocalRights {
            replica: "r0".to_string(),
            requested: 401,
            available: 400,
        })
    );
    assert_eq!(cluster.total_rights(), rights_before);
    assert_eq!(cluster.total_spent(), spent_before);

    // Transfer valid unspent rights from r0 -> r2, and self-transfer r1 -> r1.
    assert_eq!(cluster.transfer_right("r0", "r2", 350), Ok(()));
    assert_eq!(cluster.transfer_right("r1", "r1", 100), Ok(()));
    assert_eq!(cluster.total_rights(), rights_before);
    assert_eq!(cluster.total_spent(), spent_before);
    assert_eq!(cluster.rights_at("r0"), 650);
    assert_eq!(cluster.rights_at("r2"), 350);
    assert_eq!(cluster.local_available("r0"), 50);
    assert_eq!(cluster.local_available("r2"), 350);
    assert!(cluster.check_invariant());

    // Now r2 can spend locally up to its newly acquired rights without global lock.
    assert_eq!(cluster.local_spend("r2", 350), Ok(0));
    assert!(cluster.check_invariant());
    assert!(cluster.global_balance() >= 0);
    assert_eq!(cluster.global_balance(), 300);
}

#[test]
fn gate33_5_escrow_interleaved_trace_and_overflow_safety() {
    let mut cluster = EscrowCluster::from_replicas([("a", 100), ("b", 100), ("c", 100)]);
    let trace = vec![
        EscrowOp::Spend {
            replica: "a".to_string(),
            amount: 40,
        },
        EscrowOp::Transfer {
            from: "a".to_string(),
            to: "b".to_string(),
            amount: 60,
        },
        EscrowOp::Spend {
            replica: "b".to_string(),
            amount: 160,
        },
        EscrowOp::Deposit {
            replica: "c".to_string(),
            amount: 50,
        },
        EscrowOp::Transfer {
            from: "c".to_string(),
            to: "a".to_string(),
            amount: 120,
        },
        EscrowOp::Spend {
            replica: "a".to_string(),
            amount: 120,
        },
        EscrowOp::Spend {
            replica: "c".to_string(),
            amount: 30,
        },
    ];

    assert_eq!(cluster.exec_trace(&trace), Ok(()));
    assert!(cluster.check_invariant());
    assert_eq!(cluster.total_rights(), 350);
    assert_eq!(cluster.total_spent(), 350);
    assert_eq!(cluster.global_balance(), 0);

    // Overflow guard: depositing past u64::MAX must return ArithmeticOverflow cleanly.
    let mut max_cluster = EscrowCluster::from_replicas([("x", u64::MAX), ("y", 10)]);
    assert_eq!(
        max_cluster.local_deposit("x", 1),
        Err(EscrowError::ArithmeticOverflow)
    );
    assert_eq!(
        max_cluster.transfer_right("y", "x", 1),
        Err(EscrowError::ArithmeticOverflow)
    );
    assert!(max_cluster.check_invariant());
}

// ============================================================================
// Invariant 2: G-Counter & PN-Counter CRDT Semilattice Laws (Gift29 Sec 3 & 4)
// ============================================================================

#[test]
fn gate33_5_gcounter_merge_is_commutative_associative_and_idempotent() {
    let mut a = GCounter::zero();
    a.inc("r1", 5).expect("inc");
    a.inc("r2", 2).expect("inc");
    a.inc("r3", 0).expect("zero inc is canonical no-op");

    let mut b = GCounter::zero();
    b.inc("r2", 9).expect("inc");
    b.inc("r3", 4).expect("inc");

    let mut c = GCounter::zero();
    c.inc("r1", 3).expect("inc");
    c.inc("r3", 7).expect("inc");
    c.inc("r4", 11).expect("inc");

    // Commutativity: merge(a, b) == merge(b, a)
    assert_eq!(a.merge(&b), b.merge(&a));
    assert_eq!(b.merge(&c), c.merge(&b));
    assert_eq!(a.merge(&c), c.merge(&a));

    // Associativity: merge(merge(a, b), c) == merge(a, merge(b, c))
    assert_eq!(a.merge(&b).merge(&c), a.merge(&b.merge(&c)));

    // Idempotence: merge(a, a) == a
    assert_eq!(a.merge(&a), a);
    assert_eq!(b.merge(&b), b);
    assert_eq!(c.merge(&c), c);

    // Identity with zero
    assert_eq!(a.merge(&GCounter::zero()), a);
    assert_eq!(GCounter::zero().merge(&a), a);

    // Least Upper Bound (LUB) property
    let ab = a.merge(&b);
    assert!(a.le(&ab));
    assert!(b.le(&ab));
    let abc = ab.merge(&c);
    assert!(a.le(&abc));
    assert!(b.le(&abc));
    assert!(c.le(&abc));
    assert_eq!(abc.get("r1"), 5);
    assert_eq!(abc.get("r2"), 9);
    assert_eq!(abc.get("r3"), 7);
    assert_eq!(abc.get("r4"), 11);
    assert_eq!(abc.value(), 32);
}

#[test]
fn gate33_5_escrow_crdt_unifying_merge_preserves_global_nonneg() {
    let mut rights_map = BTreeMap::new();
    rights_map.insert("r0".to_string(), 100);
    rights_map.insert("r1".to_string(), 200);
    rights_map.insert("r2".to_string(), 50);
    let rights = GCounter::from_counts(rights_map.clone());

    // Two divergent asynchronous replica views of spends, each obeying local bounds.
    let mut view_a = GCounter::zero();
    view_a.inc("r0", 80).expect("inc");
    view_a.inc("r1", 50).expect("inc");

    let mut view_b = GCounter::zero();
    view_b.inc("r0", 30).expect("inc");
    view_b.inc("r1", 190).expect("inc");
    view_b.inc("r2", 50).expect("inc");

    let merged = escrow_crdt_merge(&rights, &view_a, &view_b).expect("valid bounded merge");
    assert!(merged.le(&rights));
    assert_eq!(merged.get("r0"), 80);
    assert_eq!(merged.get("r1"), 190);
    assert_eq!(merged.get("r2"), 50);
    assert!((rights.value() as i128) - (merged.value() as i128) >= 0);
    assert_eq!((rights.value() as i128) - (merged.value() as i128), 30);

    // Applying the same CRDT merge into EscrowCluster preserves EscrowInv & GlobalNonNeg.
    let mut cluster = EscrowCluster::new(rights_map);
    cluster.merge_spent_crdt(&view_a).expect("merge view_a");
    cluster.merge_spent_crdt(&view_b).expect("merge view_b");
    assert!(cluster.check_invariant());
    assert_eq!(cluster.spent_gcounter(), merged);
    assert_eq!(cluster.global_balance(), 30);

    // A forged view exceeding a replica's rights is rejected.
    let mut forged = GCounter::zero();
    forged.inc("r2", 51).expect("inc");
    assert_eq!(
        cluster.merge_spent_crdt(&forged),
        Err(EscrowError::EscrowBoundViolation {
            replica: "r2".to_string(),
            spent: 51,
            rights: 50,
        })
    );
    assert!(cluster.check_invariant());

    // PN-Counter semilattice & escrow non-negativity corollary.
    let mut pn_a = PNCounter::new();
    pn_a.inc("r0", 100).expect("inc");
    pn_a.dec("r0", 60).expect("dec");
    let mut pn_b = PNCounter::new();
    pn_b.inc("r1", 80).expect("inc");
    pn_b.dec("r1", 75).expect("dec");
    assert!(pn_a.is_locally_nonneg());
    assert!(pn_b.is_locally_nonneg());

    let pn_ab = pn_a.merge(&pn_b);
    assert_eq!(pn_ab, pn_b.merge(&pn_a));
    assert_eq!(pn_ab.merge(&pn_ab), pn_ab);
    assert!(pn_ab.is_locally_nonneg());
    assert!(pn_ab.value() >= 0);
    assert_eq!(pn_ab.value(), 45);
}

// ============================================================================
// Invariant 3: Sharded Ledger Global Conservation (Gift24 Part 3)
// ============================================================================

#[test]
fn gate33_5_sharded_ledger_conserves_total_supply_across_transfers_and_batches() {
    let mut ledger = ShardedLedger::from_shards([
        ("shard-0", 10_000),
        ("shard-1", 25_000),
        ("shard-2", -5_000),
        ("shard-3", 70_000),
    ]);
    let initial_supply = ledger.total_supply();
    assert_eq!(initial_supply, 100_000);

    // Individual cross-shard transfers including negative adjustment and self-transfer.
    assert_eq!(ledger.transfer_shard("shard-0", "shard-1", 4_250), Ok(()));
    assert_eq!(ledger.total_supply(), initial_supply);

    assert_eq!(ledger.transfer_shard("shard-3", "shard-2", 5_000), Ok(()));
    assert_eq!(ledger.total_supply(), initial_supply);
    assert_eq!(ledger.balance("shard-2"), Some(0));

    assert_eq!(ledger.transfer_shard("shard-1", "shard-1", 9_999), Ok(()));
    assert_eq!(ledger.total_supply(), initial_supply);

    // Batch of cross-shard transfers conserves total_supply identically.
    let batch = vec![
        ShardTransfer {
            from: "shard-1".to_string(),
            to: "shard-0".to_string(),
            amount: 1_500,
        },
        ShardTransfer {
            from: "shard-3".to_string(),
            to: "shard-2".to_string(),
            amount: 12_345,
        },
        ShardTransfer {
            from: "shard-2".to_string(),
            to: "shard-0".to_string(),
            amount: 2_345,
        },
        ShardTransfer {
            from: "shard-0".to_string(),
            to: "shard-3".to_string(),
            amount: -1_000,
        },
    ];
    assert_eq!(ledger.apply_transfers(&batch), Ok(()));
    assert_eq!(ledger.total_supply(), initial_supply);

    // Error paths (unknown shard, overdraft on nonneg, overflow) preserve total_supply.
    assert_eq!(
        ledger.transfer_shard("shard-0", "shard-missing", 10),
        Err(LedgerError::UnknownShard("shard-missing".to_string()))
    );
    assert_eq!(ledger.total_supply(), initial_supply);

    assert_eq!(
        ledger.transfer_shard_nonneg("shard-2", "shard-1", -1),
        Err(LedgerError::NegativeTransferAmount(-1))
    );
    assert_eq!(
        ledger.transfer_shard_nonneg("shard-2", "shard-1", 999_999),
        Err(LedgerError::InsufficientShardBalance {
            shard: "shard-2".to_string(),
            requested: 999_999,
            available: 10_000,
        })
    );
    assert_eq!(ledger.total_supply(), initial_supply);

    // Overflow guard on extreme i64 balances preserves conservation.
    let mut extreme = ShardedLedger::from_shards([("hi", i64::MAX), ("lo", 5)]);
    let extreme_supply = extreme.total_supply();
    assert_eq!(
        extreme.transfer_shard("lo", "hi", 1),
        Err(LedgerError::ArithmeticOverflow)
    );
    assert_eq!(extreme.total_supply(), extreme_supply);
}
