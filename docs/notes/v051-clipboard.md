# The clipboard in v0.5.1 (T1.4)

Every yank and every selection made by dragging the mouse goes to the clipboard of the screen where a key was pressed
last. No external program, no option, one path. When 'clipboard' is set, to any value, yanks, deletes, puts and the mouse
do what they do in nvim 0.12.6 with that value, on the same path. With `--clean`, `-u NONE`, a `g:clipboard` or an own
provider the clipboard is the one of nvim 0.12.6.

## What happens while 'clipboard' is not set

| Keys | Result |
| --- | --- |
| `y`, `yy`, `:yank` | the text is in `""`, `"0` and the clipboard |
| `""y` | in `""` and `"0` only: a register was named |
| `"ay` | in `"a` only |
| `"+y`, `"*y`, `setreg('+', …)` | the clipboard, the selection of X11 and Wayland |
| dragging the mouse | the clipboard. No register changes and the selection stays, so `p` over it still puts the last yank |
| `d`, `x`, `c`, `s` | never the clipboard |
| `p`, `P`, `gp`, `gP`, `]p` | what was copied last, inside or outside: own unnamed register unless the current screen reported an external clipboard change since the last unnamed write (or had clipboard text at startup). With no answer in 200 ms or an empty clipboard, falls back to the own register. Without a change notice nothing is asked |
| `"+p` | what is in the clipboard now, wherever it was copied. Text that came from rvim keeps its type (line, block) |
| `""p`, `:put`, `CTRL-R "`, `getreg()`, `:normal p`, `feedkeys(..., 'x')`, `nvim_put` | always the editor's own register, as in nvim. User mappings ending in `p` count as typed, and `.` repeats the same put |
| OSC 52 from a program in a `:terminal` | the clipboard, as a yank |

`p` asks a clipboard only when a screen reported an outside copy.

## When 'clipboard' is set

`shared_by_default()` in `crates/edit/src/input/clipboard.rs` decides: it is false once the option was given a value
(`clipboard_given`), and the table above ends there. Then nvim's rules for `cb_flags` hold, in the same function that
asks a provider, and only the way to the clipboard is the one of the screen. An empty value is a value: whoever sets it
wants registers and clipboard apart. After `:set clipboard&` and `:set all&` the table above holds again; `was_set` of
`nvim_get_option_info2()` stays true, as in nvim.

| 'clipboard' | Yank, `d`, `x`, `c`, `s` | `p`, `:put` | Drag of the mouse |
| --- | --- | --- | --- |
| `unnamedplus` | `"+` | `"+` | nothing |
| `unnamed` | `"*` | `"*` | nothing |
| both | `"+` and `"*` | `"+` | nothing |
| empty | nothing | the own register | nothing |

A put that did not name the register is a different question to the screen than `"+p` (`named` is false in
`clipboard_get`). The answer has to come without asking anyone: a terminal over SSH is not asked, because it may ask its
user or never answer, and the own text is put without a message. In a local herdr, a copy reaches the clipboard of the
machine a moment later; until then the screen answers with what it sent (`on_its_way`), so `ddp` puts the deleted line.

## Before

`y` → `clipboard_set()` (only with 'clipboard' or `"+`) → `provider#clipboard#Call()` in Vim script → `pbcopy`, `xclip` or
`vim.ui.clipboard.osc52` → `nvim_ui_send()`, which writes to every attached terminal and to no other screen. `p` with
`unnamedplus` ran `pbpaste` or waited up to 10 s for the terminal.

## Now

```text
registers (crates/edit)        copy(): remembers the register      paste(): asks, waits for the answer
      │                                                                 ▲
reovim_base::clipboard_screens   which screen: last key, takes part?    │ nvim_ui_term_event("clipboard", [id, text, why])
      │ clipboard_set, clipboard_get                                    │
screen (crates/ui/src/tui/clipboard.rs) ── this machine: crates/clipboard, on a thread
                                        └─ remote: OSC 52, long ones on a thread
```

**Which screen.** `nvim_input` and `nvim_input_mouse` say which channel a key came from. The screen of that channel gets
the events. When it is gone, the oldest attached one does.

**Screens that are not terminals.** A screen takes part with the UI option `rvim_clipboard`. It gets
`["clipboard_set", [selection, text, regtype]]` and `["clipboard_get", [selection, id, named]]`, and answers the second with
`nvim_ui_term_event("clipboard", [id, text, nil])`, or `[id, nil, reason]`. `selection` is `clipboard` or `primary`.
With id 0: `[0, nil, "changed"]` tells the editor that the clipboard on this screen changed outside of rvim (sent on
the same stream before any key that follows it, and at startup when the clipboard already has text); any other
`[0, nil, reason]` is a warning message for the user. A screen without the option (nvim's own TUI, a GUI of today)
leaves the clipboard to the provider, as before.

**Detecting outside copies.** A terminal screen whose machine clipboard is local (`Route::System`, or a local herdr
pane) checks whether the clipboard changed before sending keys (at most once every 100 ms) and on focus gain, and once
after startup (100 ms after TUI start, on the worker thread, so startup never blocks and the key path never loads
AppKit; registers from ShaDa are older than pre-existing clipboard text). Looks never read clipboard text — only
metadata, so macOS 15.4+ never prompts for pasteboard permission: `NSPasteboard.changeCount` + `availableTypeFromArray`
on macOS (serialized with one `Mutex`, taken with `try_lock` on the key path; measured ~15 µs/look across 1,000
iterations on a named test pasteboard, well under 100 µs), `GetClipboardSequenceNumber` + `CF_UNICODETEXT` availability on Windows, holder-process exit or X11 `CLIPBOARD` owner on Linux, and file metadata in
the test folder. Where copies go out through OSC 52 on a local terminal (`maybe_here`, such as local herdr), every
change within 1 s after our last send is treated as the terminal's delayed write-back; no look runs in that second, and
a timer at the end of it takes the new count as the baseline (restarted on each send). When a plain `p` times out after
200 ms or gets an empty clipboard, that screen's flag is cleared until the next change notice so subsequent `p` presses
do not wait again. A terminal over SSH never sends a change notice, so plain `p` uses the editor's own register there.

**This machine or the terminal.** The screen decides, from its own environment: `SSH_CONNECTION`, `SSH_CLIENT`, `SSH_TTY`
or `HERDR_ENV=1` mean the terminal, and so does a machine without a clipboard (Linux without a display). A herdr server
can be older than the connection that looks at it, so its panes always use the terminal.

**When it is sent.** When the editor waits for the next key, before a paste, on suspend and at the end. A macro with a
thousand yanks copies once.

**No double send.** Three cases, each settled where it can be known:

1. `g:clipboard` is set (and not `v:false`): the provider keeps everything, 'clipboard' included, and rvim adds nothing.
2. `g:loaded_clipboard_provider` is set but `provider#clipboard#Executable()` does not exist: somebody else's provider, the
   same.
3. A script writes OSC 52 by itself, usually from `TextYankPost`. rvim sees it in `nvim_ui_send()` and in what goes to
   `v:stderr`. The copy still waits at that moment, so it is dropped when a script wrote to the same selection since. This
   holds for `vim.schedule()` too, because events run before the copy is sent. A script that opens `/dev/tty` by itself is
   not seen; the clipboard then gets the same text twice.

**Too large.** No terminal says that it dropped a text. The limits below are from the sources of each program. Over
the limit nothing is sent and a message says how large the text is and what the terminal takes. A terminal that is not
known gets the text, with a message above 192 KB.

| Terminal | Takes | From |
| --- | --- | --- |
| herdr 0.9.5 | 192 KB of text | `MAX_CLIPBOARD_BYTES` |
| tmux 3.6 | 1 MB of base64, 768 KB of text | `INPUT_BUF_DEFAULT_SIZE` |
| Ghostty 1.4 | 8 MB of base64, 6 MB of text | `MAX_ALLOCATING_BUF` |

Inside each other, the smallest one counts. In a local herdr a larger text goes to the clipboard of the machine, and the
message says that it is only there.

**Input never waits.** The clipboard of a machine is used on a thread of the screen's process. A sequence over 4 KB is
written by a thread, and the output of the editor queues behind it. Only `"+p` waits: 1 s, then with a message up to 10 s,
and CTRL-C ends it. A terminal that did not answer is not asked again until it does.
Without an answer `"+p` puts the last yank, as nvim does when its provider fails, and a message says so. The register `"+`
keeps what this editor copied there last: it was emptied before the question, so that `"+yy` and `"+p` put nothing in a
terminal that does not answer.

**At the end.** The editor closes the channel of a screen when it ends, and with it goes what the screen did not read
yet. It therefore waits until the screen that got the last copy has all of it, up to 2 s. Then the process of the screen
waits up to 1 s for its clipboard. On X11 and Wayland the text belongs to a living program: a small process of the same
binary holds it until something else is copied.

## Limits

- tmux passes OSC 52 from a program on only with `set -g set-clipboard on`. The default `external` drops it, and nothing
  tells rvim.
- herdr never tells what is in the clipboard. `"+p` in a local herdr reads the clipboard of the machine; over SSH it
  puts the last yank and says so. Paste with the key of the terminal there.
- A double click selects a word and copies nothing; only a drag does.

## Tests

`tests/clipboard_screens.py`, in `make test`. The real clipboard is never used: `__RVIM_TEST_CLIPBOARD` names a directory
that takes its place, and the Makefile and `tests/_editor_env.py` set it for every test. With each value of 'clipboard',
46 sequences of keys give the same text, registers and clipboards as nvim 0.12.6, and so do mappings that delete into the
black hole register.
