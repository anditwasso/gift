// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `std_host_bridge` (part 2).

use super::tests_p1::TempSandbox;
use super::*;

#[test]
fn transactional_outbox_commit_and_atomic_rollback() {
    let sandbox = TempSandbox::new("tx_outbox");
    let mut bridge =
        StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());

    // 1. Atomic commit updates both KV store and outbox.
    let entry = bridge
        .dist_tx_with_outbox("order:1001", b"paid:4200".to_vec(), "orders.paid")
        .expect("commit tx with outbox");
    assert_eq!(entry.seq, 1);
    assert_eq!(entry.topic, "orders.paid");
    assert_eq!(entry.key, "order:1001");
    assert_eq!(entry.payload, b"paid:4200");
    assert!(!entry.dispatched);
    assert_eq!(
        bridge.tx_store().get_committed("order:1001"),
        Some(b"paid:4200".as_slice())
    );
    assert_eq!(bridge.tx_store().outbox_entries().len(), 1);
    assert_eq!(bridge.tx_store().commit_count(), 1);
    assert_eq!(bridge.tx_store().rollback_count(), 0);

    // 2. Mid-transaction failure rolls back BOTH state and outbox atomically.
    let failed = bridge.dist_tx_with_outbox_guarded(
        "order:1001",
        b"corrupted".to_vec(),
        "orders.corrupted",
        |_k, _v| Err(String::from("invariant check failed")),
    );
    assert!(matches!(failed, Err(BridgeError::TxAborted(_))));
    assert!(!bridge.tx_store().is_in_tx());
    assert_eq!(
        bridge.tx_store().get_committed("order:1001"),
        Some(b"paid:4200".as_slice())
    );
    assert_eq!(bridge.tx_store().outbox_entries().len(), 1);
    assert_eq!(bridge.tx_store().commit_count(), 1);
    assert_eq!(bridge.tx_store().rollback_count(), 1);

    // 3. Explicit manual begin/put/stage_outbox/rollback leaves state untouched.
    bridge.tx_store_mut().begin().expect("begin manual tx");
    bridge
        .tx_store_mut()
        .put("order:1002", b"pending".to_vec())
        .expect("stage put");
    bridge
        .tx_store_mut()
        .stage_outbox("orders.pending", "order:1002", b"pending".to_vec())
        .expect("stage outbox");
    assert_eq!(
        bridge.tx_store().get("order:1002"),
        Some(b"pending".as_slice())
    );
    assert_eq!(bridge.tx_store().get_committed("order:1002"), None);
    bridge
        .tx_store_mut()
        .rollback()
        .expect("rollback manual tx");
    assert_eq!(bridge.tx_store().get("order:1002"), None);
    assert_eq!(bridge.tx_store().outbox_entries().len(), 1);
    assert_eq!(bridge.tx_store().rollback_count(), 2);
}

#[test]
fn rate_limiter_deterministic_enforcement_and_refill() {
    let sandbox = TempSandbox::new("ratelimit");
    let mut bridge =
        StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());

    let window_ns = 1_000_000_000u64; // 1 second
    let limit = 3u64;

    // Burst of 3 requests at t = 0 succeeds; 4th is denied.
    assert!(bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
    assert!(bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
    assert!(bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
    assert!(!bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));

    // Another tenant has an independent bucket.
    assert!(bridge.dist_ratelimit_allow("tenant-beta", 0, limit, window_ns));

    // Before 1/3 second elapses, tenant-alpha is still denied with exact retry_after_ns.
    let too_soon = bridge
        .dist_ratelimit_check("tenant-alpha", 200_000_000, limit, window_ns)
        .expect("ratelimit check");
    assert!(!too_soon.allowed);
    assert!(too_soon.retry_after_ns > 0);

    // After >= 1/3 second (333_333_334 ns), 1 token has refilled.
    assert!(bridge.dist_ratelimit_allow("tenant-alpha", 340_000_000, limit, window_ns));
    assert!(!bridge.dist_ratelimit_allow("tenant-alpha", 340_000_000, limit, window_ns));

    // Fail-closed bridge denies rate-limit calls.
    let mut denied_bridge = StdHostBridge::new(sandbox.path());
    assert!(!denied_bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
}

#[test]
fn bounded_cache_lru_observe_cardinality_and_async_scheduler() {
    let sandbox = TempSandbox::new("cache_observe_sched");
    let mut bridge = StdHostBridge::new(sandbox.path())
        .with_capabilities(OsCapabilities::allow_all())
        .with_cache_limits(2, 64)
        .with_observe_max_series(6);

    // Bounded LRU cache eviction order: insert a, b; touch a; insert c -> b evicted.
    bridge
        .dist_cache_put("k1", b"val-1".to_vec())
        .expect("put k1");
    bridge
        .dist_cache_put("k2", b"val-2".to_vec())
        .expect("put k2");
    assert_eq!(
        bridge.dist_cache_get("k1").expect("get k1"),
        Some(b"val-1".to_vec())
    );
    bridge
        .dist_cache_put("k3", b"val-3".to_vec())
        .expect("put k3");
    assert_eq!(bridge.dist_cache_get("k2").expect("get k2"), None);
    assert_eq!(
        bridge.dist_cache_get("k1").expect("get k1 again"),
        Some(b"val-1".to_vec())
    );
    assert_eq!(bridge.cache().evictions(), 1);

    // Structured scheduler integration via std.sys.async_io.
    let outcome = bridge
        .sys_async_io_run_task(
            "bridge-io-nursery",
            NurseryPolicy::FailFast,
            Some(10_000),
            TaskSpec::new("worker-1").with_fuel(50),
            |ctx| {
                if ctx.step_index == 0 {
                    StepResult::Yield {
                        fuel_used: 5,
                        elapsed_ns: 100,
                    }
                } else {
                    StepResult::Complete {
                        outcome: TaskOutcome::Ok(42),
                        fuel_used: 5,
                        elapsed_ns: 100,
                    }
                }
            },
        )
        .expect("run async_io task");
    assert_eq!(outcome, TaskOutcome::Ok(42));

    // Bounded-cardinality metrics reject series beyond max_series.
    let mut obs = ObserveMetrics::new(2);
    assert_eq!(obs.inc_counter("m1", 1).expect("m1"), 1);
    obs.set_gauge("m2", -7).expect("m2");
    assert!(matches!(
        obs.record_sample("m3", 99),
        Err(BridgeError::CardinalityLimitExceeded { limit: 2 })
    ));
    assert_eq!(obs.dropped_series(), 1);
}
