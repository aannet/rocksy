//! One mutating file operation at a time, for the whole app ("Where
//! operations apply" in `docs/specs/tree-operations.md`), and the wait of the
//! shutdown for the one that is running.

use crate::error::{ApiError, ErrorCode, Result};
use std::sync::{Condvar, Mutex, MutexGuard};

#[derive(Debug, Default)]
struct State {
    running: bool,
    closed: bool,
}

/// The lock every mutating command holds while it runs. It never queues: a
/// second operation is refused.
#[derive(Debug, Default)]
pub struct OperationLock {
    state: Mutex<State>,
    idle: Condvar,
}

/// Held while an operation runs; released on drop, also when it panics.
#[derive(Debug)]
#[must_use = "the operation is over as soon as this is dropped"]
pub struct Operation<'a> {
    lock: &'a OperationLock,
}

impl OperationLock {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts an operation.
    ///
    /// Errors: `conflict` (`busy`: another one is running, or the app is
    /// closing).
    pub fn begin(&self) -> Result<Operation<'_>> {
        let mut state = self.state();
        if state.running || state.closed {
            let why = if state.closed { "the application is closing" } else { "another file operation is running" };
            return Err(ApiError::conflict(why).with_code(ErrorCode::Busy));
        }
        state.running = true;
        Ok(Operation { lock: self })
    }

    /// For the shutdown: refuses every later operation, then waits for the
    /// running one to end, however long it takes. Every caller waits, so a
    /// second way of closing cannot overtake the first.
    pub fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        while state.running {
            state = self.idle.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for Operation<'_> {
    fn drop(&mut self) {
        self.lock.state().running = false;
        self.lock.idle.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn busy(result: Result<Operation<'_>>) {
        let err = result.expect_err("busy expected");
        assert_eq!(err.code, Some(ErrorCode::Busy));
        assert_eq!(err.kind, crate::error::ErrorKind::Conflict);
    }

    #[test]
    fn a_second_operation_is_refused_until_the_first_ends() {
        let lock = OperationLock::new();
        let first = lock.begin().unwrap();
        busy(lock.begin());
        std::thread::scope(|s| {
            s.spawn(|| busy(lock.begin()));
        });
        drop(first);
        drop(lock.begin().unwrap());
    }

    #[test]
    fn a_panic_releases_the_lock() {
        let lock = OperationLock::new();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _operation = lock.begin().unwrap();
            panic!("inside an operation");
        }));
        assert!(outcome.is_err());
        drop(lock.begin().unwrap());
        lock.close();
    }

    #[test]
    fn close_waits_for_the_running_operation_and_refuses_the_next_ones() {
        let lock = OperationLock::new();
        let closed = AtomicUsize::new(0);
        let operation = lock.begin().unwrap();
        std::thread::scope(|s| {
            // Two ways of closing at once (`quit` and the close guard).
            for _ in 0..2 {
                s.spawn(|| {
                    lock.close();
                    closed.fetch_add(1, Ordering::SeqCst);
                });
            }
            std::thread::sleep(Duration::from_millis(150));
            assert_eq!(closed.load(Ordering::SeqCst), 0, "close returned during an operation");
            busy(lock.begin());
            drop(operation);
        });
        assert_eq!(closed.load(Ordering::SeqCst), 2);
        busy(lock.begin());
        lock.close();
    }
}
