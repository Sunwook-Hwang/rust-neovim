//! The thread that asks the clipboard, so that nothing else has to wait for it.
use crate::{
    ASYNC_INIT_STAMP, Clipboard, Look, Selection, UNSET_STAMP, has_fast_look, is_test_clipboard,
    open, try_fast_look,
};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

type Failed = Box<dyn FnOnce(String) + Send>;
type Got = Box<dyn FnOnce(Result<Option<String>, String>) + Send>;
type Changed = Box<dyn FnOnce() + Send>;

struct Shared {
    /// Queued or running writes from our own process that move the observed clipboard stamp.
    writes_in_flight: AtomicUsize,
    /// Last clipboard stamp we observed or wrote (`UNSET_STAMP` until startup look finishes).
    last_stamp: AtomicU64,
    /// Prevents piling up concurrent async `Job::Check` requests on Linux.
    check_in_flight: AtomicBool,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            writes_in_flight: AtomicUsize::new(0),
            last_stamp: AtomicU64::new(UNSET_STAMP),
            check_in_flight: AtomicBool::new(false),
        }
    }
}

enum Job {
    Write(Selection, String, Failed),
    Read(Selection, Got),
    /// Records baseline metadata at startup and invokes callback when clipboard advertises text.
    Startup(Changed),
    /// Checks whether the clipboard changed externally on backends without a fast main-thread look.
    Check(Changed),
    /// Records the current clipboard stamp/owner as the new baseline without notifying.
    Rebase,
    /// Ends the thread, which says when all before it is done.
    End(Sender<()>),
}

/// Starts its thread with the first job.
#[derive(Default)]
pub struct Worker {
    jobs: Option<Sender<Job>>,
    shared: Arc<Shared>,
}

/// macOS and Windows share a single system pasteboard between `Selection::Clipboard` and `Selection::Primary`.
fn touches_clipboard_stamp(selection: Selection) -> bool {
    selection == Selection::Clipboard
        || (cfg!(any(target_os = "macos", windows)) && !is_test_clipboard())
}

/// Pure decision on whether `look` represents an external text copy relative to `prev_stamp`.
/// Returns `(new_stamp, notify_changed)`.
pub(crate) fn evaluate_fast_look(prev_stamp: u64, look: Look) -> (u64, bool) {
    if prev_stamp == UNSET_STAMP || look.stamp == prev_stamp {
        return (prev_stamp, false);
    }
    (look.stamp, look.has_text)
}

impl Worker {
    fn ask(&mut self, job: Job) {
        let shared = Arc::clone(&self.shared);
        let jobs = self.jobs.get_or_insert_with(|| {
            let (sender, jobs) = channel();
            // Without the thread the receiver is gone, and the job says so below.
            let _ = thread::Builder::new()
                .name("rvim-clipboard".into())
                .spawn(move || run(&jobs, open, &shared));
            sender
        });
        if let Err(refused) = jobs.send(job) {
            let error = || "no thread for it".to_owned();
            match refused.0 {
                Job::Write(selection, _, failed) => {
                    if touches_clipboard_stamp(selection) {
                        self.shared.writes_in_flight.fetch_sub(1, Ordering::Release);
                    }
                    failed(error());
                }
                Job::Read(_, got) => got(Err(error())),
                Job::Startup(_) | Job::Rebase | Job::End(_) => {}
                Job::Check(_) => {
                    self.shared.check_in_flight.store(false, Ordering::Release);
                }
            }
        }
    }

    /// Writes `text`. `failed` hears, on the thread of the worker, why it is not there.
    pub fn write(
        &mut self,
        selection: Selection,
        text: String,
        failed: impl FnOnce(String) + Send + 'static,
    ) {
        if touches_clipboard_stamp(selection) {
            self.shared.writes_in_flight.fetch_add(1, Ordering::AcqRel);
        }
        self.ask(Job::Write(selection, text, Box::new(failed)));
    }

    /// Reads the text, with all writes before it done. `got` runs on the thread of the worker.
    pub fn read(
        &mut self,
        selection: Selection,
        got: impl FnOnce(Result<Option<String>, String>) + Send + 'static,
    ) {
        self.ask(Job::Read(selection, Box::new(got)));
    }

    /// Runs the startup metadata look on the worker thread (never loading AppKit on the key/main
    /// thread) and calls `on_has_text` on the worker thread if the clipboard advertises text.
    pub fn check_startup(&mut self, on_has_text: impl FnOnce() + Send + 'static) {
        if self.shared.last_stamp.load(Ordering::Acquire) != UNSET_STAMP {
            return;
        }
        self.ask(Job::Startup(Box::new(on_has_text)));
    }

    /// Checks whether the clipboard changed outside of rvim since our last write or look.
    ///
    /// Never loads AppKit: while the worker's startup look has not finished (`UNSET_STAMP`), returns
    /// `false` immediately. On macOS, acquires the pasteboard lock with `try_lock` and returns `false`
    /// if the worker currently holds it. On Linux, dispatches an async check to the worker thread.
    pub fn check_changed(&mut self, on_async_change: impl FnOnce() + Send + 'static) -> bool {
        if self.shared.writes_in_flight.load(Ordering::Acquire) > 0 {
            return false;
        }
        let prev = self.shared.last_stamp.load(Ordering::Acquire);
        if prev == UNSET_STAMP {
            return false;
        }
        if has_fast_look() {
            let Some(look) = try_fast_look() else {
                return false;
            };
            let (new_stamp, notify) = evaluate_fast_look(prev, look);
            if new_stamp != prev {
                self.shared.last_stamp.store(new_stamp, Ordering::Release);
            }
            return notify;
        }
        if !self.shared.check_in_flight.swap(true, Ordering::AcqRel) {
            self.ask(Job::Check(Box::new(on_async_change)));
        }
        false
    }

    /// Takes the current clipboard stamp/owner as the new baseline without notifying (called at the
    /// end of the 1 s quiet window after an OSC 52 copy on a `maybe_here` terminal).
    pub fn rebase(&mut self) {
        if self.shared.writes_in_flight.load(Ordering::Acquire) > 0 {
            return;
        }
        if has_fast_look()
            && self.shared.last_stamp.load(Ordering::Acquire) != UNSET_STAMP
            && let Some(look) = try_fast_look()
        {
            self.shared.last_stamp.store(look.stamp, Ordering::Release);
            return;
        }
        self.ask(Job::Rebase);
    }

    /// Waits until everything asked for is done, but not longer than `limit`: before the process ends.
    pub fn finish(&mut self, limit: Duration) {
        if let Some(jobs) = self.jobs.take() {
            let (done, wait) = channel();
            if jobs.send(Job::End(done)).is_ok() {
                let _ = wait.recv_timeout(limit);
            }
        }
    }
}

/// Whether a later write of the same selection in `rest` replaces one before anybody reads it.
fn is_replaced(selection: Selection, rest: &VecDeque<Job>) -> bool {
    rest.iter()
        .take_while(|job| {
            !matches!(
                job,
                Job::Read(..) | Job::Startup(..) | Job::Check(..) | Job::Rebase
            )
        })
        .any(|job| matches!(job, Job::Write(other, ..) if *other == selection))
}

fn run(jobs: &Receiver<Job>, open: impl FnOnce() -> Box<dyn Clipboard>, shared: &Shared) {
    let mut clipboard = open();
    let mut waiting = VecDeque::new();
    while let Some(job) = waiting.pop_front().or_else(|| jobs.recv().ok()) {
        waiting.extend(jobs.try_iter());
        match job {
            Job::Write(selection, text, failed) => {
                let tracks_stamp = touches_clipboard_stamp(selection);
                if !is_replaced(selection, &waiting) {
                    match clipboard.write(selection, &text) {
                        Ok(()) if tracks_stamp => {
                            let stamp =
                                clipboard.look().map_or(ASYNC_INIT_STAMP, |look| look.stamp);
                            shared.last_stamp.store(stamp, Ordering::Release);
                        }
                        Ok(()) => {}
                        Err(error) => failed(error),
                    }
                }
                if tracks_stamp {
                    shared.writes_in_flight.fetch_sub(1, Ordering::Release);
                }
            }
            Job::Read(selection, got) => got(clipboard.read(selection)),
            Job::Startup(on_has_text) => {
                if shared.last_stamp.load(Ordering::Acquire) == UNSET_STAMP {
                    let (stamp, has_text) = match clipboard.look() {
                        Some(look) => (look.stamp, look.has_text),
                        None => (ASYNC_INIT_STAMP, clipboard.startup_has_text()),
                    };
                    if shared
                        .last_stamp
                        .compare_exchange(UNSET_STAMP, stamp, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                        && has_text
                    {
                        on_has_text();
                    }
                }
            }
            Job::Check(on_change) => {
                let changed = shared.writes_in_flight.load(Ordering::Acquire) == 0
                    && clipboard.poll_changed();
                shared.check_in_flight.store(false, Ordering::Release);
                if changed {
                    on_change();
                }
            }
            Job::Rebase => {
                if shared.writes_in_flight.load(Ordering::Acquire) == 0 {
                    let stamp = match clipboard.look() {
                        Some(look) => look.stamp,
                        None => {
                            let _ = clipboard.poll_changed();
                            ASYNC_INIT_STAMP
                        }
                    };
                    shared.last_stamp.store(stamp, Ordering::Release);
                }
            }
            Job::End(done) => {
                let _ = done.send(());
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode_stamp;
    use std::sync::{Arc, Mutex};

    struct Fake {
        written: Arc<Mutex<Vec<String>>>,
        text: Option<String>,
        counter: u64,
        reads: Arc<AtomicUsize>,
    }

    impl Fake {
        fn new(written: Arc<Mutex<Vec<String>>>, text: Option<String>) -> Self {
            Self {
                written,
                text,
                counter: 1,
                reads: Arc::default(),
            }
        }
    }

    impl Clipboard for Fake {
        fn write(&mut self, _: Selection, text: &str) -> Result<(), String> {
            if text == "bad" {
                return Err("refused".into());
            }
            self.written.lock().unwrap().push(text.to_owned());
            self.text = Some(text.to_owned());
            self.counter += 1;
            Ok(())
        }

        fn read(&mut self, _: Selection) -> Result<Option<String>, String> {
            self.reads.fetch_add(1, Ordering::AcqRel);
            Ok(self.text.clone())
        }

        fn look(&mut self) -> Option<Look> {
            Some(Look {
                stamp: encode_stamp(self.counter),
                has_text: self.text.as_deref().is_some_and(|t| !t.is_empty()),
            })
        }
    }

    #[test]
    fn jobs_run_in_order_and_a_replaced_write_is_left_out() {
        let (sender, jobs) = channel();
        let (written, read) = (Arc::default(), Arc::new(Mutex::new(Vec::new())));
        let shared = Arc::new(Shared::default());
        let write = |text: &str| {
            let read = Arc::clone(&read);
            shared.writes_in_flight.fetch_add(1, Ordering::AcqRel);
            Job::Write(
                Selection::Clipboard,
                text.to_owned(),
                Box::new(move |error| read.lock().unwrap().push(Some(error))),
            )
        };
        let read_job = || {
            let read = Arc::clone(&read);
            Job::Read(
                Selection::Clipboard,
                Box::new(move |text| read.lock().unwrap().push(text.unwrap())),
            )
        };
        let (done, wait) = channel();
        let all = [
            write("one"),
            write("two"),
            read_job(),
            write("three"),
            read_job(),
            write("bad"),
            Job::End(done),
        ];
        for job in all {
            sender.send(job).unwrap();
        }
        let fake = Fake::new(Arc::clone(&written), None);
        run(&jobs, || Box::new(fake), &shared);
        wait.recv().unwrap();
        assert_eq!(shared.writes_in_flight.load(Ordering::Acquire), 0);
        assert_eq!(shared.last_stamp.load(Ordering::Acquire), encode_stamp(3));
        assert_eq!(*written.lock().unwrap(), ["two", "three"]);
        let read: Vec<_> = read.lock().unwrap().clone();
        assert_eq!(
            read,
            ["two", "three", "refused"].map(|text| Some(text.to_owned()))
        );
    }

    #[test]
    fn startup_and_rebase_never_read_clipboard_text() {
        let (sender, jobs) = channel();
        let shared = Arc::new(Shared::default());
        let saw_startup = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&saw_startup);
        sender
            .send(Job::Startup(Box::new(move || {
                flag.store(true, Ordering::Release);
            })))
            .unwrap();
        sender.send(Job::Rebase).unwrap();
        let (done, wait) = channel();
        sender.send(Job::End(done)).unwrap();

        let fake = Fake::new(Arc::default(), Some("from outside".into()));
        let reads = Arc::clone(&fake.reads);
        run(&jobs, || Box::new(fake), &shared);
        wait.recv().unwrap();

        assert!(saw_startup.load(Ordering::Acquire));
        assert_eq!(shared.last_stamp.load(Ordering::Acquire), encode_stamp(1));
        assert_eq!(
            reads.load(Ordering::Acquire),
            0,
            "startup and rebase must only inspect metadata, never read text"
        );
    }

    #[test]
    fn evaluate_fast_look_handles_unset_same_text_and_non_text() {
        let s1 = encode_stamp(1);
        let s2 = encode_stamp(2);
        // Before startup initializes the baseline, keys never look or notify.
        assert_eq!(
            evaluate_fast_look(
                UNSET_STAMP,
                Look {
                    stamp: s1,
                    has_text: true
                }
            ),
            (UNSET_STAMP, false)
        );
        // Same stamp -> unchanged.
        assert_eq!(
            evaluate_fast_look(
                s1,
                Look {
                    stamp: s1,
                    has_text: true
                }
            ),
            (s1, false)
        );
        // New stamp with text -> update and notify.
        assert_eq!(
            evaluate_fast_look(
                s1,
                Look {
                    stamp: s2,
                    has_text: true
                }
            ),
            (s2, true)
        );
        // New stamp without text (e.g. image or cleared) -> update baseline, do not notify.
        assert_eq!(
            evaluate_fast_look(
                s1,
                Look {
                    stamp: s2,
                    has_text: false
                }
            ),
            (s2, false)
        );
    }
}
