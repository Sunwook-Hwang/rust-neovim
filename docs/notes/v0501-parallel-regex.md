# v0.5.0.1 T2.3: regular expressions matched by all CPUs

`/`, `?`, `n`, `search()`, searchcount(), `:g`, `:v`, `:s` and `:vimgrep` with a pattern that is not plain text find
their matches ahead, in several threads, on a `BufferSnapshot`. Plain text had `parallel_search.rs` for that already.

**The compiled pattern does not change.** `Compiled` (`crates/text/src/regex_engine/program.rs`) is `Send + Sync` and in
an `Arc`. What an execution writes is in a `Room`, one for each thread: the mark that the pattern is in use, the list
that each state of the NFA was added to, the last list number. The statics that both engines kept their state in while
they ran are fields of `Rex` and of the stack of the backtracking engine now.

**What a match asks of the editor.** `held.rs` runs a pattern in a text that nobody changes. Every place in the engines
that looks at the cursor, the Visual area, a mark, the cells of a window or the groups of a syntax item, or that gives a
message, asks `Rex::may_ask_editor` first. In a held text that says no and the match has no result (`NoResult`). So the
answer does not depend on a list being complete. The list, `Asks`, comes from the states or nodes of the compiled
program and only saves the work: such a pattern is not given to threads at all. The test
`the_scan_finds_all_that_asks_the_editor` runs every kind of item of `:help pattern-overview` with both engines and
compares the two. A match that the automatic engine gives up, one that needs too much memory and one that changes how
much of a required text is compared have no result either, so the other engine, the message and the change come when
nvim has them.

**The commands stay as they are.** `Ahead` (`crates/core/src/search/ahead.rs`) stands between a command and
`MultiMatch::find`. The main thread alone replaces text, moves the cursor and gives messages, in its order. The rule is
that no command is slower than without `Ahead`, whatever the pattern, the options and the load of the machine:

- **Alone at first, and as long as matching is cheap.** The command goes from line to line itself and times the matches of
  one line in 17, or in 127 and later 1021 while they cost little: prime numbers, because a text often has a match in every
  second, fifth or tenth line. All other lines cost one comparison. Workers begin when a line costs 200 ns or more, the
  command has taken 1 ms, and the lines that are left take 0.5 ms or more. The snapshot is made when it costs at most 1/32
  of the time so far. Plain text costs 30 to 60 ns a line, less than a result that has to be looked up and compared, and
  stays alone. One timed line that looks very long is not believed: the thread may have lost its CPU. With a limit of 100 ns
  such lines, one after the other, were enough to begin workers for `:%s` of plain text: 24 ms in place of 18.
- **Never waiting.** The workers of the shared pool do pieces of about 0.3 ms in their order (`Pieces` in
  `crates/base/src/worker_pool/pieces.rs`). Where the command comes to a piece that nobody has begun, it takes it and
  matches its lines in the buffer, as if alone. Where a worker is still at the piece, it does the next free piece
  meanwhile, once. If the result is not there then, it matches these lines itself too and looks for the result every 2 us.
  So a worker that has lost its CPU costs nothing but its own piece.
- **What may be in vain stays small.** A search can end at the next line. There a piece takes at most 1/32 of the time so
  far, and the workers have as much work as all do in half that time. The other commands visit all lines and have 200 ms of
  work in a batch. The next batch begins when half of the last one is used, with the cost that the last one had.

A piece whose lines take 16 times what was expected ends early, and what is left of it becomes a batch of its own when the
command gets there; the pieces behind rest meanwhile. CTRL-C, the time limit and typed keys are looked at by the commands
as before, and every 0.3 ms while a search passes over lines that are known.

The first version divided a batch over threads and waited for all of them. `:%s/sub_target_old/sub_target_new/g` with
'ignorecase' in 300,000 lines took 22 ms instead of 17 in v0.5.0, and 28 to 34 ms on a busy machine: a line cost 40 ns to
match and as much to look up, and a third of the time the main thread waited for threads that had no CPU.

**When a result holds.** It was made from the pattern, the options and the lines the match read. The pattern and the
options are compared at every use. The lines are the same as long as `text_generation()` is. Otherwise the lines of this
result are compared with the buffer, up to 8 of them; what is not the same is matched in the buffer. A command changes
only what is above the line it is at, so lines are counted from the end of the buffer, and a program that asks for line
numbers is matched in the buffer once these have shifted. After 64 changed lines in a row there is a new snapshot, after
four times as long as before.

**Not in threads:** patterns with `\%#`, `\%V`, marks, `\%v` and `\z`; buffers of 16 MiB and more and unloaded ones
(they have no snapshot); a text with bytes that `++bad=drop` left; 'casemap' without "internal"; one CPU. A single line
that takes more than 2,000,000 steps is matched by the main thread, where CTRL-C ends it.

**Threads.** `RVIM_SEARCH_THREADS` sets the size of the pool for tests and measurements, as for `parallel_search`.

TODO before the merge: the way described above was not compiled or measured yet. The costs of a line in it are estimates,
and the numbers from here on are those of the first version.

**Numbers** (Mac mini, medians of 7 pairs against v0.5.0, 4 threads, 300,000 lines of code, ms):

| pattern | search | `:g` | `:s///n` | `:s` | count all |
|---|---|---|---|---|---|
| nearly no match, NFA | 514 → 160, 3.2x | 492 → 159, 3.1x | 492 → 157, 3.2x | 493 → 157, 3.1x | 492 → 157, 3.2x |
| back reference, old engine | - | 368 → 135, 2.7x | 395 → 127, 3.1x | 407 → 152, 2.7x | 443 → 132, 3.3x |
| some matches | - | 103 → 46, 2.2x | 98 → 39, 2.5x | 101 → 56, 1.9x | 114 → 39, 2.9x |
| a match in each line | - | 186 → 136, 1.4x | 92 → 44, 2.1x | 122 → 87, 1.4x | 181 → 54, 3.4x |
| over two lines | - | 33 → 18, 1.9x | 33 → 17, 1.9x | 34 → 30, 1.1x | 19 → 20, 1.0x |

`:vimgrep` in 60,000 lines: 100 → 36 (2.9x), 194 → 142 (1.4x), 57 → 42 (1.3x), 450 → 453 (1.0x) with a match in each
line. A key behind `n` with one match in 300,000 lines waits 330 ms instead of 951, the next time 161 instead of 471.

With one thread, 60,000 lines: patterns of the NFA with nearly no match take about 3 % longer (100 -> 103 ms), though
with 4 % fewer instructions, probably because the marks of the states are in memory of their own. The old engine and dense matches
take 1 to 3 % less. Small buffers and `n` next to the match: within 3 %.

**Where it gains little, matching is not the larger part:** `:vimgrep` with many matches adds quickfix entries, about 7 us
each in 60,000 lines and 45 us in 300,000; `:g` runs its command for each marked line; `:s` replaces and stores the line.
The count of matches over two lines takes 60 ns a line in both, and nothing is gained; why was not examined.

**Tests:** `crates/expr/tests/regex_held.rs`, `tests/v0501_parallel_regex_parity.py` (every command with
33 patterns and both engines, options, changes while the command runs, limits, CTRL-C; with 4 threads and with 1, against
nvim 0.12.6).
