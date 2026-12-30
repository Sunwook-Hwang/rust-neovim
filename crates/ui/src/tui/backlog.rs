//! Terminal output that takes long, written by a thread. A terminal behind a slow connection can need seconds for a
//! large text, and the keys of the user do not wait for that.
#![forbid(unsafe_code)]

use std::{
    io::{self, Write},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

/// What a terminal takes at once.
const SHORT: usize = 4096;

#[derive(Default)]
struct State {
    /// A thread writes. All other output goes behind it: nothing may come between a control sequence.
    busy: bool,
    waiting: Vec<u8>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    done: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_to(&self, output: &mut dyn Write) {
        loop {
            let next = {
                let mut state = self.state();
                if state.waiting.is_empty() {
                    state.busy = false;
                    self.done.notify_all();
                    return;
                }
                core::mem::take(&mut state.waiting)
            };
            // A terminal that is gone takes nothing more; whoever reads its keys notices.
            let _ = write_all(output, &next);
        }
    }
}

/// `Write::write_all()` for an output that may be in non-blocking mode.
fn write_all(output: &mut dyn Write, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        match output.write(bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => bytes = &bytes[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[derive(Clone, Default)]
pub(super) struct Backlog(Arc<Shared>);

impl Backlog {
    /// Puts `parts` behind the output that is being written. False when there is none: the caller writes.
    pub(super) fn add(&self, parts: &[&[u8]]) -> bool {
        let mut state = self.0.state();
        if state.busy {
            parts
                .iter()
                .for_each(|part| state.waiting.extend_from_slice(part));
        }
        state.busy
    }

    /// Writes `bytes` to `output` on a thread. False when the caller has to write them: they are few, or there is no
    /// thread.
    pub(super) fn start(
        &self,
        bytes: &[u8],
        output: impl FnOnce() -> Option<Box<dyn Write + Send>>,
    ) -> bool {
        if self.add(&[bytes]) {
            return true;
        }
        if bytes.len() <= SHORT {
            return false;
        }
        let Some(mut output) = output() else {
            return false;
        };
        {
            let mut state = self.0.state();
            state.busy = true;
            state.waiting.extend_from_slice(bytes);
        }
        let shared = Arc::clone(&self.0);
        let thread = thread::Builder::new().name("rvim-output".into());
        let started = thread.spawn(move || shared.write_to(&mut *output)).is_ok();
        if !started {
            *self.0.state() = State::default();
        }
        started
    }

    /// Waits until all is written.
    pub(super) fn wait(&self) {
        let state = self.0.state();
        let end = self.0.done.wait_while(state, |state| state.busy);
        drop(end.unwrap_or_else(PoisonError::into_inner));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes seven bytes, then nothing, then seven more.
    struct Slow(Arc<Mutex<Vec<u8>>>, bool);

    impl Write for Slow {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.1 = !self.1;
            if self.1 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let count = bytes.len().min(7);
            self.0.lock().unwrap().extend_from_slice(&bytes[..count]);
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn output_goes_behind_a_long_one() {
        let (backlog, written) = (Backlog::default(), Arc::default());
        assert!(!backlog.add(&[b"nothing to wait for"]));
        let slow = || Some(Box::new(Slow(Arc::clone(&written), false)) as Box<dyn Write + Send>);
        assert!(!backlog.start(b"few", slow));
        let long = vec![b'x'; SHORT + 1];
        assert!(backlog.start(&long, slow));
        assert!(backlog.add(&[b"then", b" this"]));
        backlog.wait();
        assert!(!backlog.add(&[b"free again"]));
        let written = written.lock().unwrap();
        assert_eq!(written.len(), long.len() + 9);
        assert!(written.ends_with(b"xthen this"));
    }
}
