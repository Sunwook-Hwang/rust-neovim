# Changes of a file from outside, in the open buffer at once (v0.5.1, T1.2)

What another program writes to a file appears in its buffer line by line. Marks, extmarks, folds, the cursor and the views
stay on their lines, and the undo history stays. A buffer with own edits is never changed: the conflict is shown.

On by default. `noautoread` (global or for the buffer), `--clean` and `-u NONE` behave like nvim 0.12.6: nothing below runs.

## The base

Each buffer that was read from its file has a **base**: the text that buffer and file last had in common, a
`BufferSnapshot` (it shares the pages of the buffer) or the decoded bytes of the file. It is kept with its size and with
the times that `:w` and `:checktime` compare. (`b_mtime_read` alone is not enough: nvim sets it to the time of the file
as it is when the swap file is made, so that `:w` overwrites what came before that without a question.)

| What happens | Base |
| --- | --- |
| the file was read (`:e`, `:e!`, a full reload), or the whole buffer was written to it | the text of the buffer now |
| a change from outside was applied, or the file has the text of the buffer | the text of the file |
| the user kept their own text in a conflict, or merged | the text of the file; the buffer counts as modified |
| undo, redo, any edit | does not move |
| the buffer is unloaded, or gets another name | dropped, with its watch |

When the base moves, every step in the undo tree counts as "modified" (`u_unchanged()`), so that no undo or redo can make a
buffer `nomodified` whose text is not that of the file. `u` after a change from outside gives the text before it, modified.

## The states

`crates/storage/src/live/state.rs`: a value without editor, clock or file system. It gets what happened and says the next step.

| Shown | The file has | Buffer | Step |
| --- | --- | --- | --- |
| nothing | the base | any | nothing; only the times are taken over |
| any | the text of the buffer | any | in step: the base moves, `nomodified` |
| any | another text | not modified and equal to the base | apply the lines |
| any | another text | modified, or `nomodified` with another text than the base | conflict: shown, the buffer stays |
| conflict | the base again | any | the display goes |
| any | nothing, the file is gone | any | gone: shown, the buffer stays |

## From the event to the screen

1. **Watch** (`crates/ui/src/live_files/watch.rs`). On Linux and Windows one watch for each folder with an open file, also
   of hidden buffers. An event with the name of the file, or without a name, asks for a look. On macOS each file has a
   watch of its own (kqueue), up to 64 of them, and folders have none: their events come from `fseventsd`, which can be
   seconds late, and ending such a watch keeps the main thread waiting for it (20 ms to 2 s, in nvim too). When another file takes the place of the watched one, its watch is
   renewed and the times are compared once more. libuv gives such a watch to the system only when it waits for events the
   next time, so what is written until then has no event: the times are compared again after that wait. What has no watch has its times compared every 0.5 s in a worker: a file
   that is not there yet, a link on macOS, more than 64 files; every 2 s on file systems of other computers. The watch
   starts 20 ms after the read and then compares the times, so nothing in between is missed.
2. **Stable read**, in a worker. The file is opened, `fstat`, read, `fstat`, and the name is looked up again. Only the same
   size, time and inode count; else it is read again after 20 ms. One look for a buffer at a time; an event during a look
   asks for another one after it.
3. **Diff**, in the same job: the bytes become lines, are compared with the base and with a snapshot of the buffer, and
   `xdiff` gives the hunks. The job proves its hunks: the old lines with the hunks applied are the new lines.
4. **Decision**, on the main thread, by the state above. A file that shrank, is gone, ends inside a UTF-8 character or
   changed its format can be one that is being written: such a version counts only after 600 ms without another one. A file that only gets
   shorter, again and again, is shown as it is after 900 ms: else a program that writes all the time would never be seen.
5. **Apply**, on the main thread, from the last hunk to the first, with the undo entry, marks, extmarks, folds and
   `on_lines` of each hunk only. It waits while a command line is open, an operator waits for its motion, a macro runs or a
   script holds the text (looked at again every 25 ms).
6. **Check**, in a worker: a new snapshot against the bytes that were read. If they differ, the whole file is read again,
   the history kept, and it goes to the log with the first line and byte that differ, but not with the text
   (`vim.rvim.live.status().repaired` counts it).

`:checktime` and the checks of nvim (focus, after a shell command) do 2 to 5 at once on the main thread. Whoever comes first
applies the change; the other one finds nothing to do. So a configuration that watches by itself still gets one change.

A configuration that watches folders itself has that wait on macOS. It should step aside where the editor does the work:

```lua
local live = vim.rvim and vim.rvim.live
if live and live.status(buf) then return end
```

That is right already in `BufReadPost`, `BufNewFile` and `BufWritePost`, and false in nvim, with `noautoread` and for a buffer
that is not followed.

## When something changes in between

| Between | Then |
| --- | --- |
| the buffer is edited during a look (changedtick) | the hunks are dropped and it is looked again; after 5 times with own edits it is a conflict |
| the file is written, read or renamed by the editor during a look | the look is dropped (the state has a version) |
| the file changes after the read | an event comes, and asks for the next look. Until then `:w` asks as always, because `b_mtime_read` has the time of what was read |
| apply has to wait and the buffer changes | looked at again |
| the user edits or undoes during a conflict | looked at again within 250 ms: the texts may be equal now, or the buffer unmodified |
| the editor stands still after an error or a warning (`msg_delay`, as nvim does after W10) | applied when that ends, 1.0 s at most after its message |
| `autoread` goes off, the buffer is unloaded or renamed | nothing is applied |

## What else

- **No byte or one empty line.** The buffer looks the same, but has no line at all in the first case, and `:w` writes another
  file. Such a change is applied too.
- **A file that cannot be read now**, for example because too many files are open, is tried again every 0.5 s.
- **Undo.** A change from outside is one step. When nothing changed the buffer since the last one, it joins that step (up to
  1,000 entries). Only changed lines are saved, whatever `undoreload` says. `undofile` is written 1 s after the last change
  and when the buffer is unloaded.
- **Full reload**, by nvim's own code and with the history kept: `binary`, a new encoding or line ending, more than 256 MiB
  when `:checktime` finds it. Encodings other than UTF-8 are read by nvim's reader into a hidden buffer and then applied by line.
- **A version that cannot be decoded**, such as one that stays cut in the middle of a letter for more than 0.6 s, is read once
  like nvim does it, which sets `readonly`. The next version that can be decoded takes that back; what the user set stays.
- **16 MiB and more.** There is no snapshot: the lines are copied when the file changed, and there is no base to merge with.
- **Events.** `FileChangedShellPost` after each change, as for `autoread` today. `FileChangedShell` with `v:fcs_choice` for a
  conflict and a file that is gone. No `BufReadPost`, `BufRead` or `FileType`, except with a full reload.
- **The display.** A text at the right of the first line of each window, a message, and `b:rvim_file` (`conflict` or `gone`)
  for a status line. `:RvimConflict` offers: keep mine, take the file, merge both, compare. Nothing is merged unasked. The
  merge has the marks of Git where both changed the same lines. `vim.rvim.live` has the same for scripts (`:help rvim-live`).
