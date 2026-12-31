#!/usr/bin/env python3
"""Block 0 of a swap file and the E325 ATTENTION prompt that depends on it are those of nvim.

usage: swap_block0_parity.py [BIN]

Block 0: every field after opening, changing, preserving, writing and renaming a buffer, for the
forms of 'directory'. ATTENTION: what each answer, `v:swapchoice` and 'shortmess' does for a swap
file of a crash, of a copied or moved directory, of another host, of a running process and more.
Both editors work in a directory with the same path, one after the other.
"""
from __future__ import annotations

import json
import os
import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path
from queue import Empty

from _editor_env import editor_env, pinned_nvim, same_directory
from embed_input_flush_parity import EmbedSession

BLOCK0 = 1032
NO_PROCESS = 99999999
# The same for both editors. A swap file that is older than the last boot has no running process.
WRITTEN = int(time.time()) - 60
BEFORE_BOOT = 1_000_000_000
SAME_DIR = 4

# Writes one line for each step: the step and what the swap file on disk starts with.
STEPS = r"""
local out = assert(io.open('out.jsonl', 'w'))
local home = vim.uv.cwd()
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function dump(step)
  local swap = vim.fn.swapname('%')
  local row = { step = step, swap = swap, file = vim.fn.expand('%:p') }
  local file = swap ~= '' and io.open(swap, 'rb')
  if file then
    row.block = hex(file:read(1032) or '')
    file:close()
  end
  local stat = vim.uv.fs_stat(vim.fn.expand('%:p'))
  row.inode, row.mtime = stat and stat.ino or 0, stat and stat.mtime.sec or 0
  out:write(vim.json.encode(row), '\n')
end
local function run(step, command)
  local ok, err = pcall(vim.cmd, command)
  dump(step .. ': ' .. command .. (ok and '' or ' -> ' .. tostring(err)))
end
local directories = {
  '.', './sub', './/', './sub//', home .. '/abs', home .. '/abs//', 'abs', '~/abs',
  './none,.', home .. '/none/none,.', '.,' .. home .. '/abs', home .. '/abs,.',
}
local names = {
  'p/a.txt', 'a.txt', home .. '/p/a.txt', 'p/.hidden', 'p/\237\149\156.txt', 'p/link.txt',
  'p/new.txt', '../outside.txt', 'p/' .. ('n'):rep(200) .. '.txt', 'p/../p/a.txt', 'plink/a.txt',
}
vim.cmd('set swapfile updatecount=200 shortmess+=A hidden')
for _, directory in ipairs(directories) do
  for _, name in ipairs(names) do
    vim.o.directory = directory
    local tag = directory .. ' ' .. name
    run(tag, 'edit ' .. vim.fn.fnameescape(name))
    run(tag, 'call setline(1, "changed")')
    run(tag, 'preserve')
    run(tag, 'setlocal fileformat=dos')
    run(tag, 'setlocal fileencoding=latin1')
    run(tag, 'preserve')
    run(tag, 'set nomodified')
    run(tag, 'silent file p/renamed.txt')
    run(tag, 'silent file sub/renamed.txt')
    vim.o.directory = directory == '.' and home .. '/abs' or '.'
    dump(tag .. ' after :set directory')
    run(tag, 'preserve')
    run(tag, 'silent file p/again.txt')
    run(tag, 'silent write!')
    run(tag, 'preserve')
    run(tag, 'cd sub')
    run(tag, 'silent file here.txt')
    run(tag, 'cd ' .. home)
    run(tag, 'silent saveas! p/saved.txt')
    run(tag, 'setlocal noswapfile')
    run(tag, 'setlocal swapfile')
    vim.cmd('%bwipe!')
    vim.fn.delete('p/again.txt')
    vim.fn.delete('p/saved.txt')
  end
end
vim.o.directory = '.'
vim.cmd('enew')
run('no name', 'call setline(1, "text")')
run('no name', 'preserve')
run('no name', 'silent file p/named.txt')
run('no name', 'preserve')
-- The encoding is stored behind the name while there is room for it.
local deep = home .. '/p' .. ('/' .. ('d'):rep(200)):rep(3)
vim.fn.mkdir(deep, 'p')
for length = 820 - #home, 960 - #home, 5 do
  local left = length - (#deep - #home) - 1
  if left > 0 and left < 240 then
    run('long ' .. length, 'edit ' .. deep .. '/' .. ('f'):rep(left))
    run('long ' .. length, 'setlocal fileencoding=iso-8859-15')
    run('long ' .. length, 'call setline(1, "x") | preserve')
    vim.cmd('%bwipe!')
  end
end
out:close()
vim.cmd('cquit 0')
"""

MAKE = r"""
vim.cmd('set swapfile shortmess+=A')
for i, directory in ipairs({ '.', vim.uv.cwd() .. '/abs' }) do
  vim.o.directory = directory
  vim.cmd('edit p/a.txt')
  vim.fn.setline(1, 'unsaved')
  vim.cmd('preserve')
  assert(vim.uv.fs_copyfile(vim.fn.swapname('%'), 'made' .. i))
  vim.cmd('silent write! | preserve')
  assert(vim.uv.fs_copyfile(vim.fn.swapname('%'), 'clean' .. i))
  vim.cmd('bwipe!')
end
vim.cmd('cquit 0')
"""

STATE = r"""
local files = {}
for name, kind in vim.fs.dir('.', { depth = 3 }) do
  if kind ~= 'directory' and not name:find('^%.') or name:find('%.sw%a$') then files[#files + 1] = name end
end
table.sort(files)
return vim.json.encode({
  vim.fn.expand('%:p'), vim.api.nvim_buf_get_lines(0, 0, -1, true), vim.bo.modified, vim.bo.readonly,
  vim.fn.swapname('%'), vim.g.seen or '', vim.v.swapname, vim.v.swapchoice, vim.v.swapcommand, files, vim.v.errmsg,
})
"""
RESET = r"""
local choice = ...
vim.cmd('silent! %bwipe!')
vim.g.seen = nil
vim.v.errmsg = ''
vim.cmd('autocmd! SwapExists')
if choice then
  vim.api.nvim_create_autocmd('SwapExists', { callback = function(event)
    vim.g.seen = event.match .. ' ' .. vim.v.swapname .. ' ' .. vim.v.swapcommand
    vim.v.swapchoice = choice
  end })
end
"""


def start(binary: Path, home: Path, script: str) -> None:
    (home / "t.lua").write_text(script)
    command = [str(binary), "--clean", "--headless", "-i", "NONE", "-S", "t.lua", "-c", "cquit 1"]
    done = subprocess.run(command, cwd=home, env=editor_env(binary, home), capture_output=True, text=True, timeout=300)
    assert done.returncode == 0, done.stderr[-2000:]


def tree(home: Path) -> None:
    for name in ("p", "sub", "abs", "p/sub"):
        (home / name).mkdir()
    for name in ("a.txt", "p/a.txt", "p/.hidden", "p/\ud55c.txt"):
        (home / name).write_text("one\ntwo\n")
    (home / "p/link.txt").symlink_to("a.txt")
    (home / "plink").symlink_to("p")


def fields(row: dict) -> dict:
    """The fields of block 0. The process, inode and time are not the same in two runs: they are
    compared with those of the editor and the file instead."""
    if "block" not in row:
        return {"swap": row["swap"], "file": row["file"]}
    block = bytes.fromhex(row["block"])
    mtime, inode, pid = (struct.unpack_from("<I", block, at)[0] for at in (16, 20, 24))
    own = inode == row["inode"] & 0xFFFFFFFF
    name = block[108:1008]
    return {
        "swap": row["swap"],
        "file": row["file"],
        "id": block[:2],
        "version": block[2:12],
        "page size": block[12:16],
        # The time of another file can be the same second.
        "mtime": "none" if mtime == 0 else "other" if not own else "file" if mtime == row["mtime"] else "wrong",
        "inode": "none" if inode == 0 else "file" if own else "other",
        "pid": "one" if pid else "none",
        "user": block[28:68],
        "host": block[68:108],
        "name": name[: name.index(0)],
        "encoding": name[:898].rstrip(b"\0").rpartition(b"\0")[2],
        "flags": name[898],
        "dirty": name[899],
        "name bytes": name,
        "magic": block[1008:],
    }


def block0(binary: Path) -> dict[str, dict]:
    with same_directory() as top:
        home = top / "home"
        home.mkdir()
        tree(home)
        start(binary, home, STEPS)
        rows = [json.loads(line) for line in (home / "out.jsonl").read_text().splitlines()]
    return {f"{at} {row['step']}": fields(row) for at, row in enumerate(rows)}


def patched(swap: bytes, *, pid: int = NO_PROCESS, host: bytes | None = None, inode: int | None = None) -> bytes:
    data = bytearray(swap)
    struct.pack_into("<I", data, 24, pid)
    if host is not None:
        data[68:108] = host.ljust(40, b"\0")
    if inode is not None:
        struct.pack_into("<I", data, 20, inode & 0xFFFFFFFF)
    return bytes(data)


SCENES = (
    "crash", "copied", "moved, file replaced", "file newer", "running", "running before the boot", "other host",
    "file deleted", "clean swap", "swo too", "swo only", "empty swap", "garbage", "short", "through a link", "no same-dir flag",
    "same-dir flag, other name", "shared directory", "shared directory, other file", "read-only file",
)  # fmt: skip
ANSWERS = ("o", "e", "r", "d", "q", "a", "<CR>", "<Esc><Esc>")  # the message that follows the first <Esc> waits for a key


def build(home: Path, scene: str, made: dict[str, bytes]) -> tuple[str, str]:
    """Lays out the files of `scene`; returns 'directory' and the file to edit."""
    for name in ("p", "q", "abs", "plink"):
        path = home / name
        path.unlink() if path.is_symlink() else shutil.rmtree(path, True)
    for name in ("p", "abs"):
        (home / name).mkdir()
    file, swap = home / "p/a.txt", home / "p/.a.txt.swp"
    file.write_text("one\ntwo\n")
    inode = file.stat().st_ino
    data = patched(made["made1"], inode=inode)
    directory, edit = ".", "p/a.txt"
    if scene.startswith("running"):
        data = patched(data, pid=os.getpid())
    elif scene == "other host":
        data = patched(data, host=b"elsewhere")
    elif scene == "clean swap":
        data = patched(made["clean1"], inode=inode)
    elif scene == "empty swap":
        data = b""
    elif scene == "garbage":
        data = b"garbage " * 1000
    elif scene == "short":
        data = data[:500]
    elif scene == "no same-dir flag":
        data = bytearray(data)
        data[108 + 898] &= ~SAME_DIR
    elif scene.startswith("shared directory"):
        directory, swap = str(home / "abs"), home / "abs/a.txt.swp"
        data = patched(made["made2"], inode=inode)
    swap.write_bytes(data)
    if scene in ("swo too", "swo only"):
        (home / "p/.a.txt.swo").write_bytes(data)
        if scene == "swo only":
            swap.unlink()
    elif scene in ("copied", "moved, file replaced", "no same-dir flag"):
        shutil.copytree(home / "p", home / "q")
        if scene != "copied":
            shutil.rmtree(home / "p")
        edit = "q/a.txt"
    elif scene == "same-dir flag, other name":
        (home / "p/b.txt").write_text("other\n")
        swap.rename(home / "p/.b.txt.swp")
        edit = "p/b.txt"
    elif scene == "shared directory, other file":
        (home / "q").mkdir()
        (home / "q/a.txt").write_text("other\n")
        edit = "q/a.txt"
    elif scene == "through a link":
        (home / "plink").symlink_to("p")
        edit = "plink/a.txt"
    elif scene == "file deleted":
        file.unlink()
    elif scene == "read-only file":
        file.chmod(0o444)
    for path in [*home.glob("[pq]/*"), *home.glob("[pq]/.*.sw?"), *home.glob("abs/*")]:
        at = BEFORE_BOOT if scene == "running before the boot" else WRITTEN
        os.utime(path, (at, at + (30 if scene == "file newer" and path.name == "a.txt" else 0)))
    return directory, edit


def told(session: EmbedSession) -> list[str]:
    """The messages since the last call; a prompt that is drawn again is told once."""
    with session.flush_cond:
        batches, session.redraw_events = session.redraw_events, []
    texts = []
    for name, *calls in (event for batch in batches for event in batch):
        for call in calls if name == "msg_show" else ():
            text = f"{call[0]}: " + "".join(chunk[1] for chunk in call[1])
            if text not in texts:
                texts.append(text)
    return texts


def mode(session: EmbedSession) -> str:
    return session.request("nvim_get_mode", [], 30)["mode"]


def answered(session: EmbedSession, keys: str) -> str:
    """Gives `keys` to the prompt that the typed command shows, if any; returns the mode of it.

    A request that is not a fast one runs when the editor has no input left: when the command has
    ended, or inside the prompt."""
    session.request("nvim_eval", ["1"], 30)
    shown = mode(session)
    if shown == "n":
        return shown
    session.request("nvim_input", [keys])
    deadline = time.monotonic() + 30
    while mode(session) != "n":
        assert time.monotonic() < deadline, "the prompt does not end"
        time.sleep(0.001)
    session.request("nvim_eval", ["1"], 30)
    return shown


def attention(binary: Path) -> dict[str, list]:
    results = {}
    with same_directory() as top:
        home = top / "home"
        home.mkdir()
        tree(home)
        start(binary, home, MAKE)
        made = {name: (home / name).read_bytes() for name in ("made1", "made2", "clean1", "clean2")}
        command = [str(binary), "--clean", "-i", "NONE", "--embed", "--cmd", f"cd {home}"]
        session = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
        session.attach_ui(200, 50, {"ext_linegrid": True, "ext_messages": True})
        cases = [("answer", key) for key in ANSWERS] + [("choice", key) for key in ("", *"oerdqa")]
        for scene in SCENES:
            for kind, key in [*cases, ("shortmess", "A")]:
                session.request("nvim_exec_lua", [RESET, [key] if kind == "choice" else []])
                directory, edit = build(home, scene, made)
                session.request("nvim_command", [f"set directory={directory} shortmess{'+' if kind == 'shortmess' else '-'}=A"])
                told(session)
                # Typed: an error of a command from RPC would end `:edit`.
                session.request("nvim_input", [f":edit {edit}<CR>"])
                keys = key if kind == "answer" else "q"
                # The prompt does not offer to delete the swap file of a running process, and
                # recovery asks which of two swap files to use.
                if scene == "running" and keys == "d":
                    keys = "dq"
                elif scene == "swo too" and key == "r":
                    keys = "r2<CR>" if kind == "answer" else "2<CR>"
                asked = answered(session, keys)
                assert mode(session) == "n", (scene, kind, key)
                state = json.loads(session.request("nvim_exec_lua", [STATE, []]))
                results[f"{scene}, {kind} {key!r}"] = [asked, told(session), state]
        session.close()
        for key in ANSWERS:
            results[f"at startup, answer {key!r}"] = startup(binary, home, made, key)
    return results


def startup(binary: Path, home: Path, made: dict[str, bytes], key: str) -> list:
    """The file of a copied directory is an argument; some answers end the editor."""
    _, edit = build(home, "copied", made)
    command = [str(binary), "--clean", "-i", "NONE", "--embed", "--cmd", f"cd {home}", "--cmd", "set directory=.", str(home / edit)]
    session = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
    session.request("nvim_ui_attach", [200, 50, {"ext_linegrid": True, "ext_messages": True}])
    deadline = time.monotonic() + 30
    while mode(session) != "r?":
        assert time.monotonic() < deadline, "no prompt and no end of the startup"
        if session.request("nvim_get_vvar", ["vim_did_enter"], 30) == 1 and mode(session) != "r?":
            session.close()
            return ["no prompt"]
    session.request("nvim_input", [key])
    while session.proc.poll() is None:
        assert time.monotonic() < deadline, "no start and no end after the prompt"
        try:
            if session.request("nvim_get_vvar", ["vim_did_enter"], 1) == 1:
                break
        except (Empty, OSError):  # the editor ended
            pass
    if session.proc.poll() is not None:
        return ["ended", session.proc.returncode]
    state = json.loads(session.request("nvim_exec_lua", [STATE, []]))
    session.close()
    return [told(session), state]


def main() -> int:
    rvim = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    nvim = pinned_nvim()
    failures = 0
    for name, probe in (("block 0", block0), ("ATTENTION", attention)):
        got, want = probe(rvim), probe(nvim)
        assert want.keys() == got.keys(), sorted(want.keys() ^ got.keys())[:10]
        bad = [case for case in want if got[case] != want[case]]
        for case in bad[:12]:
            print(f"FAIL {name}: {case}")
            ours, theirs = got[case], want[case]
            pairs = [(k, ours.get(k), theirs.get(k)) for k in theirs] if isinstance(theirs, dict) else list(
                zip(range(9), ours, theirs)
            )
            for key, mine, other in pairs:
                if mine != other:
                    print(f"  {key}\n    rvim {mine!r}\n    nvim {other!r}")
        print(f"{name}: {len(want)} cases, {len(bad)} differ")
        failures += len(bad)
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
