# T4.1: the comment store and where the code of a comment is

## Where it lives
- `crates/review` (`reovim-review`), a crate of its own without `unsafe` and without dependencies, not even on another crate of rvim. It gets a `Context` (the environment, taken in the main thread) and plain values, so any thread and `rvim --comments` can use it. Its tests need no editor.
- `crates/lua/src/lua/rvim_review.rs` turns Lua tables into these values and back: `vim.rvim.review.call`, `start` (in a thread) and `take`. A new operation needs no change there.
- `runtime/lua/vim/rvim/comments.lua` is the public API. It has the part that needs buffers: the marks. `_init_packages.lua` loads it at the first use of `vim.rvim.comments`.
- `rvim --comments` ends in `startup/entry.rs` before anything of the editor is started.

## The file
`$XDG_STATE_HOME/rvim/comments/<name>-<hash of the root>.log`, 0600 in a folder with 0700. Not `stdpath('state')`: `$NVIM_APPNAME` chooses a configuration, and the terminal of an agent may not have it.

One line for each change: a checksum, then the fields. Writers take a lock on a file beside it (on Windows a locked file cannot be read), read the records, decide, and append. So the numbers of comments and batches are never given twice. A half line fails its checksum; the next writer ends it with a newline first. Readers do not wait. A writer that finds the lock held for 2 s gives up with an error, so a stopped process cannot freeze an editor.

## Where the code is
1. Marks in a loaded buffer. Two for the start and two for the end, with both gravities: replaced lines leave one of each pair in place and inserted lines move one, and the marks alone do not tell which happened. The text does: a pair around the same text wins. After a reload (`on_reload`) the marks are thrown away, because they keep their line numbers and not their text.
2. The only copy of the code in the text.
3. Of several copies the only one with the same three lines before and after it.
4. What is now between these lines, if both groups are in the file once and at least one line of each is not blank: this is the comment whose code was changed while nothing was open.
5. A file that is gone: the commit that removed it, or the untracked and added files against `HEAD`, with Git's own rename detection. Two new names are none. The index and the objects for this are temporary and in the state folder.

Else the position is lost. The place is written down when a buffer is written or unloaded without changes, when comments are sent, and by `locate`.

"Changed" is not stored. It follows from the code when the comment was sent and the code as it was seen last, so undoing the change undoes the state.

## Limits
- A file that is not loaded and not UTF-8 is searched as bytes: code with other letters than ASCII is lost until the file is loaded.
- `rvim --comments` shows drafts too, with their state.
- An answer of an agent cannot resolve a comment; `rvim --comments` has no such command.

## Tests
The tests of the crate, and `tests/rvim_comments_verify.py`.
