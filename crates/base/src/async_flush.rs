//! Coalesced background disk flushes on the shared [`crate::worker_pool`].
//!
//! Used for undo files and typing/idle swap flushes so the main thread writes bytes to the page
//! cache and returns without waiting on `F_FULLFSYNC`. At most one flush runs at a time per
//! [`FlushKey`]; a newer request for the same key replaces any waiting flush and closes the
//! superseded descriptor immediately.
#![forbid(unsafe_code)]

use crate::worker_pool::{self, CancelToken, Lane, WorkerPool};
use std::{
    collections::HashMap,
    fs::File,
    sync::{
        Arc, Condvar, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

/// Identifies a file stream whose background flushes are serialized and coalesced.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FlushKey {
    /// A buffer's swap file, identified by its monotonic `MemFileId`.
    Swap(u64),
    /// An undo file path (raw path bytes).
    Undo(Vec<u8>),
}

/// A duplicated file handle paired with the callback that runs on the main loop if flushing fails.
pub struct FlushItem<F> {
    pub file: F,
    pub on_error: Box<dyn FnOnce() + Send>,
}

struct Entry<F> {
    in_flight_cancelled: bool,
    pending: Option<FlushItem<F>>,
}

/// Pure coalescing and in-flight tracking state machine, independent of threads and OS descriptors.
pub struct FlushState<F> {
    entries: HashMap<FlushKey, Entry<F>>,
    accepting: bool,
    closed: bool,
}

pub enum SubmitAction<F> {
    Start(FlushItem<F>),
    Coalesced { dropped: Option<FlushItem<F>> },
    Rejected(FlushItem<F>),
}

pub enum CompleteAction<F> {
    RunNext {
        report_error: bool,
        next: FlushItem<F>,
    },
    Finished {
        report_error: bool,
        dropped: Option<FlushItem<F>>,
        became_empty: bool,
    },
}

impl<F> Default for FlushState<F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F> FlushState<F> {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            accepting: true,
            closed: false,
        }
    }

    pub fn active_count(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn submit(&mut self, key: FlushKey, item: FlushItem<F>) -> SubmitAction<F> {
        if !self.accepting || self.closed {
            return SubmitAction::Rejected(item);
        }
        if let Some(entry) = self.entries.get_mut(&key) {
            let dropped = entry.pending.replace(item);
            SubmitAction::Coalesced { dropped }
        } else {
            self.entries.insert(
                key,
                Entry {
                    in_flight_cancelled: false,
                    pending: None,
                },
            );
            SubmitAction::Start(item)
        }
    }

    /// Cancels any waiting flush for `key` and suppresses error reporting from an in-flight flush.
    pub fn cancel(&mut self, key: &FlushKey) -> Option<FlushItem<F>> {
        let entry = self.entries.get_mut(key)?;
        entry.in_flight_cancelled = true;
        entry.pending.take()
    }

    /// Drops any waiting flush for `key` when a synchronous flush has already covered prior writes.
    pub fn clear_pending(&mut self, key: &FlushKey) -> Option<FlushItem<F>> {
        self.entries.get_mut(key)?.pending.take()
    }

    pub fn complete(&mut self, key: &FlushKey, succeeded: bool) -> CompleteAction<F> {
        let Some(entry) = self.entries.get_mut(key) else {
            return CompleteAction::Finished {
                report_error: false,
                dropped: None,
                became_empty: self.entries.is_empty(),
            };
        };
        let report_error = !succeeded && !entry.in_flight_cancelled;
        if !self.closed
            && let Some(next) = entry.pending.take()
        {
            entry.in_flight_cancelled = false;
            return CompleteAction::RunNext { report_error, next };
        }
        let dropped = self.entries.remove(key).and_then(|removed| removed.pending);
        CompleteAction::Finished {
            report_error,
            dropped,
            became_empty: self.entries.is_empty(),
        }
    }

    /// Cleans up an entry whose scheduled worker closure was dropped before running `complete`.
    pub fn abandon(&mut self, key: &FlushKey) -> (Option<FlushItem<F>>, bool) {
        let dropped = self.entries.remove(key).and_then(|removed| removed.pending);
        (dropped, self.entries.is_empty())
    }

    pub fn begin_drain(&mut self) {
        self.accepting = false;
    }

    pub fn finish_drain(&mut self) -> Vec<FlushItem<F>> {
        self.closed = true;
        self.entries
            .values_mut()
            .filter_map(|entry| entry.pending.take())
            .collect()
    }
}

type ReportScheduler = fn(Box<dyn FnOnce() + Send>);

static REPORT_SCHEDULER: OnceLock<ReportScheduler> = OnceLock::new();

/// Installs the main-loop deferred callback scheduler (called once during editor event init).
pub fn install_scheduler(scheduler: ReportScheduler) {
    let _ = REPORT_SCHEDULER.set(scheduler);
}

fn schedule_report(call: Box<dyn FnOnce() + Send>) {
    if let Some(scheduler) = REPORT_SCHEDULER.get() {
        scheduler(call);
    }
}

/// Coordinates background flushes for a given file/sync pair on a [`WorkerPool`].
pub struct FlushQueue<F: Send + 'static> {
    active: AtomicUsize,
    state: Mutex<FlushState<F>>,
    all_done: Condvar,
    report: ReportScheduler,
}

impl<F: Send + 'static> Default for FlushQueue<F> {
    fn default() -> Self {
        Self::new(schedule_report)
    }
}

impl<F: Send + 'static> FlushQueue<F> {
    pub fn new(report: ReportScheduler) -> Self {
        Self {
            active: AtomicUsize::new(0),
            state: Mutex::new(FlushState::new()),
            all_done: Condvar::new(),
            report,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FlushState<F>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Submits `file` to be flushed by `sync_fn` on `pool` (`Lane::Background`).
    /// Returns `false` if the queue is draining/closed so the caller can fall back synchronously.
    pub fn submit(
        self: &Arc<Self>,
        pool: &'static WorkerPool,
        key: FlushKey,
        file: F,
        sync_fn: fn(&F) -> bool,
        on_error: Box<dyn FnOnce() + Send>,
    ) -> bool {
        let item = FlushItem { file, on_error };
        let action = {
            let mut state = self.lock();
            let action = state.submit(key.clone(), item);
            if matches!(action, SubmitAction::Start(_)) {
                self.active.store(state.active_count(), Ordering::Release);
            }
            action
        };
        match action {
            SubmitAction::Start(item) => {
                self.dispatch(pool, key, item, sync_fn);
                true
            }
            SubmitAction::Coalesced { dropped } => {
                drop(dropped);
                true
            }
            SubmitAction::Rejected(item) => {
                drop(item);
                false
            }
        }
    }

    pub fn cancel(&self, key: &FlushKey) {
        if self.active.load(Ordering::Acquire) == 0 {
            return;
        }
        let dropped = self.lock().cancel(key);
        drop(dropped);
    }

    pub fn clear_pending(&self, key: &FlushKey) {
        if self.active.load(Ordering::Acquire) == 0 {
            return;
        }
        let dropped = self.lock().clear_pending(key);
        drop(dropped);
    }

    /// Stops accepting new submissions and waits up to `limit` for active flushes to finish.
    /// Returns `true` immediately with zero locking when no flush is active.
    pub fn drain(&self, limit: Duration) -> bool {
        if self.active.load(Ordering::Acquire) == 0 {
            return true;
        }
        let deadline = Instant::now() + limit;
        let mut state = self.lock();
        state.begin_drain();
        while !state.is_empty() {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (next, _) = self
                .all_done
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            state = next;
        }
        let drained = state.is_empty();
        let dropped = state.finish_drain();
        drop(state);
        drop(dropped);
        drained
    }

    fn dispatch(
        self: &Arc<Self>,
        pool: &'static WorkerPool,
        key: FlushKey,
        item: FlushItem<F>,
        sync_fn: fn(&F) -> bool,
    ) {
        struct Ticket<F: Send + 'static> {
            queue: Arc<FlushQueue<F>>,
            key: FlushKey,
            armed: bool,
        }
        impl<F: Send + 'static> Ticket<F> {
            fn disarm(&mut self) {
                self.armed = false;
            }
        }
        impl<F: Send + 'static> Drop for Ticket<F> {
            fn drop(&mut self) {
                if self.armed {
                    let (dropped, _) = {
                        let mut state = self.queue.lock();
                        let res = state.abandon(&self.key);
                        self.queue
                            .active
                            .store(state.active_count(), Ordering::Release);
                        if res.1 {
                            self.queue.all_done.notify_all();
                        }
                        res
                    };
                    drop(dropped);
                }
            }
        }

        let FlushItem { file, on_error } = item;
        let mut ticket = Ticket {
            queue: Arc::clone(self),
            key: key.clone(),
            armed: true,
        };
        let queue_for_done = Arc::clone(self);
        let token = CancelToken::new();

        pool.submit(
            Lane::Background,
            &token,
            move |_cancel| {
                let ok = sync_fn(&file);
                drop(file);
                ok
            },
            move |result| {
                ticket.disarm();
                let succeeded = matches!(result, Ok(true));
                let action = {
                    let mut state = queue_for_done.lock();
                    let action = state.complete(&key, succeeded);
                    queue_for_done
                        .active
                        .store(state.active_count(), Ordering::Release);
                    if let CompleteAction::Finished {
                        became_empty: true, ..
                    } = &action
                    {
                        queue_for_done.all_done.notify_all();
                    }
                    action
                };
                match action {
                    CompleteAction::RunNext { report_error, next } => {
                        if report_error {
                            (queue_for_done.report)(on_error);
                        } else {
                            drop(on_error);
                        }
                        queue_for_done.dispatch(pool, key, next, sync_fn);
                    }
                    CompleteAction::Finished {
                        report_error,
                        dropped,
                        ..
                    } => {
                        drop(dropped);
                        if report_error {
                            (queue_for_done.report)(on_error);
                        } else {
                            drop(on_error);
                        }
                    }
                }
            },
        );
    }
}

static QUEUE: OnceLock<Arc<FlushQueue<File>>> = OnceLock::new();

fn global_queue() -> &'static Arc<FlushQueue<File>> {
    QUEUE.get_or_init(|| Arc::new(FlushQueue::new(schedule_report)))
}

/// Submits a duplicated [`File`] to flush on `worker_pool` (`Lane::Background`).
/// Returns `false` if the global queue is draining/closed so the caller can flush synchronously.
pub fn submit(
    key: FlushKey,
    file: File,
    sync_fn: fn(&File) -> bool,
    on_error: Box<dyn FnOnce() + Send>,
) -> bool {
    global_queue().submit(worker_pool::pool(), key, file, sync_fn, on_error)
}

/// Cancels any waiting flush for `key` and suppresses stale errors from an in-flight flush.
pub fn cancel(key: &FlushKey) {
    if let Some(queue) = QUEUE.get() {
        queue.cancel(key);
    }
}

/// Clears any queued follow-up flush for `key` after a synchronous flush covered prior writes.
pub fn clear_pending(key: &FlushKey) {
    if let Some(queue) = QUEUE.get() {
        queue.clear_pending(key);
    }
}

/// Waits up to `limit` for queued and in-flight background flushes to complete before exit.
pub fn drain(limit: Duration) -> bool {
    QUEUE.get().is_none_or(|queue| queue.drain(limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Barrier,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    fn noop_error() -> Box<dyn FnOnce() + Send> {
        Box::new(|| {})
    }

    #[test]
    fn state_machine_coalesces_and_drops_superseded_handles() {
        let mut state = FlushState::<u32>::new();
        let key = FlushKey::Swap(7);

        assert!(matches!(
            state.submit(
                key.clone(),
                FlushItem {
                    file: 1,
                    on_error: noop_error(),
                }
            ),
            SubmitAction::Start(FlushItem { file: 1, .. })
        ));
        assert_eq!(state.active_count(), 1);

        // Second arrival while #1 is in flight queues as pending with nothing dropped.
        assert!(matches!(
            state.submit(
                key.clone(),
                FlushItem {
                    file: 2,
                    on_error: noop_error(),
                }
            ),
            SubmitAction::Coalesced { dropped: None }
        ));

        // Third arrival replaces #2 and hands #2 back to be dropped immediately.
        assert!(matches!(
            state.submit(
                key.clone(),
                FlushItem {
                    file: 3,
                    on_error: noop_error(),
                }
            ),
            SubmitAction::Coalesced {
                dropped: Some(FlushItem { file: 2, .. })
            }
        ));
        assert_eq!(state.active_count(), 1);

        // Completing #1 dispatches #3 next.
        assert!(matches!(
            state.complete(&key, true),
            CompleteAction::RunNext {
                report_error: false,
                next: FlushItem { file: 3, .. }
            }
        ));
        assert_eq!(state.active_count(), 1);

        // Completing #3 with failure reports error and empties state.
        assert!(matches!(
            state.complete(&key, false),
            CompleteAction::Finished {
                report_error: true,
                dropped: None,
                became_empty: true,
            }
        ));
        assert!(state.is_empty());
    }

    #[test]
    fn state_machine_cancel_suppresses_pending_and_stale_error() {
        let mut state = FlushState::<u32>::new();
        let key = FlushKey::Swap(42);

        let _ = state.submit(
            key.clone(),
            FlushItem {
                file: 10,
                on_error: noop_error(),
            },
        );
        let _ = state.submit(
            key.clone(),
            FlushItem {
                file: 11,
                on_error: noop_error(),
            },
        );

        let cancelled = state.cancel(&key);
        assert!(matches!(cancelled, Some(FlushItem { file: 11, .. })));

        // Even if the in-flight flush fails, error is suppressed and no follow-up runs.
        assert!(matches!(
            state.complete(&key, false),
            CompleteAction::Finished {
                report_error: false,
                dropped: None,
                became_empty: true,
            }
        ));
    }

    #[test]
    fn state_machine_clear_pending_keeps_in_flight_error_and_drops_waiting() {
        let mut state = FlushState::<u32>::new();
        let key = FlushKey::Swap(9);

        let _ = state.submit(
            key.clone(),
            FlushItem {
                file: 1,
                on_error: noop_error(),
            },
        );
        let _ = state.submit(
            key.clone(),
            FlushItem {
                file: 2,
                on_error: noop_error(),
            },
        );

        assert!(matches!(
            state.clear_pending(&key),
            Some(FlushItem { file: 2, .. })
        ));
        assert!(matches!(
            state.complete(&key, false),
            CompleteAction::Finished {
                report_error: true,
                dropped: None,
                became_empty: true,
            }
        ));
    }

    #[test]
    fn state_machine_drain_rejects_new_but_finishes_coalesced_until_closed() {
        let mut state = FlushState::<u32>::new();
        let key = FlushKey::Undo(b"/tmp/a.un~".to_vec());

        let _ = state.submit(
            key.clone(),
            FlushItem {
                file: 1,
                on_error: noop_error(),
            },
        );
        let _ = state.submit(
            key.clone(),
            FlushItem {
                file: 2,
                on_error: noop_error(),
            },
        );

        state.begin_drain();
        assert!(matches!(
            state.submit(
                FlushKey::Undo(b"/tmp/b.un~".to_vec()),
                FlushItem {
                    file: 3,
                    on_error: noop_error(),
                }
            ),
            SubmitAction::Rejected(FlushItem { file: 3, .. })
        ));
        // Pending #2 still dispatches while draining before timeout/close.
        assert!(matches!(
            state.complete(&key, true),
            CompleteAction::RunNext {
                report_error: false,
                next: FlushItem { file: 2, .. }
            }
        ));
        assert!(matches!(
            state.complete(&key, true),
            CompleteAction::Finished {
                report_error: false,
                dropped: None,
                became_empty: true,
            }
        ));
        assert!(state.finish_drain().is_empty());
    }

    #[test]
    fn queue_enforces_single_in_flight_coalesces_burst_and_reports_errors() {
        struct MockHandle {
            id: usize,
            in_flight: Arc<AtomicUsize>,
            max_concurrent: Arc<AtomicUsize>,
            synced: Arc<Mutex<Vec<usize>>>,
            dropped: Arc<AtomicUsize>,
            gate: Option<Arc<Barrier>>,
            fail: bool,
        }
        impl Drop for MockHandle {
            fn drop(&mut self) {
                self.dropped.fetch_add(1, Ordering::SeqCst);
            }
        }

        fn mock_sync(handle: &MockHandle) -> bool {
            let now = handle.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            handle.max_concurrent.fetch_max(now, Ordering::SeqCst);
            if let Some(gate) = &handle.gate {
                gate.wait();
            }
            handle.synced.lock().unwrap().push(handle.id);
            handle.in_flight.fetch_sub(1, Ordering::SeqCst);
            !handle.fail
        }

        fn run_immediately(call: Box<dyn FnOnce() + Send>) {
            call();
        }

        let queue = Arc::new(FlushQueue::<MockHandle>::new(run_immediately));
        let key = FlushKey::Undo(b"/tmp/burst.un~".to_vec());
        let in_flight = Arc::new(AtomicUsize::new(0));
        let max_concurrent = Arc::new(AtomicUsize::new(0));
        let synced = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicUsize::new(0));
        let error_reported = Arc::new(AtomicBool::new(false));
        let gate = Arc::new(Barrier::new(2));

        // Submit #1 which blocks on `gate`.
        assert!(queue.submit(
            worker_pool::pool(),
            key.clone(),
            MockHandle {
                id: 1,
                in_flight: Arc::clone(&in_flight),
                max_concurrent: Arc::clone(&max_concurrent),
                synced: Arc::clone(&synced),
                dropped: Arc::clone(&dropped),
                gate: Some(Arc::clone(&gate)),
                fail: false,
            },
            mock_sync,
            noop_error(),
        ));

        // Submit #2..#20 while #1 is in flight; #2..#19 must be superseded and dropped immediately.
        for id in 2..=20 {
            let flag = Arc::clone(&error_reported);
            assert!(queue.submit(
                worker_pool::pool(),
                key.clone(),
                MockHandle {
                    id,
                    in_flight: Arc::clone(&in_flight),
                    max_concurrent: Arc::clone(&max_concurrent),
                    synced: Arc::clone(&synced),
                    dropped: Arc::clone(&dropped),
                    gate: None,
                    fail: id == 20,
                },
                mock_sync,
                Box::new(move || flag.store(true, Ordering::SeqCst)),
            ));
        }
        assert_eq!(dropped.load(Ordering::SeqCst), 18);

        // Release #1; only #1 and #20 should execute, sequentially, and #20's error must report.
        gate.wait();
        assert!(queue.drain(Duration::from_secs(2)));
        assert_eq!(max_concurrent.load(Ordering::SeqCst), 1);
        assert_eq!(*synced.lock().unwrap(), vec![1, 20]);
        assert!(error_reported.load(Ordering::SeqCst));
        assert_eq!(dropped.load(Ordering::SeqCst), 20);
    }

    #[test]
    fn drain_respects_timeout_when_flush_blocks() {
        struct BlockedHandle(Arc<Barrier>);
        fn blocked_sync(handle: &BlockedHandle) -> bool {
            handle.0.wait();
            true
        }

        let queue = Arc::new(FlushQueue::<BlockedHandle>::new(|_| {}));
        let gate = Arc::new(Barrier::new(2));
        assert!(queue.submit(
            worker_pool::pool(),
            FlushKey::Swap(999),
            BlockedHandle(Arc::clone(&gate)),
            blocked_sync,
            noop_error(),
        ));

        let start = Instant::now();
        let finished = queue.drain(Duration::from_millis(40));
        let elapsed = start.elapsed();
        assert!(!finished);
        assert!(elapsed >= Duration::from_millis(30));
        assert!(elapsed < Duration::from_secs(1));

        // Release the worker thread so it returns cleanly to the pool.
        gate.wait();
    }

    #[test]
    fn drain_when_idle_skips_mutex_and_returns_immediately() {
        let queue = FlushQueue::<u32>::new(|_| {});
        // Hold the mutex on this thread: `drain` must return true without touching the lock.
        let _guard = queue.lock();
        assert!(queue.drain(Duration::from_secs(1)));
        assert!(queue.active.load(Ordering::Acquire) == 0);
    }

    #[cfg(unix)]
    #[test]
    fn cloned_file_descriptor_sets_close_on_exec() {
        use crate::libc_ext::{CLOSE_ON_EXEC, DescriptorCommand, control_descriptor};
        use std::os::fd::AsRawFd;

        let path = std::env::temp_dir().join(format!(
            "rvim-async-flush-cloexec-{}.tmp",
            std::process::id()
        ));
        let file = File::create(&path).expect("create temp file");
        let cloned = file.try_clone().expect("try_clone");
        let flags = control_descriptor(cloned.as_raw_fd(), DescriptorCommand::GetFlags);
        let _ = std::fs::remove_file(&path);
        assert!(flags >= 0, "F_GETFD should succeed");
        assert_ne!(
            flags & CLOSE_ON_EXEC,
            0,
            "try_clone() descriptor must have FD_CLOEXEC for fork/:! safety"
        );
    }
}
