#!/usr/bin/env python3
"""Code that runs while a file is opened, checked or written can take the buffer away: compares with nvim.

usage: prompt_buffer_wipe_parity.py [BIN]

RPC requests and timers run inside the prompts (E325, W12, "Save changes", "Overwrite", "Swap files
found"), autocommands inside `:edit` and `:checktime`. Each of them wipes out, unloads, renames or
leaves the buffer that the command works on, and then the user answers.

nvim reads freed memory in some of these cases (with MallocScribble=1 it crashes): it puts the new swap
file into the freed memfile, whose memory another buffer may have by then, and reloads or writes a
freed buffer. Those cases are marked `gone`. There the swap files that are made are not compared, and
where nvim uses the buffer itself the check is that rvim lives on with every file as it was.
"""

from __future__ import annotations

import json
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty

import swap_block0_parity as swap
from _editor_env import editor_env, pinned_nvim, same_directory
from embed_input_flush_parity import EmbedSession

ACTIONS = {
    "bwipe!": "bwipe!",
    "%bwipe!": "%bwipe!",
    "bdelete": "bdelete",
    "bdelete!": "bdelete!",
    "bunload!": "bunload!",
    "enew": "enew",
    "enew!": "enew!",
    "edit!": "set shortmess+=A | edit!",
    "file": "file p/other",
    "buf_delete": "lua vim.api.nvim_buf_delete(0, {})",
    "buf_delete force": "lua vim.api.nvim_buf_delete(0, {force = true})",
    "only": "only",
    "tabclose": "tabclose",
    "qa!": "qa!",
}
FEW = ("bwipe!", "%bwipe!", "bdelete!", "enew!", "file")
# prompt: what is typed before it, the command that asks, the answers
PROMPTS = {
    "swap file": ("", "edit p/a.txt", "eoqra"),
    "swap file, split": ("split", "edit p/a.txt", "eq"),
    "swap file, tab": ("tabnew", "edit p/a.txt", "eq"),
    "swap file, new file": ("call delete('p/a.txt')", "edit p/a.txt", "e"),
    "file changed": ("edit p/b.txt | call setline(1, 'mine') | call writefile(['theirs', 'x'], 'p/b.txt')", "checktime", "ol"),
    "save changes": ("set nohidden | edit p/b.txt | call setline(1, 'mine')", "confirm edit p/c.txt", "ync"),
    "overwrite": ("edit p/b.txt | call setline(1, 'mine')", "confirm write p/c.txt", "yn"),
    "part of the file": ("edit p/b.txt | call setline(1, 'mine')", "confirm 1write", "yn"),
    "read-only": ("edit p/b.txt | call setline(1, 'mine') | set readonly", "confirm write", "yn"),
    "recover": ("let g:two = 1", "recover p/a.txt", ("1<CR>",)),
}
EVENTS = {
    "SwapExists": ("swap file", "e"),
    "BufReadPre": ("swap file", "e"),
    "BufReadCmd": ("swap file", "e"),
    "BufReadPost": ("swap file", "e"),
    "BufNewFile": ("swap file, new file", "e"),
    "FileChangedShell": ("file changed", "l"),
}
# After these nvim goes on with the freed buffer or its freed name.
USES_THE_BUFFER = ("file changed", "save changes", "part of the file", "recover")
# After these nvim goes on with the name, which `:file` frees too.
USES_THE_NAME = ("part of the file", "recover")

ACT = """
local command = ...
local target = vim.api.nvim_get_current_buf()
local ok, failure = pcall(vim.cmd, command)
vim.g.gone = not vim.api.nvim_buf_is_loaded(target) or command:find('edit!', 1, true) ~= nil
return { ok, tostring(failure) }
"""
STATE = """
local buffers, swaps, files = {}, {}, {}
for _, b in ipairs(vim.api.nvim_list_bufs()) do
  buffers[#buffers + 1] = { b, vim.fn.bufname(b), vim.api.nvim_buf_is_loaded(b), vim.bo[b].buflisted,
    vim.bo[b].readonly, vim.bo[b].modified, vim.api.nvim_buf_get_lines(b, 0, -1, true) }
  swaps[#swaps + 1] = vim.fn.swapname(b)
end
for name, kind in vim.fs.dir('.', { depth = 3 }) do
  if name:find('%.sw%a$') then swaps[#swaps + 1] = name
  elseif kind == 'file' and name:find('^p/') then files[#files + 1] = { name, vim.fn.readfile(name) } end
end
table.sort(swaps)
table.sort(files, function(a, b) return a[1] < b[1] end)
return vim.json.encode({ gone = vim.g.gone == true, buffers = buffers, swaps = swaps, files = files,
  current = vim.api.nvim_get_current_buf(), errmsg = vim.v.errmsg,
  windows = #vim.api.nvim_list_wins(), tabs = #vim.api.nvim_list_tabpages(), acted = vim.g.acted or '' })
"""


class Session(EmbedSession):
    """A request to an editor that ends fails at once."""

    ended = False

    def _read_loop(self) -> None:
        super()._read_loop()
        self.ended = True
        for answer in list(self._pending.values()):
            answer.put(("the editor ended", None))

    def request(self, method: str, params: list, timeout: float = 20.0):
        if self.ended:
            raise OSError("the editor ended")
        return super().request(method, params, timeout)


def cases():
    for prompt, (_, _, keys) in PROMPTS.items():
        for action in ACTIONS:
            for key in keys:
                # nvim finds the swap file it made for the freed memfile and asks which one to use.
                if (action, key) != ("edit!", "r"):
                    yield "rpc", prompt, action, key
        for action in FEW:
            yield "timer", prompt, action, keys[0]
    for event, (prompt, key) in EVENTS.items():
        for action in ACTIONS:
            yield event, prompt, action, key


def play(binary: Path, home: Path, made: dict[str, bytes], case: tuple[str, str, str, str]) -> dict:
    source, prompt, action, key = case
    home.mkdir()
    swap.tree(home)
    swap.build(home, "swo too" if prompt == "recover" else "crash", made)
    for name in ("b", "c"):
        (home / f"p/{name}.txt").write_text(f"{name}\ntwo\n")
        os.utime(home / f"p/{name}.txt", (swap.WRITTEN, swap.WRITTEN))
    command = [str(binary), "--clean", "-i", "NONE", "--embed", "--cmd", f"cd {home}", "--cmd", "set directory=. shortmess-=A noautoread"]
    session = Session(command, editor_env(binary, home), capture_redraw=True)
    seen: dict = {}

    def ask(method: str, *args):
        return session.request(method, list(args))

    def settle(answers: tuple[str, ...]) -> None:
        """Gives the answers to the prompts that come up, then <Esc>, until there is none."""
        waiting = list(answers)
        deadline = time.monotonic() + 20
        while True:
            ask("nvim_eval", "1")
            state = ask("nvim_get_mode")
            if state["mode"] == "n" and not state["blocking"]:
                return
            assert time.monotonic() < deadline, "the prompt does not end"
            ask("nvim_input", waiting.pop(0) if waiting else "<Esc>")

    try:
        session.attach_ui(200, 50, {"ext_linegrid": True, "ext_messages": True})
        before, typed, _ = PROMPTS[prompt]
        if before:
            ask("nvim_command", before)
        if source in EVENTS:
            ask("nvim_exec_lua", """
                local event, command = ...
                vim.api.nvim_create_autocmd(event, { once = true, callback = function()
                  if event == 'SwapExists' then vim.v.swapchoice = 'e' end
                  vim.g.acted = table.concat(vim.tbl_map(tostring, loadstring(ACT)(command)), ' ')
                end })""".replace("ACT", f"[==[{ACT}]==]"), [source, ACTIONS[action]])  # fmt: skip
        swap.told(session)
        ask("nvim_input", f":{typed}<CR>")
        ask("nvim_eval", "1")
        seen["asked"] = ask("nvim_get_mode")["mode"]
        if source == "rpc":
            seen["action"] = ask("nvim_exec_lua", ACT, [ACTIONS[action]])
        elif source == "timer":
            ask("nvim_exec_lua", """
                local code, command = ...
                vim.fn.timer_start(0, function() vim.g.acted = table.concat(vim.tbl_map(tostring, loadstring(code)(command)), ' ') end)
                """, [ACT, ACTIONS[action]])  # fmt: skip
            deadline = time.monotonic() + 20
            while not ask("nvim_exec_lua", "return vim.g.acted ~= nil", []) and time.monotonic() < deadline:
                time.sleep(0.002)
        settle((key,))
        seen["messages"] = swap.told(session)
        seen |= json.loads(ask("nvim_exec_lua", STATE, []))
        # What was freed is used by the next commands at the latest.
        ask("nvim_input", ":silent! %bwipe!<CR>")
        settle(())
        ask("nvim_input", ":qa!<CR>")
        seen["exit"] = session.proc.wait(20)
    except (Empty, OSError, RuntimeError) as error:
        try:
            seen["ended"] = session.proc.wait(20)
        except Exception:  # noqa: BLE001
            seen["ended"] = f"does not answer: {error!r}"
    finally:
        if session.proc.poll() is None:
            session.proc.kill()
            session.proc.wait()
    return json.loads(json.dumps(seen).replace(str(home), "HOME"))


def run(binary: Path, chosen: list[tuple[str, str, str, str]]) -> list[dict]:
    with same_directory() as top:
        make = top / "make"
        make.mkdir()
        swap.tree(make)
        swap.start(binary, make, swap.MAKE)
        made = {name: (make / name).read_bytes() for name in ("made1", "made2", "clean1", "clean2")}
        with ThreadPoolExecutor(4) as pool:
            return list(pool.map(lambda at: play(binary, top / f"{at:03}", made, chosen[at]), range(len(chosen))))


def is_lost(case: tuple[str, str, str, str], ours: dict) -> bool:
    """Whether nvim goes on with freed memory, so that there is nothing to compare with."""
    freed = ours.get("gone") or case[2] == "file" and case[1] in USES_THE_NAME
    return freed and case[1] in USES_THE_BUFFER and "ended" not in ours


def difference(case: tuple[str, str, str, str], ours: dict, theirs: dict) -> list[tuple]:
    if "ended" not in ours and (ours.get("gone") or is_lost(case, ours)):
        # A crash of nvim leaves nothing to compare with either.
        if is_lost(case, ours) or theirs.get("ended", 0) != 0:
            kept = [["p/a.txt", ["one", "two"]], ["p/c.txt", ["c", "two"]]]
            if case[1] == "swap file, new file":
                # The case deleted p/a.txt itself, and nothing may write it.
                kept = [["p/b.txt", ["b", "two"]], ["p/c.txt", ["c", "two"]]]
                return [(key, ours[key], good) for key, good in (("exit", 0), ("files", kept)) if ours[key] != good]
            lost = [file for file in kept if file not in ours["files"]]
            return [("exit", ours["exit"], 0)] * (ours["exit"] != 0) + [("files", ours["files"], kept)] * bool(lost)
        ours, theirs = ({**seen, "swaps": None} for seen in (ours, theirs))
    return [(key, ours.get(key), theirs.get(key)) for key in sorted(ours.keys() | theirs.keys()) if ours.get(key) != theirs.get(key)]


def main() -> int:
    rvim = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    chosen = [case for case in cases() if all(word in " / ".join(case) for word in sys.argv[2:])]
    got = run(rvim, chosen)
    compared = [case for case, ours in zip(chosen, got) if not is_lost(case, ours)]
    theirs_of = dict(zip(compared, run(pinned_nvim(), compared)))
    bad = 0
    for case, ours in zip(chosen, got):
        if found := difference(case, ours, theirs_of.get(case, {})):
            bad += 1
            print(f"FAIL {' / '.join(case)}")
            for key, mine, other in found:
                print(f"  {key}\n    rvim {mine!r}\n    nvim {other!r}")
    print(f"buffer taken away: {len(chosen)} cases, {len(compared)} of them compared with nvim, {bad} differ")
    return bad != 0


if __name__ == "__main__":
    sys.exit(main())
