#!/usr/bin/env python3
"""Writing to every kind of file, allowed or not: messages, flags and the files left are nvim's.

One case is a kind of target (regular, hard linked, directory, FIFO, device, socket, a symlink to each)
with its permissions and its directory's, written with one command under one set of options, from a
buffer that has the target's name or another one. After each write the error or message, 'modified',
'readonly' and the whole directory (types, modes, links, contents, backups) must be the oracle's: a
write that fails must not cost the user the file or the note that the buffer is unsaved.

Every combination of any five of the six things is written, and of ":w" for the buffer's own file all
six: 5346 writes, with every answer that all 8976 have (351 for the kinds of target).
"""

from __future__ import annotations

import argparse
import itertools
import json
import os
import socket
import stat
import subprocess
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

PLAIN = ("absent", "regular", "hardlink", "directory", "fifo", "device", "socket")
KINDS = (*PLAIN, *(f"to-{kind}" for kind in PLAIN))
MODES = (0o644, 0o444, 0o000)
COMMANDS = ("w %", "w! %", "w >> %", "w! >> %", "1w %", "1w! %")
OPTIONS = (
    "", "backupcopy=yes", "backupcopy=no", "backupcopy=auto,breaksymlink", "backupcopy=yes,breakhardlink", "backup",
    "nowritebackup", "backup backupcopy=yes backupdir=./none", "cpoptions+=W", "patchmode=.orig", "backupskip=*/target",
)
DRIVE = r"""
local uv, answers = vim.uv, {}
local both = bit.bor(uv.constants.O_RDWR, uv.constants.O_NONBLOCK)
for _, case in ipairs(vim.json.decode(table.concat(vim.fn.readfile(vim.g.home .. "/cases.json")))) do
  local dir, kind, same, command, options = unpack(case)
  vim.cmd("silent! %bwipe!")
  vim.cmd("set backup& writebackup& backupcopy& cpoptions& patchmode& backupdir=. backupskip= " .. options)
  vim.cmd("cd " .. dir)
  -- A writer of a FIFO waits for its reader, so there is one; it also shows what arrived.
  local reader = kind:find "fifo" and uv.fs_open("target", both, 0)
  if same then
    vim.cmd((kind:find "regular" or kind:find "hardlink") and "silent! edit target" or "silent file target")
  end
  vim.cmd("silent! set noreadonly | messages clear")
  vim.api.nvim_buf_set_lines(0, 0, -1, true, { "new", "text" })
  local ok, answer = pcall(vim.api.nvim_exec2, (command:gsub("%%", "target")), { output = true })
  answers[#answers + 1] = vim.inspect {
    ok, ok and answer.output or answer, vim.fn.execute("messages"), vim.bo.modified, vim.bo.readonly,
    reader and uv.fs_read(reader, 99) or "",
  }
  if reader then
    uv.fs_close(reader)
  end
end
vim.fn.writefile({ vim.json.encode(answers) }, vim.g.home .. "/answers.json")
vim.cmd("qa!")
"""


def make(path: Path, kind: str, mode: int) -> None:
    if kind in ("regular", "hardlink"):
        path.write_text("old\n")
        if kind == "hardlink":
            os.link(path, path.with_name("twin"))
    elif kind == "directory":
        path.mkdir()
    elif kind == "fifo":
        os.mkfifo(path)
    elif kind == "socket":
        here = os.getcwd()
        os.chdir(path.parent)  # the name of a socket may not be longer than about 100 bytes
        with socket.socket(socket.AF_UNIX) as end:
            end.bind(path.name)
        os.chdir(here)
    if kind != "absent":
        path.chmod(mode)


def cases() -> list[tuple]:
    every = (KINDS, (True, False), COMMANDS, OPTIONS, MODES, (True, False))
    some = []
    for places in itertools.product(*(range(len(values)) for values in every)):
        case = tuple(values[at] for values, at in zip(every, places, strict=True))
        if case[0].endswith(("absent", "device")):
            chosen = case[4] == MODES[0]  # there is no file whose mode could be set
        else:
            chosen = sum(places) % 2 == 0 or case[1:3] == (True, "w %")
        if chosen:
            some.append(case)
    return some


def lay_out(home: Path, some: list[tuple]) -> list[Path]:
    places = []
    for number, (kind, _, _, _, mode, writable) in enumerate(some):
        place = home / "cases" / str(number)
        place.mkdir(parents=True)
        plain = kind.removeprefix("to-")
        real = Path("/dev/null") if plain == "device" else place / ("target" if plain == kind else "real")
        if plain != "device":
            make(real, plain, mode)
        if real.name != "target":
            (place / "target").symlink_to(real if plain == "device" else real.name)
        place.chmod(0o755 if writable else 0o555)
        places.append(place)
    return places


def listing(directory: Path) -> list[str]:
    directory.chmod(0o755)
    out = []
    for path in sorted(directory.iterdir()):
        info = path.lstat()
        line = f"{path.name} {stat.filemode(info.st_mode)} {info.st_nlink}"
        if stat.S_ISLNK(info.st_mode):
            line += f" -> {os.readlink(path)}"
        elif stat.S_ISREG(info.st_mode):
            path.chmod(0o600)
            line += f" {path.read_bytes()!r}"
            path.chmod(info.st_mode & 0o777)
        out.append(line)
    return out


def answers(binary: Path, some: list[tuple]) -> list[tuple]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        places = lay_out(home, some)
        given = [(str(place), *case[:4]) for place, case in zip(places, some, strict=True)]
        (home / "cases.json").write_text(json.dumps(given))
        (home / "drive.lua").write_text(DRIVE)
        command = [str(binary), "--headless", "-n", "--clean", "--cmd", f"let g:home='{home}' | set shada=",
                   "-c", f"luafile {home}/drive.lua", "-c", "cquit"]
        run = subprocess.run(command, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
                             capture_output=True, timeout=150, check=False)
        left = [listing(place) for place in places]
        assert run.returncode == 0, (binary, run.returncode, run.stderr[-600:])
        said = json.loads((home / "answers.json").read_text())
        return [(a.replace(str(home), ""), b) for a, b in zip(said, left, strict=True)]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    some = cases()
    some = some[::2] + some[1::2]
    half = (len(some) + 1) // 2
    # The time is spent waiting for the file system, so both editors run at once, each in two halves.
    with ProcessPoolExecutor(4) as pool:
        left = [pool.submit(answers, editor, part)
                for editor in (Path(pinned_nvim()).resolve(), binary) for part in (some[:half], some[half:])]
        parts = [part.result() for part in left]
    want, got = parts[0] + parts[1], parts[2] + parts[3]
    different = [each for each in zip(some, want, got, strict=True) if each[1] != each[2]]
    assert not different, (len(different), different[:4])
    failed = sum("E" in answer and "false," in answer for answer, _ in want)
    print(f"write_failure_matrix_parity: {len(want)} writes as nvim, {failed} of them refused")


if __name__ == "__main__":
    main()
