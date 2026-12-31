# v0.5.0.1 T0.2: the shared worker pool

`crates/base/src/worker_pool.rs`, for tree-sitter parses, regex matching over a snapshot, the postprocessing of LSP
answers and xdiff. No existing worker uses it yet.

**Jobs.** `pool().submit(lane, &token, work, done)`. `work` owns its data and runs in a worker, `done` gets the result
(or the payload of a panic) in the same worker. It stores the result or hands it to the main loop, for example with
`loop_state::schedule_fast`; `base` knows no loop. A job whose token is cancelled before it starts runs neither, one that
is cancelled while it runs has no `done`. The next `submit` drops the cancelled jobs that wait, so that a burst of edits
does not keep a snapshot for each key.

**Lanes.** `Interactive` goes before all that waits in `Background`. `Background` never takes the last worker, so an
interactive job does not wait for the end of a long background job. With one CPU there is one worker for both lanes; a
long background job there has to do a piece and submit the rest.

**Threads.** One less than the CPUs, 2 to 7, and 1 with one CPU. Each starts with the first job that finds no idle
worker; before the first job the pool is an empty cell. Without any thread from the system the jobs run in place.

**Priority.** A worker runs one small step below the main thread (`run_below_main_thread()`: on macOS `QOS_CLASS_DEFAULT`
with -2, on Linux a nice value 2 higher, elsewhere nothing). Without it the main thread sometimes waited for a CPU while
the workers had them: with six buffers that parse, 10 CPUs and a load of 11, the longest key took 12 ms, and 3 ms with it
(v0.5.0: 4 ms). `QOS_CLASS_UTILITY` is no choice: beside ten busy programs a parse of 0.6 s took 10 s, because those go
before it too. The Linux value is not measured.

**Ahead of the use.** `Pieces::new(pool, count, work)` has the workers do `work(0)`, `work(1)` and so on, and keeps the
results. The one who wants them, a search for example, never waits: `get` tells whether a result is there, `take` takes a
piece that nobody has begun away from the workers, and `help` does another piece while a worker is at the one that is
wanted. Workers of the pool run below the main thread, so on a busy machine a piece that takes 0.3 ms can take 10 ms; who
waits for that is slower than without workers. Waking one worker is all that the caller pays, it wakes the next. A panic in
a piece ends the work, and the caller goes on without. With one CPU nobody should use it. The workers have 8 MiB of stack,
as the main thread has: a regular expression recurses up to 5000 deep.

The first version had `map` instead, which divided the items over threads of `std::thread::scope` and waited for all. That
is what made `:s` slower than in v0.5.0 (see `v0501-parallel-regex.md`), and it is gone.

**Exit.** `exit_process` cancels all jobs and waits up to 50 ms for those that run. One that looks at no token does not
hold the exit up.

**Tests:** `crates/base/src/worker_pool_tests.rs`, in `make test` with the unit tests of `reovim-base`.
