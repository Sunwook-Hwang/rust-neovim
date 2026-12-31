#!/usr/bin/env python3
"""The pass criterion of T1.2: whatever happens to the files, no text is lost or mixed up.

A made-up agent changes the files of an editor in every way that programs use: writes over them, puts a new file in
their place, writes in pieces, deletes and creates, appends, touches, `git checkout`. Meanwhile a made-up user types,
edits, undoes, saves, and answers conflicts. Whenever the agent stops, within 1 s each buffer must

  - have the text of its file, or
  - have the own text of the user untouched, with the conflict shown if the file is not what that text came from.

The same seed gives the same changes. All files are in a temporary folder.

  live_files_stress.py <rvim> [--changes N] [--seed N] [--piece K/N] [--json FILE]

`--piece 3/10` does the third of ten parts, each with its own seed made from the first one.
"""

from __future__ import annotations

import argparse
import json
import os
import random
import subprocess
import time
from pathlib import Path

from _live_files import CONFIG, Editor, Folder, replace

SEED = 20261230
LIMIT = 1.0
NAMES = ("a.txt", "b.txt", "c.txt", "dos.txt")

# As the configuration of a user who had to do without: it watches, and calls :checktime.
WATCHES = CONFIG + """
local function check() vim.schedule(function() vim.cmd('silent! checktime') end) end
vim.api.nvim_create_autocmd('BufReadPost', { callback = function(ev)
  local watch = vim.uv.new_fs_event()
  watch:start(vim.fs.dirname(ev.match), {}, check)
end })
"""

HELPERS = r"""
local M = {}
_G.stress = M
local function lines(buf) return vim.api.nvim_buf_get_lines(buf, 0, -1, true) end
-- Whether a line break ends the file that the buffer comes from. `:w` puts one there and leaves 'eol' off, as in nvim.
local written = {}
local function changes(buf)
  local live = vim.rvim.live.status(buf) or {}
  return ('%s %s'):format(live.applied, live.reloaded)
end
local function ends(buf) return vim.bo[buf].eol or written[buf] == changes(buf) end
function M.state()
  local all = {}
  for name, buf in pairs(M.bufs) do
    local live = vim.rvim.live.status(buf) or {}
    all[name] = { lines = lines(buf), ends = ends(buf), modified = vim.bo[buf].modified, readonly = vim.bo[buf].readonly, shown = vim.b[buf].rvim_file,
      settled = live.settled, applied = live.applied, reloaded = live.reloaded, repaired = live.repaired,
      conflicts = live.conflicts, last_us = live.last_us, version = live.version }
  end
  return all
end
function M.open(names)
  M.bufs = {}
  for name, path in pairs(names) do
    vim.cmd.edit(path)
    M.bufs[name] = vim.api.nvim_get_current_buf()
  end
end
-- One edit that nothing can come between: the text before and after it.
function M.edit(name, line, keys)
  local buf = M.bufs[name]
  vim.cmd('silent buffer ' .. buf)
  local before = { lines = lines(buf), ends = ends(buf), modified = vim.bo.modified }
  pcall(vim.api.nvim_win_set_cursor, 0, { math.min(line, vim.api.nvim_buf_line_count(buf)), 0 })
  local ok, problem = pcall(vim.cmd, 'silent normal! ' .. vim.keycode(keys))
  return { before = before, after = { lines = lines(buf), modified = vim.bo.modified }, problem = not ok and problem or nil }
end
function M.show(name, line)
  vim.cmd('silent buffer ' .. M.bufs[name])
  pcall(vim.api.nvim_win_set_cursor, 0, { math.min(line, vim.api.nvim_buf_line_count(0)), 0 })
end
-- The times when the editor did nothing for long, and how much of that it was busy: a loaded machine or the editor.
M.gaps = {}
local function cpu()
  local used = vim.uv.getrusage()
  return (used.utime.sec + used.stime.sec) * 1e3 + (used.utime.usec + used.stime.usec) / 1e3
end
local last, last_cpu = vim.uv.hrtime(), cpu()
M.beat = vim.uv.new_timer()
M.beat:start(10, 10, function()
  local now, now_cpu = vim.uv.hrtime(), cpu()
  if now - last > 100e6 then
    M.gaps[#M.gaps + 1] = { at = now, ms = (now - last) / 1e6, cpu_ms = now_cpu - last_cpu }
  end
  last, last_cpu = now, now_cpu
end)
function M.gaps_since(ms)
  return vim.tbl_map(function(gap)
    return ('%d ms, busy for %d'):format(gap.ms, gap.cpu_ms)
  end, vim.tbl_filter(function(gap) return vim.uv.hrtime() - gap.at < ms * 1e6 end, M.gaps))
end
function M.save(number)
  local buf = vim.api.nvim_get_current_buf()
  if pcall(vim.cmd, 'silent write') and not vim.bo.modified then
    written[buf] = changes(buf)
  end
  M.saved = number
end
-- To the first text and back again.
function M.history(name)
  vim.cmd('silent buffer ' .. M.bufs[name])
  if vim.bo.modified then return true end
  local now, last = lines(0), vim.fn.undotree().seq_cur
  vim.cmd('silent undo 0')
  vim.cmd('silent undo ' .. last)
  return vim.deep_equal(now, lines(0)) and not vim.bo.modified
end
"""

MESSAGES = "return vim.list_slice(vim.fn.reverse(vim.split(vim.fn.execute('messages'), '\\n')), 1, 3)"


class User:
    """What the test knows about the text of one buffer."""

    def __init__(self) -> None:
        # The own text, and the text of the file that it came from, with whether a line break ended that.
        self.own: list[str] | None = None
        self.came_from: tuple[list[str], bool] | None = None

    def did(self, before: dict, after: dict) -> None:
        if not after["modified"]:
            self.own = self.came_from = None
            return
        if not before["modified"]:
            self.came_from = before["lines"], before["ends"]
        self.own = after["lines"]


class Stress:
    def __init__(self, binary: Path, home: Path, seed: int, watches: bool):
        self.random = random.Random(seed)
        self.home = home
        self.files = {name: home / "work" / name for name in NAMES}
        self.versions: list[str] = []
        self.make_repository()
        self.editor = Editor(binary, home, config=WATCHES if watches else CONFIG)
        self.editor.lua(HELPERS)
        self.editor.lua("stress.open(...)", {name: str(path) for name, path in self.files.items()})
        self.users = {name: User() for name in NAMES}
        self.changes = self.edits = self.typed = self.saves = self.questions = self.answers = self.bursts = 0
        self.violations: list[str] = []
        self.settle_ms: list[float] = []
        self.w10_pauses = 0
        self.edits_of_nothing: set[tuple[str, int, int]] = set()
        self.typing = 0

    # The files

    def git(self, *arguments: str) -> str:
        env = {"PATH": "/usr/bin:/bin:/opt/homebrew/bin", "HOME": str(self.home), "GIT_CONFIG_GLOBAL": "/dev/null",
               "GIT_CONFIG_NOSYSTEM": "1"}
        identity = ("-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "gc.auto=0")
        command = ["git", "-C", str(self.home / "work"), *identity, *arguments]
        return subprocess.run(command, env=env, check=True, capture_output=True, text=True, timeout=60).stdout

    def make_repository(self) -> None:
        (self.home / "work").mkdir()
        self.git("init", "-q")
        for _ in range(8):
            for name, path in self.files.items():
                path.write_bytes(self.encoded(name, self.some_lines()))
            self.git("add", "-A")
            self.git("commit", "-q", "-m", "version")
            self.versions.append(self.git("rev-parse", "HEAD").strip())

    def some_lines(self) -> list[str]:
        words = ("let", "x", "한글", "=", "compute", "();", "{", "}", "//", "é")
        count = self.random.choice((3, 20, 60, 400))
        return [" ".join(self.random.choices(words, k=self.random.randrange(7))) for _ in range(count)]

    @staticmethod
    def encoded(name: str, lines: list[str], ends: bool = True) -> bytes:
        end = "\r\n" if name == "dos.txt" else "\n"
        return (end.join(lines) + (end if ends else "")).encode()

    @staticmethod
    def version(content: str) -> tuple[list[str], bool]:
        """The lines of a file, and whether a line break ends the last one. An empty file has one."""
        text = content.replace("\r\n", "\n")
        return text.removesuffix("\n").split("\n"), text.endswith("\n") or not text

    def on_disk(self, name: str) -> tuple[list[str], bool] | None:
        try:
            return self.version(self.files[name].read_bytes().decode())
        except FileNotFoundError:
            return None

    def stamp(self, name: str) -> str:
        """As `vim.rvim.live.status().version` has it."""
        try:
            of = self.files[name].stat()
        except FileNotFoundError:
            return "none"
        return f"{of.st_mtime_ns // 10**9}.{of.st_mtime_ns % 10**9:09} {of.st_size} {of.st_ino}"

    def changed(self, name: str) -> bytes:
        """The next version of a file: some edits of what is there, or another text."""
        there = self.on_disk(name)
        lines = there[0] if there else self.some_lines()
        kind = self.random.random()
        if kind < 0.04:
            lines = self.some_lines()
        elif kind < 0.05:
            return b""
        else:
            for _ in range(self.random.choice((1, 1, 2, 5))):
                at = self.random.randrange(len(lines) + 1)
                what = self.random.randrange(4)
                if what == 0 and at < len(lines):
                    lines[at] = f"{lines[at]} agent {self.random.randrange(10**6)}"
                elif what == 1:
                    del lines[at : at + self.random.randrange(1, 8)]
                else:
                    lines[at:at] = [f"agent {self.random.randrange(10**6)}" for _ in range(self.random.randrange(1, 6))]
        if not lines or lines == [""]:
            lines = ["one line"]
        return self.encoded(name, lines, self.random.random() < 0.95)

    # The agent. Between two steps of a change (`yield` with the seconds to wait) the user can do something.

    def change(self):
        name, path = self.random.choice(list(self.files.items()))
        way = self.random.choices(
            ("over", "rename", "pieces", "again", "append", "touch", "git"), (30, 25, 12, 12, 8, 3, 10)
        )[0]
        if way == "git":
            version = self.random.choice(self.versions)
            self.git("checkout", "-q", "-f", version, *(("--", name) if self.random.random() < 0.5 else ()))
            return
        content = self.changed(name)
        if way == "over":
            path.write_bytes(content)
        elif way == "rename":
            replace(path, content)
        elif way == "pieces":
            cuts = sorted(self.random.randrange(len(content) + 1) for _ in range(self.random.randrange(1, 4)))
            with path.open("wb", buffering=0) as out:
                for start, end in zip([0, *cuts], [*cuts, len(content)]):
                    out.write(content[start:end])
                    yield self.random.choice((0, 0.002, 0.02, 0.15))
        elif way == "again":
            path.unlink(missing_ok=True)
            yield self.random.choice((0, 0.002, 0.05, 0.3, 0.8))
            path.write_bytes(content)
        elif way == "append" and path.exists():
            with path.open("ab") as out:
                out.write(self.encoded(name, [f"appended {self.random.randrange(10**6)}"]))
        elif path.exists():
            os.utime(path)

    # The user

    def act(self) -> None:
        name = self.random.choice(NAMES)
        what = self.random.choices(("edit", "undo", "type", "save", "answer"), (30, 15, 15, 20, 20))[0]
        line = self.random.randrange(1, 400)
        user = self.users[name]
        if what in ("edit", "undo"):
            keys = "u" if what == "undo" else self.random.choice(
                (f"Aown {self.random.randrange(10**6)}<Esc>", "dd", f"Oown {self.random.randrange(10**6)}<Esc>", "ddp", "3dd")
            )
            result = self.editor.lua("return stress.edit(...)", name, line, keys)
            user.did(result["before"], result["after"])
            self.edits += 1
        elif what == "type":
            self.type(name, line)
        elif what == "save":
            self.save(name)
        else:
            self.answer(name)

    def type(self, name: str, line: int) -> None:
        """With keys one after the other, so that a change can come while the text is typed."""
        user = self.users[name]
        self.editor.lua("stress.show(...)", name, line)
        self.typing += 1
        mark = f"<{self.typing}>"
        before = self.state(name)
        for keys in ("i", *(f"<lt>{self.typing}>"[:4], f"<lt>{self.typing}>"[4:]), "<Esc>"):
            if keys:
                self.editor.input(keys)
                time.sleep(self.random.choice((0, 0.001, 0.01)))
        self.editor.input(f"<Cmd>let g:typed = {self.typing}<CR>")
        self.questions += self.answer_until("vim.g.typed == ...", self.typing)
        after = self.state(name)
        text = "\n".join(after["lines"])
        if text.count(mark) != 1:
            self.violations.append(f"{name}: typed text {mark} is there {text.count(mark)} times")
        user.own = after["lines"]
        if not before["modified"]:
            # A change can have come until the first key.
            user.came_from = text.replace(mark, "").split("\n"), after["ends"]
        self.typed += 1

    def save(self, name: str) -> None:
        self.editor.lua("stress.show(...)", name, 1)
        self.editor.input(f":lua stress.save({self.saves})<CR>")
        self.questions += self.answer_until("stress.saved == ...", self.saves)
        after = self.state(name)
        if not after["modified"]:
            self.users[name].own = self.users[name].came_from = None
        self.saves += 1

    def answer_until(self, condition: str, *args) -> bool:
        """Says no to every question until the Lua expression is true. Whether there was one. The editor answers
        requests while it asks."""
        is_asked = False
        for _ in range(2000):
            mode = self.editor.session.request("nvim_get_mode", [])["mode"]
            if mode.startswith("r"):
                is_asked |= mode == "r?"
                self.editor.input("n" if mode == "r?" else "<CR>")
            elif self.editor.lua(f"return ({condition}) and true or false", *args):
                return is_asked
            time.sleep(0.002)
        raise TimeoutError(f"the editor does not come back: {mode}")

    def answer(self, name: str) -> None:
        state = self.state(name)
        if state.get("shown") is None:
            return
        choice = self.random.choice(("mine", "file", "merge"))
        result = self.editor.lua(
            """local name, choice = ...
            local buf = stress.bufs[name]
            local places, problem = vim.rvim.live.resolve(buf, choice)
            local file = io.open(vim.api.nvim_buf_get_name(buf), 'rb')
            local text = file and file:read('*a')
            if file then file:close() end
            return { places = places, problem = problem, after = stress.state()[name], file = text }""",
            name,
            choice,
        )
        user = self.users[name]
        if result.get("problem"):
            return
        self.answers += 1
        after = result["after"]
        user.own = after["lines"] if after["modified"] else None
        text = result.get("file")
        user.came_from = None if text is None else self.version(text)

    def state(self, name: str) -> dict:
        return self.editor.lua("return stress.state()")[name]

    # The criterion

    def problem(self, name: str, state: dict) -> str | None:
        disk, user = self.on_disk(name), self.users[name]
        lines, shown = state["lines"], state.get("shown")
        if user.own is not None and state["modified"]:
            if lines != user.own:
                return f"the own text was changed: {difference(user.own, lines)}"
            if disk is not None and disk[0] == lines and disk == user.came_from:
                # An edit that changed nothing, such as `ddp` on two equal lines, and nobody touched the file: the
                # buffer has the text of the file, and stays modified as in nvim. Counted, to be seen.
                self.edits_of_nothing.add((name, self.edits, self.typed))
                return None if shown is None else f"{shown} is shown for nothing"
            if disk == (lines, state["ends"]):
                return "the file has the text of the buffer, which still counts as modified"
            wanted = "gone" if disk is None and user.came_from is not None else None
            if disk is not None and disk != user.came_from:
                wanted = "conflict"
            return None if shown == wanted else f"{shown} is shown and not {wanted}"
        if user.own is not None and lines != user.own and (disk is None or lines != disk[0]):
            return f"the own text is gone: {difference(user.own, lines)}"
        if state["modified"]:
            return "modified without an own edit"
        if state["readonly"]:
            return "read-only, and no file is"
        if disk is None:
            return None if shown == "gone" else f"the file is gone, and {shown} is shown"
        if lines != disk[0]:
            return f"another text than the file and nothing said ({shown}): {difference(disk[0], lines)}"
        if state["ends"] != disk[1]:
            return f"a line break ends the file: {disk[1]}, and the buffer has it the other way"
        return None if shown is None else f"{shown} is shown for nothing"

    def check(self, since: float) -> None:
        """Waits until all is as it has to be, 1 s at most. What takes longer is a violation, also if it comes right."""
        late = seen = None
        # When each question was asked, how long the answer took, and what was still wrong.
        polls: list[tuple[int, int, str]] = []
        while True:
            asked = time.monotonic() - since
            state = self.editor.lua("return stress.state()")
            problems = {name: self.problem(name, state[name]) for name in NAMES}
            problems = {name: problem for name, problem in problems.items() if problem}
            answered = time.monotonic() - since - asked
            polls.append((round(asked * 1000), round(answered * 1000), ",".join(problems)))
            if not problems:
                if late is None and time.monotonic() - since > LIMIT:
                    late, mode, counts = seen or "not known earlier", "?", "the last answer came late"
                break
            seen = problems
            if asked > LIMIT:
                if late is None:
                    late = problems
                    mode = self.editor.session.request("nvim_get_mode", [])["mode"]
                    counts = {name: {key: value for key, value in state[name].items() if key != "lines"} for name in late}
                if asked > 5:
                    break
            time.sleep(0.004)
        took = (time.monotonic() - since) * 1000
        self.settle_ms.append(took)
        for name, one in state.items():
            if not one["modified"]:
                self.users[name].own = self.users[name].came_from = None
        messages = self.editor.lua(MESSAGES) if late else ""
        if late and not problems and "W10" in str(messages) and any(one[1] >= 1000 for one in polls):
            # An own edit of a file that was read as damaged: nvim shows W10 and stands still for a second, and so does rvim.
            self.w10_pauses += 1
            late = None if took < (LIMIT + 1.1) * 1000 else late
        if late:
            end = f"still so after {took:.0f} ms" if problems else f"right after {took:.0f} ms"
            self.violations.append(f"burst {self.bursts}, change {self.changes}: {late}, {end}; mode {mode}, {counts}; "
                                   f"first and slow questions {[*polls[:2], *(one for one in polls[2:] if one[1] > 50)]}; "
                                   f"files {({name: self.stamp(name) for name in late} if isinstance(late, dict) else '')}; "
                                   f"gaps {self.editor.lua('return stress.gaps_since(...)', round(took) + 500)}; "
                                   f"read-only {[name for name in NAMES if state[name]['readonly']]}; last messages "
                                   f"{messages}")

    def run(self, changes: int) -> None:
        while self.changes < changes and len(self.violations) < 20:
            for _ in range(self.random.randrange(1, 15)):
                for wait in self.change():
                    time.sleep(wait)
                    if self.random.random() < 0.2:
                        self.act()
                self.changes += 1
                stopped = time.monotonic()
                if self.random.random() < 0.3:
                    self.act()
                time.sleep(self.random.choice((0, 0, 0.001, 0.01, 0.06)))
            self.bursts += 1
            self.check(stopped)
            if self.bursts % 25 == 0:
                name = self.random.choice(NAMES)
                if not self.editor.lua("return stress.history(...)", name):
                    self.violations.append(f"burst {self.bursts}: undo and redo give another text in {name}")
                self.check(time.monotonic())

    def result(self) -> dict:
        state = self.editor.lua("return stress.state()")
        total = {key: sum(one.get(key) or 0 for one in state.values())
                 for key in ("applied", "reloaded", "repaired", "conflicts")}
        gaps = self.editor.lua("return stress.gaps")
        if total["repaired"]:
            logs = [line for log in self.home.rglob("*.log") for line in log.read_text(errors="replace").splitlines()]
            self.violations.append(f"{total['repaired']} repaired: {[line for line in logs if 'live_files' in line]}")
        return total | {
            "gaps_over_100_ms": len(gaps), "longest_gap": max(((round(gap["ms"]), round(gap["cpu_ms"])) for gap in gaps), default=None),
            "changes": self.changes, "bursts": self.bursts, "edits": self.edits, "typed": self.typed,
            "saves": self.saves, "questions": self.questions, "answers": self.answers,
            "edits_of_nothing": len(self.edits_of_nothing), "settle_ms": spread(self.settle_ms), "w10_pauses": self.w10_pauses,
            "violations": self.violations,
        }


def difference(want: list[str], got: list[str]) -> str:
    at = next((n for n, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
    return f"line {at + 1} of {len(got)} (expected {len(want)}): {got[at : at + 2]}, expected {want[at : at + 2]}"


def spread(values: list[float]) -> dict:
    values = sorted(values)
    if not values:
        return {}
    pick = lambda part: round(values[min(int(len(values) * part), len(values) - 1)], 1)
    return {"p50": pick(0.5), "p99": pick(0.99), "max": pick(1)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--changes", type=int, default=300)
    parser.add_argument("--seed", type=int, default=SEED)
    parser.add_argument("--piece", default="1/1")
    parser.add_argument("--json", type=Path)
    options = parser.parse_args()
    piece, pieces = map(int, options.piece.split("/"))
    seed = options.seed + piece - 1
    watches = piece % 2 == 0
    print(f"seed {seed}, piece {piece} of {pieces}, {options.changes} changes, own watch: {watches}", flush=True)
    start = time.monotonic()
    with Folder() as home:
        stress = Stress(options.binary.resolve(), home, seed, watches)
        try:
            stress.run(options.changes)
            result = stress.result() | {"seed": seed, "seconds": round(time.monotonic() - start)}
        finally:
            stress.editor.close()
    print(json.dumps({key: value for key, value in result.items() if key != "violations"}))
    for violation in result["violations"]:
        print("VIOLATION", violation)
    if options.json:
        options.json.write_text(json.dumps(result, indent=1))
    print(f"{result['changes']} changes, {len(result['violations'])} violations")
    return bool(result["violations"])


if __name__ == "__main__":
    raise SystemExit(main())
