# v0.5.0.1 T2.1: tree-sitter in the workers

The main thread takes keys, changes the text and draws. The workers of `reovim_base::worker_pool` parse, and highlight
the rows that are not on the screen yet. They read a `BufferSnapshot` (0.02 ms for 60,000 lines), so no text is copied.
All results equal those of nvim 0.12.6; what a worker prepares is only there earlier.

**Parses** (`crates/lua/src/lua/treesitter_async.rs`). Each parse is a job of the pool, `Interactive` for a buffer in a
window and `Background` for the others, so buffers are parsed side by side. An edit cancels the token of the job, and the
parse stops at its next look at it. A result counts when the buffer still has the text of the snapshot (`ParsedText`). A
parse that used up its budget goes back to the main thread with its parser and its text, and goes on from there. Where
`BufferSnapshot::of()` gives none (16 MiB and more, or in the middle of a change) the text is copied as in v0.5.0.

**After an edit** the parse gets 3 ms in the main thread, as in nvim: what is done by then is drawn at once, and nothing
flickers. What takes longer goes to a worker instead of further slices of the main thread. When the last parse of a region
did not fit into the 3 ms, the next goes to a worker at once and the main thread waits 1 ms for it at most; a parse of
less than 3 ms in the worker ends that.

**The search for embedded languages** of a query with `injection.combined`, as Markdown has, goes over the whole text after
each edit, 17 to 40 ms for 60,000 lines. From 2,000 lines on a worker does it on the snapshot. The queries with a
predicate or a directive in Lua stay in the main thread.

**Embedded languages** (`treesitter_regions.rs`). nvim parses all regions on the screen again whenever their number
changes, so with each line that is scrolled. The tree of a region that is parsed from its start depends on its language,
its ranges and the text alone. So the trees are kept for the text they are of, at most 4,096 for a buffer, and the parser
takes a copy where nvim parses. 32 regions or 16 KiB of them are parsed in the workers side by side.

**Rows ahead** (`treesitter_ahead.rs`). 100 rows above and below the screen are prepared, again when fewer than 50 are
left, and 50 ms after the last change of the text. A second `LanguageTree` that shares the tree of the root finds and
parses the regions there; the one that plugins see has only what nvim has. A worker then makes the rows of the cache that
a redraw reads. What drops rows from that cache also cancels those on the way. The rows on the screen are always drawn in
the redraw itself, from the cache or from the query.

**Queries with Lua** (a predicate or directive that somebody added, `iter_captures` or `nvim_buf_set_extmark` replaced)
have no plan in Rust. They stay in the main thread, and nothing is prepared for them.

**`conceal`, `conceal_lines`, `url` and `#offset!`** are part of the plan now, so Markdown and help files have the cache
and the rows ahead too.

**Ownership.** A query is an `Arc`: the garbage collector of Lua takes one owner away, and a worker that runs keeps the
query. `disable_capture()` and `disable_pattern()` write to a query; they cancel its jobs first and wait until no cursor
of another thread runs. Why parsers, trees, queries and cursors may move between threads is written at the `unsafe impl`
in `crates/core/src/ffi/treesitter.rs`, with what was looked at in the sources of tree-sitter.

**One CPU.** The pool has one worker. The parses are the same work as before and the main thread goes before them.

**Dead trees.** All of them go to the `ts-tree-reaper` thread, whatever their size. Before, the garbage collector of Lua
freed one of 100,000 nodes and more in the main thread, 25 to 50 ms for 60,000 lines and so the longest wait of a key; now
the collection takes 2 ms. The reason for that limit was a parse in the main thread that uses the memory again; long parses
are in the workers now. After opening and wiping 60,000 lines three times, and after 200 keys in them, the footprint is as
in v0.5.0 (at most 330 MB). A parse in a worker beside the reaper takes 528 ms and not 520.

**What still holds the main thread.** While keys come faster than a parse of the whole text ends, each cancels it, and the
text keeps the highlights of the tree before, as in nvim.

**Tests:** `tests/ts_parse_pool_parity.py` (order of parses, edits and deletion during a parse, forced GC),
`tests/ts_lookahead_hl_parity.py` (random screens against nvim, and that the rows are really there),
`tests/treesitter_large_tree_delete_verify.py` (what a collection takes with a dead tree), and the unit tests of the plan.
