# T4.0: the link to AI sessions

`vim.rvim.sessions`, all of it Lua, no change in a crate. Help: `runtime/doc/rvim_sessions.txt`.

| File in `runtime/lua/vim/rvim/` | |
| --- | --- |
| `sessions.lua` | the API: which project, which session, may it be sent now, what the user has to decide |
| `_herdr.lua` | panes of herdr, through its command line |
| `_terminal.lua` | `:terminal` buffers, and the hooks for Claude Code |
| `_queue.lua` | the batches on the disk, and that each is sent once |
| `_io.lua` | processes and files from coroutines (`vim._async`), so that nothing waits |

`_init_packages.lua` loads `sessions.lua` when `vim.rvim.sessions` is first used, the same entry as the one of T4.1.

## Once
`<batch>.json` has the text, `<batch>.<n>` is the n-th attempt. The file of an attempt is created with `O_EXCL` and is on the disk before anything is sent, and its result is added after it. So two editors cannot send the same batch, and an attempt without a result "may have arrived": the user is asked. Only the errors with which herdr 0.9.5 says that it typed nothing count as "not sent" (`agent_blocked`, `agent_not_found`, `agent_not_ready`, ...). `agent_prompt_failed`, a timeout and a herdr that was killed do not.

## The same session
Before the attempt is created and once more after it, right before the sending, the session is looked for again: same terminal (the pane number changes when a pane is moved), same tool, same conversation if it is known, else same process. herdr reports a conversation only with its integration for the tool; `herdr pane process-info` gives the process. Another conversation in the same process is one that the user began there (`/clear`): the user is asked.

After a sending the state "waiting" counts only when herdr or the hooks have reported a change, or after 5 seconds. Else a second batch would go to an agent that began to work a moment ago.

## States
- herdr: `agent list`. After that one `herdr agent wait` runs until the state is another one, instead of a look every second. It ends with the editor, or by itself after 10 minutes, and is then started again.
- Claude Code in `:terminal`: hooks in `--settings` on its command line write one word for each step to a file in the temporary folder of the editor. They print nothing, so nothing of them gets into the conversation.
- Codex in `:terminal`: unknown. It runs hooks only after the user trusts them in `/hooks`, which writes to its settings, and the option that skips this would also run hooks that the user did not trust.
- In a `:terminal` only the foreground process counts (`ps`), so that a text is never typed into a shell.

## Choices
- The queue does not go out by itself when the session is ready. The event `RvimSession` tells it; the user interface may call `flush()` when the user presses the key. This is the strict reading of "sending is always pressed by the user".
- The text that stands for a long batch is Korean, like the example in the plan. It has `cd <root> &&`, because an agent in another worktree would read the comments of that worktree.
- 24000 bytes: a command line on Windows has 32767 characters.
- A text that begins with `/` or `!` is refused: Claude Code takes it for a command.
- herdr 0.9 is known. Another version is used only if its help still shows `agent prompt <TARGET> <TEXT>`.

## Not tested with the real programs
Every program in the test is a fake one. Only a real session can show:
- that `herdr agent prompt` with several lines arrives in Claude Code, Codex and agy as one message, and `agent wait`, `pane process-info`, `pane split` and `agent start` as a whole. Their answers are written after the source of herdr 0.9.5; only the one of `agent list` was compared with a real herdr;
- that Claude Code 2.1.358 takes the hooks from `--settings` beside those of the user, and when it sends each of them;
- that 150 ms between the paste and Enter are enough for each tool in `:terminal`;
- whether a message of `codex queue` appears in a Codex screen that is open, and its exit codes;
- `claude --session-id`, `--resume`, `codex resume` and `agy --conversation` themselves.

## Tests
`tests/rvim_sessions_verify.py`.
