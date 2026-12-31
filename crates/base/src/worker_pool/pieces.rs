//! Work in numbered pieces that the workers do in their order, ahead of the one thread that asks for the
//! results.
//!
//! That thread never waits. What nobody has begun it takes away from the workers and does as it likes
//! ([`Pieces::take`]). While a worker is at the piece it wants, it does another one ([`Pieces::help`]) or goes
//! on without the result. So however little the workers get of the CPUs, it is as fast as alone.
use super::{CancelToken, Lane, WorkerPool};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
};

/// The pieces of one piece of work. Dropping it ends the work: a worker finishes the piece it is at.
pub struct Pieces<R> {
    shared: Arc<Shared<R>>,
    pool: &'static WorkerPool,
    cancel: CancelToken,
}

struct Shared<R> {
    work: Box<dyn Fn(usize) -> R + Send + Sync>,
    results: Box<[OnceLock<R>]>,
    /// The first piece that nobody has begun or taken.
    next: AtomicUsize,
    is_resting: AtomicBool,
    has_panicked: AtomicBool,
}

impl<R> Shared<R> {
    /// Does the first piece that nobody has begun. `false` when there is none, or the work panicked:
    /// then nobody begins another one.
    fn do_next(&self) -> bool {
        let index = self.next.fetch_add(1, Ordering::Relaxed);
        let Some(place) = self.results.get(index) else {
            return false;
        };
        let result = catch_unwind(AssertUnwindSafe(|| (self.work)(index)));
        match result {
            Ok(result) => place.set(result).is_ok(),
            Err(_) => {
                self.has_panicked.store(true, Ordering::Relaxed);
                self.next.fetch_max(self.results.len(), Ordering::Relaxed);
                false
            }
        }
    }
}

impl<R: Send + Sync + 'static> Pieces<R> {
    /// Has the workers of `pool` begin with `count` pieces, of which `work` does the one with the number it
    /// gets.
    pub fn new(
        pool: &'static WorkerPool,
        count: usize,
        work: impl Fn(usize) -> R + Send + Sync + 'static,
    ) -> Self {
        let pieces = Self {
            shared: Arc::new(Shared {
                work: Box::new(work),
                results: (0..count).map(|_| OnceLock::new()).collect(),
                next: AtomicUsize::new(0),
                is_resting: AtomicBool::new(false),
                has_panicked: AtomicBool::new(false),
            }),
            pool,
            cancel: CancelToken::new(),
        };
        pieces.start();
        pieces
    }

    /// The result of piece `index`, if it is there.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&R> {
        self.shared.results.get(index)?.get()
    }

    /// The caller does without the results of the pieces up to `index`. Whether nobody has begun that one:
    /// then nobody will.
    pub fn take(&self, index: usize) -> bool {
        self.shared.next.fetch_max(index + 1, Ordering::Relaxed) <= index
    }

    /// Does the next piece that nobody has begun in this thread. `false` when there is none.
    pub fn help(&self) -> bool {
        self.shared.do_next()
    }

    /// Whether the work panicked in some piece: that one and those that were not begun never have a result.
    pub fn has_panicked(&self) -> bool {
        self.shared.has_panicked.load(Ordering::Relaxed)
    }

    /// The workers begin no more pieces until [`Self::go_on`].
    pub fn rest(&self) {
        self.shared.is_resting.store(true, Ordering::Relaxed);
    }

    pub fn go_on(&self) {
        if self.shared.is_resting.swap(false, Ordering::Relaxed) {
            self.start();
        }
    }

    fn start(&self) {
        let helpers = self.pool.cpus - 1;
        let caller = thread::current().id();
        start_workers(self.pool, &self.shared, &self.cancel, (caller, helpers));
    }
}

impl<R> Drop for Pieces<R> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Wakes one worker, and that one the next, `count` in all: a thread costs who starts it more than some
/// pieces may take. Without any thread from the system the job comes to `caller`, who does not wait for it.
fn start_workers<R: Send + Sync + 'static>(
    pool: &'static WorkerPool,
    shared: &Arc<Shared<R>>,
    cancel: &CancelToken,
    (caller, count): (ThreadId, usize),
) {
    if count == 0 || shared.next.load(Ordering::Relaxed) >= shared.results.len() {
        return;
    }
    let shared = Arc::clone(shared);
    let work = move |cancel: &CancelToken| {
        if thread::current().id() == caller {
            return;
        }
        start_workers(pool, &shared, cancel, (caller, count - 1));
        while !cancel.is_cancelled() && !shared.is_resting.load(Ordering::Relaxed) {
            if !shared.do_next() {
                break;
            }
        }
    };
    pool.submit(Lane::Interactive, cancel, work, drop);
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
mod tests;
