use super::*;
use std::{
    process::{Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
};

/// No test waits longer than this for something that has to come.
const LONG: Duration = Duration::from_secs(20);

fn pool_of(cpus: usize) -> &'static WorkerPool {
    Box::leak(Box::new(WorkerPool::new(cpus)))
}

/// Waits until `is_so`, for what no channel tells.
fn wait_until(pool: &WorkerPool, is_so: impl Fn(&State) -> bool) {
    let start = Instant::now();
    while !is_so(&pool.state()) {
        assert!(start.elapsed() < LONG, "it does not come");
        thread::yield_now();
    }
}

/// A job that tells that it runs, and runs until the sender it returns is used or dropped.
fn submit_blocked(pool: &'static WorkerPool, lane: Lane, started: &Sender<()>) -> Sender<()> {
    let (release, wait) = channel::<()>();
    let started = started.clone();
    pool.submit(
        lane,
        &CancelToken::new(),
        move |_| {
            started.send(()).unwrap();
            let _ = wait.recv();
        },
        |_| (),
    );
    release
}

/// A job that sends `name` when it is done.
fn submit_named(
    pool: &'static WorkerPool,
    lane: Lane,
    cancel: &CancelToken,
    name: &'static str,
    done: &Sender<&'static str>,
) {
    let done = done.clone();
    let work = move |_: &CancelToken| name;
    pool.submit(lane, cancel, work, move |name| {
        done.send(name.unwrap()).unwrap();
    });
}

/// What was sent, after all senders are gone.
fn all<T>(receiver: &Receiver<T>) -> Vec<T> {
    std::iter::from_fn(|| receiver.recv_timeout(LONG).ok()).collect()
}

#[test]
fn no_thread_starts_before_the_first_job_and_no_more_than_the_jobs_need() {
    let pool = pool_of(8);
    assert_eq!(pool.state().workers, 0);
    for _ in 0..3 {
        let (done, results) = channel();
        submit_named(pool, Lane::Background, &CancelToken::new(), "job", &done);
        drop(done);
        assert_eq!(all(&results), ["job"]);
        wait_until(pool, |state| state.idle == 1);
        assert_eq!(pool.state().workers, 1);
    }
}

#[test]
fn an_interactive_job_runs_while_background_is_full() {
    for cpus in [2, 4, 64] {
        let pool = pool_of(cpus);
        let (started, starts) = channel();
        let releases: Vec<_> = (0..20)
            .map(|_| submit_blocked(pool, Lane::Background, &started))
            .collect();
        for _ in 1..pool.max_workers {
            starts.recv_timeout(LONG).unwrap();
        }
        let (done, results) = channel();
        submit_named(pool, Lane::Interactive, &CancelToken::new(), "now", &done);
        assert_eq!(results.recv_timeout(LONG), Ok("now"));
        assert!(starts.try_recv().is_err(), "background took every worker");
        assert_eq!(pool.state().workers, pool.max_workers);
        assert!(pool.max_workers <= MAX_THREADS);

        drop(releases);
        drop(started);
        assert_eq!(all(&starts).len(), 20 - (pool.max_workers - 1));
    }
}

#[test]
fn with_one_cpu_one_worker_takes_the_interactive_jobs_first() {
    let pool = pool_of(1);
    let (started, starts) = channel();
    let release = submit_blocked(pool, Lane::Background, &started);
    starts.recv_timeout(LONG).unwrap();

    let (done, results) = channel();
    let cancel = CancelToken::new();
    for (lane, name) in [
        (Lane::Background, "background 1"),
        (Lane::Background, "background 2"),
        (Lane::Interactive, "interactive 1"),
        (Lane::Interactive, "interactive 2"),
    ] {
        submit_named(pool, lane, &cancel, name, &done);
    }
    drop(done);
    assert_eq!(pool.state().workers, 1);
    drop(release);
    let order = [
        "interactive 1",
        "interactive 2",
        "background 1",
        "background 2",
    ];
    assert_eq!(all(&results), order);
}

#[test]
fn a_cancelled_job_never_runs_and_its_data_goes_with_the_next_submit() {
    let pool = pool_of(1);
    let (started, starts) = channel();
    let release = submit_blocked(pool, Lane::Interactive, &started);
    starts.recv_timeout(LONG).unwrap();

    let (done, results) = channel();
    let snapshot = Arc::new(());
    let cancel = CancelToken::new();
    for lane in [Lane::Interactive, Lane::Background] {
        let (snapshot, done) = (Arc::clone(&snapshot), done.clone());
        let work = move |_: &CancelToken| drop(snapshot);
        pool.submit(lane, &cancel, work, move |_| {
            done.send("cancelled").unwrap();
        });
    }
    assert_eq!(Arc::strong_count(&snapshot), 3);
    cancel.cancel();
    submit_named(pool, Lane::Background, &CancelToken::new(), "live", &done);
    assert_eq!(Arc::strong_count(&snapshot), 1);

    // This one is cancelled with no submit after it.
    let late = CancelToken::new();
    let ran = done.clone();
    let work = move |_: &CancelToken| ran.send("late").unwrap();
    pool.submit(Lane::Background, &late, work, |_| ());
    late.cancel();
    drop(done);
    drop(release);
    assert_eq!(all(&results), ["live"]);
}

#[test]
fn a_job_that_is_cancelled_while_it_runs_has_no_result() {
    let pool = pool_of(4);
    let (started, starts) = channel();
    let (done, results) = channel::<()>();
    let cancel = CancelToken::new();
    let work = move |cancel: &CancelToken| {
        started.send(()).unwrap();
        while !cancel.is_cancelled() {
            thread::yield_now();
        }
    };
    pool.submit(Lane::Interactive, &cancel, work, move |_| {
        done.send(()).unwrap();
    });
    starts.recv_timeout(LONG).unwrap();
    cancel.cancel();
    assert_eq!(all(&results), []);
}

#[test]
fn the_pool_works_on_after_panics() {
    struct PanicsInDrop;
    impl Drop for PanicsInDrop {
        fn drop(&mut self) {
            panic!("a test panic, in a drop");
        }
    }

    let pool = pool_of(1);
    let (done, results) = channel();
    let cancel = CancelToken::new();
    let message = done.clone();
    pool.submit(
        Lane::Interactive,
        &cancel,
        |_| -> &'static str { panic!("a test panic, in work") },
        move |result| {
            let payload = result.unwrap_err();
            message
                .send(*payload.downcast_ref::<&str>().unwrap())
                .unwrap();
        },
    );
    pool.submit(
        Lane::Background,
        &cancel,
        |_| (),
        |_| panic!("a test panic, in done"),
    );
    pool.submit(Lane::Background, &cancel, |_| PanicsInDrop, drop);
    submit_named(pool, Lane::Background, &cancel, "after", &done);
    drop(done);
    assert_eq!(all(&results), ["a test panic, in work", "after"]);
    wait_until(pool, |state| state.idle == 1);
    let state = pool.state();
    assert_eq!((state.workers, state.running.len()), (1, 0));
}

#[test]
fn without_threads_the_jobs_run_in_place() {
    let mut pool = WorkerPool::new(1);
    pool.max_workers = 0;
    let pool: &'static WorkerPool = Box::leak(Box::new(pool));
    let (done, results) = channel();
    let caller = thread::current().id();
    let next = done.clone();
    pool.submit(
        Lane::Background,
        &CancelToken::new(),
        |_| thread::current().id(),
        move |id| {
            // A job of a job waits for its end.
            let id = id.unwrap();
            let done = next.clone();
            pool.submit(
                Lane::Background,
                &CancelToken::new(),
                |_| (),
                move |_| done.send((2, id)).unwrap(),
            );
            next.send((1, id)).unwrap();
        },
    );
    drop(done);
    assert_eq!(all(&results), [(1, caller), (2, caller)]);
}

/// Works for about `duration` and tells the thread.
fn busy(duration: Duration) -> thread::ThreadId {
    let start = Instant::now();
    while start.elapsed() < duration {
        std::hint::spin_loop();
    }
    thread::current().id()
}

#[test]
fn map_keeps_the_order_of_the_items() {
    for cpus in [1, 2, 4] {
        for count in [0, 1, 2, 1000] {
            let items: Vec<usize> = (0..count).collect();
            let results = WorkerPool::new(cpus).map(
                &items,
                || true,
                |&item| {
                    busy(Duration::from_micros(3));
                    item * 2
                },
            );
            let expected: Vec<usize> = items.iter().map(|item| item * 2).collect();
            assert_eq!(results, Ok(expected), "{cpus} cpus, {count} items");
        }
    }
}

#[test]
fn map_uses_threads_only_with_more_cpus_and_more_items() {
    let caller = thread::current().id();
    let others = |cpus: usize, items: usize, each: Duration| {
        let mut ids = WorkerPool::new(cpus)
            .map(&vec![(); items], || true, |()| busy(each))
            .unwrap();
        assert!(ids.contains(&caller), "the caller works too");
        ids.retain(|id| *id != caller);
        ids.sort_by_key(|id| format!("{id:?}"));
        ids.dedup();
        ids.len()
    };
    assert_eq!(others(1, 20, Duration::from_millis(1)), 0);
    assert_eq!(others(4, 1, Duration::from_millis(5)), 0);
    let threads = others(4, 400, Duration::from_millis(1));
    assert!((1..=3).contains(&threads), "{threads}");
}

#[test]
fn map_ends_when_the_caller_says_so() {
    for cpus in [1, 4] {
        let begun = AtomicUsize::new(0);
        let mut asked = 0;
        let caller = thread::current().id();
        let result = WorkerPool::new(cpus).map(
            &[(); 10_000],
            || {
                assert_eq!(thread::current().id(), caller);
                asked += 1;
                asked < 10
            },
            |()| {
                begun.fetch_add(1, Ordering::Relaxed);
                busy(Duration::from_micros(100));
            },
        );
        assert_eq!(result, Err(Unfinished::Stopped));
        assert!(begun.into_inner() < 10_000);
    }
}

#[test]
fn map_tells_a_panic_of_any_thread_and_works_again() {
    for cpus in [1, 4] {
        let pool = WorkerPool::new(cpus);
        let items: Vec<u32> = (0..100).collect();
        for bad in [0, 99] {
            let result = pool.map(
                &items,
                || true,
                |&item| {
                    busy(Duration::from_micros(100));
                    assert_ne!(item, bad, "a test panic, in map");
                },
            );
            assert_eq!(result, Err(Unfinished::Panicked));
        }
        assert_eq!(pool.map(&items, || true, |&item| item), Ok(items.clone()));
    }
}

#[test]
fn shut_down_ends_the_workers_and_drops_what_waits() {
    let pool = pool_of(1);
    let (started, starts) = channel();
    let (done, results) = channel();
    let work = move |cancel: &CancelToken| {
        started.send(()).unwrap();
        while !cancel.is_cancelled() {
            thread::yield_now();
        }
    };
    let ended = done.clone();
    pool.submit(Lane::Background, &CancelToken::new(), work, move |_| {
        ended.send("ended").unwrap()
    });
    starts.recv_timeout(LONG).unwrap();
    submit_named(pool, Lane::Background, &CancelToken::new(), "waits", &done);
    assert!(pool.shut_down(LONG));
    assert_eq!(pool.state().workers, 0);
    submit_named(pool, Lane::Interactive, &CancelToken::new(), "late", &done);
    assert_eq!(pool.state().workers, 0);
    drop(done);
    assert_eq!(all(&results), [""; 0]);
}

#[test]
fn shut_down_ends_idle_workers_and_a_pool_without_any() {
    assert!(pool_of(4).shut_down(Duration::ZERO));
    let pool = pool_of(4);
    let (started, starts) = channel();
    let releases = [(); 3].map(|()| submit_blocked(pool, Lane::Interactive, &started));
    for _ in &releases {
        starts.recv_timeout(LONG).unwrap();
    }
    drop(releases);
    wait_until(pool, |state| state.idle == 3);
    assert!(pool.shut_down(LONG));
}

const EXIT_CHILD: &str = "RVIM_TEST_WORKER_POOL_EXIT";

/// The child of the next test: exits while a job runs that looks at no token.
#[test]
fn exit_child() {
    if std::env::var_os(EXIT_CHILD).is_none() {
        return;
    }
    let (started, starts) = channel();
    let cancel = CancelToken::new();
    for lane in [Lane::Background, Lane::Interactive] {
        let started = started.clone();
        let work = move |_: &CancelToken| {
            started.send(()).unwrap();
            thread::sleep(3 * LONG);
        };
        pool().submit(lane, &cancel, work, |_| ());
    }
    starts.recv_timeout(LONG).unwrap();
    assert!(!shut_down(Duration::from_millis(50)));
    std::process::exit(7);
}

#[test]
fn the_process_exits_while_a_job_runs_on() {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "worker_pool::tests::exit_child"])
        .env(EXIT_CHILD, "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > LONG {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the exit hangs");
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(status.code(), Some(7));
}

#[test]
#[cfg(target_os = "linux")]
fn a_worker_runs_below_the_thread_that_submits() {
    use crate::uv_native::os::os_getpriority;
    let (send, got) = channel();
    let main = os_getpriority(0).unwrap();
    pool_of(2).submit(
        Lane::Interactive,
        &CancelToken::new(),
        |_| os_getpriority(0).unwrap(),
        move |nice| send.send(nice.unwrap()).unwrap(),
    );
    assert_eq!(got.recv_timeout(LONG), Ok((main + 2).min(19)));
    assert_eq!(os_getpriority(0), Ok(main));
}
