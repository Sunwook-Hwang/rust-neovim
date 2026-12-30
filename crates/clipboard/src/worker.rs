//! The thread that asks the clipboard, so that nothing else has to wait for it.
use crate::{Clipboard, Selection, open};
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

type Failed = Box<dyn FnOnce(String) + Send>;
type Got = Box<dyn FnOnce(Result<Option<String>, String>) + Send>;

enum Job {
    Write(Selection, String, Failed),
    Read(Selection, Got),
    /// Ends the thread, which says when all before it is done.
    End(Sender<()>),
}

/// Starts its thread with the first job.
#[derive(Default)]
pub struct Worker(Option<Sender<Job>>);

impl Worker {
    fn ask(&mut self, job: Job) {
        let jobs = self.0.get_or_insert_with(|| {
            let (sender, jobs) = channel();
            // Without the thread the receiver is gone, and the job says so below.
            let _ = thread::Builder::new()
                .name("rvim-clipboard".into())
                .spawn(move || run(&jobs, open));
            sender
        });
        if let Err(refused) = jobs.send(job) {
            let error = || "no thread for it".to_owned();
            match refused.0 {
                Job::Write(_, _, failed) => failed(error()),
                Job::Read(_, got) => got(Err(error())),
                Job::End(_) => {}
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

    /// Waits until everything asked for is done, but not longer than `limit`: before the process ends.
    pub fn finish(&mut self, limit: Duration) {
        if let Some(jobs) = self.0.take() {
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
        .take_while(|job| !matches!(job, Job::Read(..)))
        .any(|job| matches!(job, Job::Write(other, ..) if *other == selection))
}

fn run(jobs: &Receiver<Job>, open: impl FnOnce() -> Box<dyn Clipboard>) {
    let mut clipboard = open();
    let mut waiting = VecDeque::new();
    while let Some(job) = waiting.pop_front().or_else(|| jobs.recv().ok()) {
        waiting.extend(jobs.try_iter());
        match job {
            Job::Write(selection, text, failed) => {
                if !is_replaced(selection, &waiting)
                    && let Err(error) = clipboard.write(selection, &text)
                {
                    failed(error);
                }
            }
            Job::Read(selection, got) => got(clipboard.read(selection)),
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
    use std::sync::{Arc, Mutex};

    struct Fake(Arc<Mutex<Vec<String>>>, Option<String>);

    impl Clipboard for Fake {
        fn write(&mut self, _: Selection, text: &str) -> Result<(), String> {
            if text == "bad" {
                return Err("refused".into());
            }
            self.0.lock().unwrap().push(text.to_owned());
            self.1 = Some(text.to_owned());
            Ok(())
        }

        fn read(&mut self, _: Selection) -> Result<Option<String>, String> {
            Ok(self.1.clone())
        }
    }

    #[test]
    fn jobs_run_in_order_and_a_replaced_write_is_left_out() {
        let (sender, jobs) = channel();
        let (written, read) = (Arc::default(), Arc::new(Mutex::new(Vec::new())));
        let write = |text: &str| {
            let read = Arc::clone(&read);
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
        let fake = Fake(Arc::clone(&written), None);
        run(&jobs, || Box::new(fake));
        wait.recv().unwrap();
        assert_eq!(*written.lock().unwrap(), ["two", "three"]);
        let read: Vec<_> = read.lock().unwrap().clone();
        assert_eq!(
            read,
            ["two", "three", "refused"].map(|text| Some(text.to_owned()))
        );
    }
}
