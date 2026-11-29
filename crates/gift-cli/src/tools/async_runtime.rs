// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! Deterministic `tokio` async runtime bridge for `giftc` CLI and host tasks.
//!
//! Constructs bounded `tokio::runtime::Runtime` instances via
//! `tokio::runtime::Builder` without implicit global state or panics.

use std::future::Future;
use std::time::Duration;
use tokio::runtime::{Builder, Runtime};

const ERR_CLI_ASYNC_INIT: &str = "E-CLI-ASYNC-INIT";
const ERR_CLI_ASYNC_JOIN: &str = "E-CLI-ASYNC-JOIN";
const ERR_CLI_ASYNC_TIMEOUT: &str = "E-CLI-ASYNC-TIMEOUT";

/// Owned `tokio::runtime::Runtime` wrapper for deterministic CLI async tasks.
#[derive(Debug)]
pub struct GiftAsyncBridge {
    runtime: Runtime,
}

impl GiftAsyncBridge {
    /// Builds a `tokio` runtime: single-threaded when `worker_threads <= 1`,
    /// or bounded multi-threaded otherwise.
    pub fn with_workers(worker_threads: usize) -> Result<Self, String> {
        let runtime = if worker_threads <= 1 {
            Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| {
                    format!("{ERR_CLI_ASYNC_INIT}: failed to build current-thread runtime: {err}")
                })?
        } else {
            Builder::new_multi_thread()
                .worker_threads(worker_threads)
                .thread_name("giftc-async")
                .enable_all()
                .build()
                .map_err(|err| {
                    format!("{ERR_CLI_ASYNC_INIT}: failed to build multi-thread runtime: {err}")
                })?
        };
        Ok(Self { runtime })
    }

    /// Builds a deterministic single-threaded `tokio` runtime with time and I/O drivers enabled.
    pub fn new_current_thread() -> Result<Self, String> {
        Self::with_workers(1)
    }

    /// Drives an async future to completion subject to a bounded wall-clock timeout.
    pub fn block_on_timeout<F: Future>(
        &self,
        limit: Duration,
        fut: F,
    ) -> Result<F::Output, String> {
        self.runtime.block_on(async move {
            tokio::time::timeout(limit, fut).await.map_err(|_| {
                format!(
                    "{ERR_CLI_ASYNC_TIMEOUT}: async task exceeded {}ms",
                    limit.as_millis()
                )
            })
        })
    }

    /// Executes a deterministic batch of tasks on `tokio::spawn` and collects results in input order.
    pub fn run_indexed_batch<T, R, F>(&self, items: Vec<T>, op: F) -> Result<Vec<R>, String>
    where
        T: Send + 'static,
        R: Send + 'static,
        F: Fn(T) -> R + Send + Sync + Clone + 'static,
    {
        self.runtime.block_on(async move {
            let mut handles = Vec::with_capacity(items.len());
            for item in items {
                let task_op = op.clone();
                handles.push(tokio::spawn(async move { task_op(item) }));
            }
            let mut results = Vec::with_capacity(handles.len());
            for handle in handles {
                let value = handle
                    .await
                    .map_err(|err| format!("{ERR_CLI_ASYNC_JOIN}: task join failed: {err}"))?;
                results.push(value);
            }
            Ok(results)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_thread_bridge_executes_async_and_batch_tasks() {
        let bridge = GiftAsyncBridge::new_current_thread().expect("build current-thread bridge");

        let doubled = bridge
            .run_indexed_batch(vec![1_u32, 2, 3, 4], |x| x * 2)
            .expect("indexed batch");
        assert_eq!(doubled, vec![2, 4, 6, 8]);
    }

    #[test]
    fn bounded_multi_thread_bridge_handles_timeout() {
        let bridge = GiftAsyncBridge::with_workers(2).expect("build multi-thread bridge");

        let ok = bridge
            .block_on_timeout(Duration::from_millis(200), async { "ready" })
            .expect("completes within timeout");
        assert_eq!(ok, "ready");

        let timed_out = bridge.block_on_timeout(Duration::from_millis(10), async {
            tokio::time::sleep(Duration::from_millis(120)).await;
            7_u8
        });
        assert!(timed_out.is_err());
        let msg = timed_out.err().unwrap_or_default();
        assert!(msg.contains(ERR_CLI_ASYNC_TIMEOUT));
    }
}
