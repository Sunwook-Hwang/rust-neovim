use super::super::tests::{LONG, pool_of, submit_blocked, wait_until};
use super::*;
use std::sync::{
    Mutex,
    mpsc::{Receiver, Sender, channel},
};

/// Who did which piece, in the order in which they were begun.
type Log = Arc<Mutex<Vec<(usize, ThreadId)>>>;

/// Pieces whose result is twice their number.
fn logged(pool: &'static WorkerPool, count: usize) -> (Pieces<usize>, Log) {
    let log = Log::default();
    let begun = Arc::clone(&log);
    let pieces = Pieces::new(pool, count, move |piece| {
        begun.lock().unwrap().push((piece, thread::current().id()));
        piece * 2
    });
    (pieces, log)
}

/// Keeps all workers of `pool` busy until what it returns is dropped.
fn hold(pool: &'static WorkerPool, workers: usize) -> Vec<Sender<()>> {
    let (started, starts) = channel();
    let releases = (0..workers).map(|_| submit_blocked(pool, Lane::Interactive, &started));
    let releases = releases.collect();
    (0..workers).for_each(|_| starts.recv_timeout(LONG).unwrap());
    releases
}

/// What the owner of the results does for each piece: the result, or its own work.
fn go_through(pieces: &Pieces<usize>, count: usize) -> (usize, usize) {
    let (mut given, mut own) = (0, 0);
    for piece in 0..count {
        if pieces.get(piece).is_none() && !pieces.take(piece) {
            pieces.help();
        }
        match pieces.get(piece) {
            Some(result) => {
                assert_eq!(*result, piece * 2);
                given += 1;
            }
            None => own += 1,
        }
    }
    (given, own)
}

#[test]
fn while_the_workers_are_held_the_caller_takes_all_pieces_and_waits_for_none() {
    let pool = pool_of(4);
    let held = hold(pool, 3);
    let (pieces, log) = logged(pool, 100);
    assert_eq!(go_through(&pieces, 100), (0, 100));
    drop(held);
    wait_until(pool, |state| state.idle == 3);
    assert_eq!(
        log.lock().unwrap().len(),
        0,
        "a worker began a piece that was taken"
    );
}

#[test]
fn a_piece_that_a_worker_is_stuck_in_does_not_hold_the_others_up() {
    let pool = pool_of(2);
    let (release, wait) = channel::<()>();
    let (started, starts) = channel();
    let wait = Mutex::new(wait);
    let caller = thread::current().id();
    let pieces = Pieces::new(pool, 10, move |piece| {
        if thread::current().id() != caller {
            started.send(piece).unwrap();
            let _ = wait.lock().unwrap().recv();
        }
        piece * 2
    });
    assert_eq!(starts.recv_timeout(LONG), Ok(0));
    // It does the piece behind the stuck one meanwhile, does the first one itself and finds the second one
    // done. The others nobody has begun.
    assert_eq!(go_through(&pieces, 10), (1, 9));
    drop(release);
}

#[test]
fn the_workers_do_the_pieces_in_their_order_and_each_one_once() {
    for cpus in [2, 4, 8] {
        let (pieces, log) = logged(pool_of(cpus), 1000);
        wait_until(pieces.pool, |_| pieces.get(999).is_some());
        wait_until(pieces.pool, |state| state.running.is_empty());
        assert!((0..1000).all(|piece| pieces.get(piece) == Some(&(piece * 2))));
        let mut begun: Vec<usize> = log
            .lock()
            .unwrap()
            .iter()
            .map(|&(piece, _)| piece)
            .collect();
        begun.sort_unstable();
        assert!(begun.into_iter().eq(0..1000));
        assert!(!pieces.help() && !pieces.take(999) && pieces.get(1000).is_none());
    }
}

#[test]
fn a_dropped_or_resting_work_is_not_gone_on_with() {
    let pool = pool_of(2);
    let (step, steps) = channel::<()>();
    let (begun, begins): (_, Receiver<usize>) = channel();
    let steps = Mutex::new(steps);
    let pieces = Pieces::new(pool, 100, move |piece| {
        begun.send(piece).unwrap();
        let _ = steps.lock().unwrap().recv_timeout(LONG);
    });
    assert_eq!(begins.recv_timeout(LONG), Ok(0));
    pieces.rest();
    step.send(()).unwrap();
    wait_until(pool, |state| state.running.is_empty() && state.idle == 1);
    assert!(begins.try_recv().is_err() && pieces.get(0).is_some());
    pieces.go_on();
    assert_eq!(begins.recv_timeout(LONG), Ok(1));
    drop(pieces);
    step.send(()).unwrap();
    // The channel closes with the work.
    assert_eq!(begins.recv_timeout(LONG).ok(), None);
}

#[test]
fn after_a_panic_nobody_begins_a_piece_and_the_caller_goes_on() {
    let pool = pool_of(4);
    let held = hold(pool, 3);
    let pieces = Pieces::new(pool, 10, |piece| {
        assert_ne!(piece, 1, "a test panic, in a piece");
        piece * 2
    });
    assert!(pieces.help() && !pieces.has_panicked());
    assert!(!pieces.help() && !pieces.help() && pieces.has_panicked());
    assert_eq!(go_through(&pieces, 10), (1, 9));
    drop(held);
}
