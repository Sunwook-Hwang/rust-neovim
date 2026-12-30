//! The worker threads that all background work of the editor shares, and the data-parallel map.
//!
//! A worker gets data that it owns and touches no state of the editor. Its result goes to the closure `done`, which
//! runs in the worker: it stores the result, or it hands it to the main loop and wakes that (`base` knows no loop).
//! The main thread then compares the version of the buffer with that of the snapshot, because an edit may have come
//! between.
//!
//! A job runs to its end in one thread, and with one CPU there is one worker for both lanes. A long job for
//! `Lane::Background` therefore does a piece and submits the rest as the next job.
#![forbid(unsafe_code)]

use std::{
    collections::VecDeque,
    num::NonZero,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// More threads than this do not make a search faster (`parallel_search` had the same limit).
const MAX_THREADS: usize = 8;

/// As much as the main thread has: the work of `map` can recurse as deep as in place. Only what is used of it
/// takes memory.
const MAP_STACK_BYTES: usize = 8 << 20;

/// How long `map` works in place before it starts threads: several times what their start costs.
const THREADS_PAY_AFTER: Duration = Duration::from_micros(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    /// The user waits for the result, such as the parse of the buffer on the screen. Runs before everything that
    /// waits in `Background`, and one worker is kept free for it where there is more than one CPU.
    Interactive,
    /// Work ahead of its use, such as an index.
    Background,
}

/// Cancels the jobs that were submitted with it or with a clone of it.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

struct Job {
    lane: Lane,
    cancel: CancelToken,
    run: Box<dyn FnOnce() + Send>,
}

#[derive(Default)]
struct State {
    interactive: VecDeque<Job>,
    background: VecDeque<Job>,
    /// The jobs that run now.
    running: Vec<(Lane, CancelToken)>,
    workers: usize,
    /// The workers that wait for a job.
    idle: usize,
    is_shut_down: bool,
}

pub struct WorkerPool {
    cpus: usize,
    max_workers: usize,
    state: Mutex<State>,
    job_came: Condvar,
    worker_ended: Condvar,
}

/// Why `WorkerPool::map` has no results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    /// `keep_going` said no.
    Stopped,
    /// The work for an item panicked.
    Panicked,
}

static POOL: OnceLock<WorkerPool> = OnceLock::new();

/// The pool of the editor. Its threads start with the jobs that need them.
pub fn pool() -> &'static WorkerPool {
    POOL.get_or_init(|| WorkerPool::new(threads_wanted()))
}

/// As many as there are CPUs. Tests and measurements set less, or more, as for `parallel_search`.
fn threads_wanted() -> usize {
    std::env::var("RVIM_SEARCH_THREADS")
        .ok()
        .and_then(|number| number.parse().ok())
        .filter(|&number| number > 0)
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, NonZero::get))
}

/// Before the process exits: cancels all jobs, and waits up to `limit` for those that run, so that none is inside a
/// library while that is taken down. Tells whether all workers ended.
pub fn shut_down(limit: Duration) -> bool {
    POOL.get().is_none_or(|pool| pool.shut_down(limit))
}

/// The calling thread is the one whose answers the user waits for: it goes before other programs that fill the CPUs,
/// such as a build or an agent. Processes that it starts run as always.
pub fn run_before_other_programs() {
    #[cfg(target_os = "macos")]
    {
        const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
        crate::libc_ext::pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

/// From now on the main thread goes before the calling one where both want the same CPU, so that no key waits for
/// work in the background.
///
/// It is a small step, because other programs go before this thread too: with `QOS_CLASS_UTILITY` a parse of
/// 0.6 s took 10 s beside a compiler.
pub fn run_below_main_thread() {
    #[cfg(target_os = "macos")]
    {
        const QOS_CLASS_DEFAULT: u32 = 0x15;
        crate::libc_ext::pthread_set_qos_class_self_np(QOS_CLASS_DEFAULT, -2);
    }
    // Each thread has its own nice value there.
    #[cfg(target_os = "linux")]
    {
        use crate::uv_native::os::{os_getpriority, uv_os_setpriority};
        if let Ok(nice) = os_getpriority(0) {
            uv_os_setpriority(0, (nice + 2).min(19));
        }
    }
}

impl WorkerPool {
    fn new(cpus: usize) -> Self {
        let cpus = cpus.min(MAX_THREADS);
        // The main thread has a CPU too. Two CPUs still get two workers, for the free one of `Lane::Interactive`.
        let max_workers = if cpus <= 1 { 1 } else { (cpus - 1).max(2) };
        Self {
            cpus,
            max_workers,
            state: Mutex::default(),
            job_came: Condvar::new(),
            worker_ended: Condvar::new(),
        }
    }

    /// Runs `work` in a worker and then `done` with its result, or with the payload of its panic.
    ///
    /// Neither runs when `cancel` is cancelled before `work` starts, and `done` does not when that happens during
    /// `work`, which looks at the token it gets now and then. The pool cancels all tokens at the exit.
    ///
    /// Where the system gives no thread at all, both run here: hold no lock that `done` takes.
    pub fn submit<T: 'static>(
        &'static self,
        lane: Lane,
        cancel: &CancelToken,
        work: impl FnOnce(&CancelToken) -> T + Send + 'static,
        done: impl FnOnce(thread::Result<T>) + Send + 'static,
    ) {
        let token = cancel.clone();
        let run = Box::new(move || {
            let result = catch_unwind(AssertUnwindSafe(|| work(&token)));
            if !token.is_cancelled() {
                done(result);
            }
        });
        let job = Job {
            lane,
            cancel: cancel.clone(),
            run,
        };

        let mut state = self.state();
        if state.is_shut_down {
            return;
        }
        // A cancelled job would keep its snapshot until a worker gets to it.
        let cancelled = state.take_cancelled();
        state.queue(lane).push_back(job);
        let has_worker = self.wake_or_start_worker(&mut state);
        drop(state);
        drop(cancelled);
        if !has_worker {
            drop(self.run_waiting_jobs(self.state()));
        }
    }

    /// Calls `work` for each item, in several threads if there is more than one CPU and enough to do, and returns
    /// the results in the order of the items. This thread works too, and it alone calls `keep_going`, before each of
    /// its items: a no ends the whole map.
    ///
    /// The items are begun in their order. Each should take well below a millisecond, and has all it needs with it:
    /// `work` runs in other threads, with their own `thread_local!`s.
    pub fn map<I: Sync, R: Send>(
        &self,
        items: &[I],
        mut keep_going: impl FnMut() -> bool,
        work: impl Fn(&I) -> R + Sync,
    ) -> Result<Vec<R>, Unfinished> {
        let next = AtomicUsize::new(0);
        let is_stopped = AtomicBool::new(false);
        let has_panicked = AtomicBool::new(false);
        let work_off = |keep_going: &mut dyn FnMut() -> bool, until: Option<Instant>| {
            let mut results = Vec::new();
            while !is_stopped.load(Ordering::Relaxed) {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(index) else {
                    break;
                };
                if !keep_going() {
                    is_stopped.store(true, Ordering::Relaxed);
                    break;
                }
                match catch_unwind(AssertUnwindSafe(|| work(item))) {
                    Ok(result) => results.push((index, result)),
                    Err(_) => {
                        has_panicked.store(true, Ordering::Relaxed);
                        is_stopped.store(true, Ordering::Relaxed);
                    }
                }
                if until.is_some_and(|until| Instant::now() >= until) {
                    break;
                }
            }
            results
        };

        let threads_from = (self.cpus > 1).then(|| Instant::now() + THREADS_PAY_AFTER);
        let mut results = work_off(&mut keep_going, threads_from);
        let left = items.len().saturating_sub(next.load(Ordering::Relaxed));
        if left > 0 && !is_stopped.load(Ordering::Relaxed) {
            thread::scope(|scope| {
                let helpers: Vec<_> = (1..self.cpus.min(left))
                    // Without a thread the others do its share.
                    .map_while(|_| {
                        thread::Builder::new()
                            .name("rvim-map".into())
                            .stack_size(MAP_STACK_BYTES)
                            .spawn_scoped(scope, || work_off(&mut || true, None))
                            .ok()
                    })
                    .collect();
                results.extend(work_off(&mut keep_going, None));
                for helper in helpers {
                    match helper.join() {
                        Ok(more) => results.extend(more),
                        Err(_) => has_panicked.store(true, Ordering::Relaxed),
                    }
                }
            });
        }
        if has_panicked.into_inner() {
            return Err(Unfinished::Panicked);
        }
        if is_stopped.into_inner() {
            return Err(Unfinished::Stopped);
        }
        results.sort_unstable_by_key(|&(index, _)| index);
        Ok(results.into_iter().map(|(_, result)| result).collect())
    }

    /// How many threads `map` uses at most, with the one that calls it.
    pub fn map_threads(&self) -> usize {
        self.cpus
    }

    fn shut_down(&self, limit: Duration) -> bool {
        let mut state = self.state();
        state.is_shut_down = true;
        let waiting = [
            std::mem::take(&mut state.interactive),
            std::mem::take(&mut state.background),
        ];
        for (_, cancel) in &state.running {
            cancel.cancel();
        }
        self.job_came.notify_all();
        let (state, _) = self
            .worker_ended
            .wait_timeout_while(state, limit, |state| state.workers > 0)
            .unwrap_or_else(PoisonError::into_inner);
        let is_ended = state.workers == 0;
        drop(state);
        drop(waiting);
        is_ended
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `Lane::Background` leaves one worker to `Lane::Interactive`, if there are two.
    fn free_for_background(&self, state: &State) -> usize {
        let running = state.running.iter();
        let background = running
            .filter(|(lane, _)| *lane == Lane::Background)
            .count();
        self.max_workers
            .saturating_sub(1)
            .max(1)
            .saturating_sub(background)
    }

    /// Sees to a worker for the job that was queued last. `false`: there is none, and none could be started.
    fn wake_or_start_worker(&'static self, state: &mut State) -> bool {
        let background = state.background.len().min(self.free_for_background(state));
        // A woken worker counts as idle until it has taken its job.
        if state.interactive.len() + background > state.idle
            && state.workers < self.max_workers
            && thread::Builder::new()
                .name("rvim-worker".into())
                .spawn(|| self.work())
                .is_ok()
        {
            state.workers += 1;
        }
        self.job_came.notify_one();
        state.workers > 0
    }

    /// The life of a worker.
    fn work(&self) {
        run_below_main_thread();
        let mut state = self.state();
        while !state.is_shut_down {
            state = self.run_waiting_jobs(state);
            if !state.is_shut_down {
                state.idle += 1;
                state = self
                    .job_came
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
                state.idle -= 1;
            }
        }
        state.workers -= 1;
        self.worker_ended.notify_all();
    }

    /// Runs jobs until none waits that may run now.
    fn run_waiting_jobs<'a>(&'a self, mut state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        while let Some(job) = self.next_job(&mut state) {
            let Job { lane, cancel, run } = job;
            state.running.push((lane, cancel.clone()));
            drop(state);
            // `submit` catches a panic of `work`. This one is of `done`, or of the drop of what a closure owns.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                if cancel.is_cancelled() {
                    drop(run);
                } else {
                    run();
                }
            }));
            state = self.state();
            let ended = state
                .running
                .iter()
                .position(|(other, token)| *other == lane && Arc::ptr_eq(&token.0, &cancel.0));
            if let Some(ended) = ended {
                state.running.swap_remove(ended);
            }
        }
        state
    }

    fn next_job(&self, state: &mut State) -> Option<Job> {
        if let Some(job) = state.interactive.pop_front() {
            return Some(job);
        }
        if self.free_for_background(state) == 0 {
            return None;
        }
        state.background.pop_front()
    }
}

impl State {
    fn queue(&mut self, lane: Lane) -> &mut VecDeque<Job> {
        match lane {
            Lane::Interactive => &mut self.interactive,
            Lane::Background => &mut self.background,
        }
    }

    fn take_cancelled(&mut self) -> Vec<Job> {
        let mut cancelled = Vec::new();
        for queue in [&mut self.interactive, &mut self.background] {
            if queue.iter().any(|job| job.cancel.is_cancelled()) {
                let (dead, live): (Vec<_>, _) = std::mem::take(queue)
                    .into_iter()
                    .partition(|job| job.cancel.is_cancelled());
                cancelled.extend(dead);
                *queue = live.into();
            }
        }
        cancelled
    }
}

#[cfg(test)]
#[path = "worker_pool_tests.rs"]
mod tests;
