//! The memory budget of the process (P09 §5.7, decision 0004): one [`MemoryPool`] shared by every
//! run of the process admits seeds while their estimates fit.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use sysinfo::{MemoryRefreshKind, System};

use crate::generate::Cancel;

/// The smallest budget: 3 GiB.
const MIN_BUDGET: u64 = 3 * 1024 * 1024 * 1024;

/// How often a waiting seed looks at its cancel flag.
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
struct State {
    budget: u64,
    running: usize,
    bytes: u64,
}

/// The seeds running in the process and the bytes they are expected to need.
#[derive(Debug)]
pub struct MemoryPool {
    slots: usize,
    state: Mutex<State>,
    freed: Condvar,
}

/// A running seed's place in the pool; dropping it frees the place and its bytes.
#[derive(Debug)]
pub struct Lease {
    pool: Arc<MemoryPool>,
    bytes: u64,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.pool.lock();
        state.running = state.running.saturating_sub(1);
        state.bytes = state.bytes.saturating_sub(self.bytes);
        drop(state);
        self.pool.freed.notify_all();
    }
}

impl MemoryPool {
    /// A pool with `budget` bytes and at most `slots` seeds running at once (at least one).
    #[must_use]
    pub fn new(budget: u64, slots: usize) -> MemoryPool {
        MemoryPool {
            slots: slots.max(1),
            state: Mutex::new(State {
                budget,
                running: 0,
                bytes: 0,
            }),
            freed: Condvar::new(),
        }
    }

    /// The pool of this process: `available_parallelism` slots, its budget read from the system
    /// on first use and again by [`MemoryPool::refresh`] at the start of every run.
    #[must_use]
    pub fn global() -> Arc<MemoryPool> {
        static POOL: OnceLock<Arc<MemoryPool>> = OnceLock::new();
        Arc::clone(POOL.get_or_init(|| {
            let slots = std::thread::available_parallelism().map_or(1, usize::from);
            Arc::new(MemoryPool::new(system_budget(), slots))
        }))
    }

    /// Sets the budget from the memory available now.
    pub fn refresh(&self) {
        self.lock().budget = system_budget();
    }

    /// The budget in bytes.
    #[must_use]
    pub fn budget(&self) -> u64 {
        self.lock().budget
    }

    /// Waits until a seed of `bytes` may run: nothing runs, or a slot is free and the running
    /// seeds' bytes plus `bytes` fit the budget. `None` when `cancel` is set while waiting.
    #[must_use]
    pub fn acquire(self: &Arc<Self>, bytes: u64, cancel: &Cancel) -> Option<Lease> {
        let mut state = self.lock();
        loop {
            if cancel.is_cancelled() {
                return None;
            }
            let fits =
                state.running < self.slots && state.bytes.saturating_add(bytes) <= state.budget;
            if state.running == 0 || fits {
                state.running += 1;
                state.bytes = state.bytes.saturating_add(bytes);
                return Some(Lease {
                    pool: Arc::clone(self),
                    bytes,
                });
            }
            state = self
                .freed
                .wait_timeout(state, CANCEL_POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `max(3 GiB, half of the memory available now)`.
fn system_budget() -> u64 {
    let available = match System::new() {
        Ok(mut system) => {
            system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
            system.available_memory()
        }
        Err(error) => {
            tracing::warn!(%error, "cannot read the available memory");
            0
        }
    };
    MIN_BUDGET.max(available / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_are_admitted_while_they_fit() {
        let pool = Arc::new(MemoryPool::new(10, 8));
        let cancel = Cancel::new();
        let first = pool.acquire(4, &cancel);
        let second = pool.acquire(4, &cancel);
        assert!(first.is_some() && second.is_some());
        let waiting = Cancel::new();
        waiting.cancel();
        assert!(pool.acquire(4, &waiting).is_none());
        drop(first);
        assert!(pool.acquire(4, &cancel).is_some());
    }

    #[test]
    fn one_seed_always_runs_and_slots_cap_the_rest() {
        let pool = Arc::new(MemoryPool::new(10, 1));
        let cancel = Cancel::new();
        let big = pool.acquire(11, &cancel);
        assert!(big.is_some());
        let stopped = Cancel::new();
        stopped.cancel();
        assert!(pool.acquire(0, &stopped).is_none());
        drop(big);
        assert!(pool.acquire(0, &cancel).is_some());
    }

    #[test]
    fn the_system_budget_is_at_least_three_gib() {
        assert!(system_budget() >= MIN_BUDGET);
        let pool = MemoryPool::global();
        pool.refresh();
        assert!(pool.budget() >= MIN_BUDGET);
    }
}
