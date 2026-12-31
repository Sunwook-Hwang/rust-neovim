#!/usr/bin/env python3
"""The comments of `vim.rvim.comments` follow their code, change no text, and are shared by editors and `rvim --comments`.

PLACES changes a buffer in every way that moves, changes, removes or brings back the lines of a comment and asks where
the comment is. The other cases: a reload, a restart, an editor that is killed, writers at the same time, the answers of
`rvim --comments`, a file that was renamed while nothing was open, and that nothing is loaded before the first use.

usage: rvim_comments_verify.py <binary>
"""

import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env

BINARY = str(Path(sys.argv[1]).resolve())
LINES = [f"l{n}" for n in range(1, 9)]

COMMON = """
local comments = vim.rvim.comments
local out = {}
local function show(v) out[#out + 1] = v end
local function finish()
  local file = assert(io.open(vim.env.OUT, 'wb'))
  file:write(vim.json.encode(out))
  file:close()
end
local function where(c)
  if not c.found then return 'lost' end
  return ('%d-%d%s'):format(c.first, c.last, c.changed and ' changed' or '')
end
"""

# The comment is on the lines 3 and 4 and was sent. `after` is where it is then, and after an undo it is at "3-4" again.
PLACES = COMMON + """
local set = function(a, b, t) return function() vim.api.nvim_buf_set_lines(0, a, b, true, t) end end
local keys = function(k) return function() vim.cmd('normal! ' .. vim.keycode(k)) end end
vim.cmd('silent edit a.txt')
local id = comments.add('x', { first = 3, last = 4 }).id
comments.sent({ id }, 's')
for _, case in ipairs({
  { 'nothing', function() vim.cmd('let &undolevels = &undolevels') end },
  { 'lines above', set(2, 2, { 'n', 'n' }) },
  { 'first line', set(0, 0, { 'n' }) },
  { 'lines below', set(4, 4, { 'n' }) },
  { 'line between', set(3, 3, { 'n' }) },
  { 'three lines for two', set(2, 4, { 'a', 'b', 'c' }) },
  { 'one line for two', set(2, 4, { 'a' }) },
  { 'two lines for the first', set(2, 3, { 'a', 'b' }) },
  { 'two lines for the last', set(3, 4, { 'a', 'b' }) },
  { 'both deleted', set(2, 4, {}) },
  { 'dj', keys '3Gdj' },
  { 'dd', keys '3Gdd' },
  { 'O', keys '3GOnew<Esc>' },
  { 'o', keys '4Gonew<Esc>' },
  { 'cc', keys '3G2ccnew<Esc>' },
  { 'J from above', keys '2GJ' },
  { 'J with the line below', keys '4GJ' },
  { 'ddP', keys '3GddP' },
  { 'move', function() vim.cmd('3,4move 0') end },
  { 'copy', function() vim.cmd('3,4copy $') end },
  { 'substitute', function() vim.cmd('3,4s/l/L/') end },
  { 'filter', function() vim.cmd('silent 3,4!tr l L') end },
  { 'all lines new, the code moved', set(0, -1, { 'l3', 'l4', 'x', 'y', 'z' }) },
  { 'all lines new, no code', set(0, -1, { 'v', 'w', 'x', 'y', 'z', 'q' }) },
}) do
  case[2]()
  local then_ = where(comments.list({ buf = 0 })[1])
  vim.cmd('silent undo')
  local back = where(comments.list({ buf = 0 })[1])
  vim.cmd('silent! undo 0')
  show({ case[1], then_, back })
end
finish()
vim.cmd('qa!')
"""
PLACES_WANT = [
    ["nothing", "3-4", "3-4"],
    ["lines above", "5-6", "3-4"],
    ["first line", "4-5", "3-4"],
    ["lines below", "3-4", "3-4"],
    ["line between", "3-5 changed", "3-4"],
    ["three lines for two", "3-5 changed", "3-4"],
    ["one line for two", "3-3 changed", "3-4"],
    ["two lines for the first", "3-5 changed", "3-4"],
    ["two lines for the last", "3-5 changed", "3-4"],
    ["both deleted", "lost", "3-4"],
    ["dj", "lost", "3-4"],
    ["dd", "3-3 changed", "3-4"],
    ["O", "4-5", "3-4"],
    ["o", "3-4", "3-4"],
    ["cc", "3-3 changed", "3-4"],
    ["J from above", "2-3 changed", "3-4"],
    ["J with the line below", "3-4 changed", "3-4"],
    ["ddP", "3-4", "3-4"],
    ["move", "1-2", "3-4"],
    ["copy", "3-4", "3-4"],
    ["substitute", "3-4 changed", "3-4"],
    ["filter", "3-4 changed", "3-4"],
    ["all lines new, the code moved", "1-2", "3-4"],
    ["all lines new, no code", "lost", "3-4"],
]


class Project:
    def __init__(self, directory: Path) -> None:
        self.root = directory / "project"
        self.root.mkdir(parents=True)
        self.env = editor_env(BINARY, home=directory / "home")
        (directory / "home").mkdir()
        self.git("init", "-q", "-b", "main")
        self.write("a.txt", LINES)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")

    def git(self, *args: str) -> None:
        who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"]
        subprocess.run(["git", *who, *args], cwd=self.root, env=self.env, check=True, timeout=30)

    def write(self, name: str, lines: list[str]) -> None:
        (self.root / name).write_text("".join(line + "\n" for line in lines))

    def start(self, script: str, number: int = 0, **extra: str) -> subprocess.Popen:
        file = self.root.parent / f"script{number}.lua"
        file.write_text(script)
        env = self.env | {"OUT": str(self.root.parent / f"out{number}")} | extra
        command = [BINARY, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", str(file)]
        return subprocess.Popen(command, cwd=self.root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def lua(self, script: str, **extra: str) -> list:
        """What the editor shows with `show` until the script calls `finish`."""
        out = self.root.parent / "out0"
        out.unlink(missing_ok=True)
        editor = self.start(COMMON + script, **extra)
        try:
            said, _ = editor.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            editor.kill()
            raise
        assert out.exists(), said.decode(errors="replace")
        return json.loads(out.read_bytes())

    def cli(self, *args: str, status: int = 0, cwd: Path | None = None) -> str:
        command = [BINARY, "--comments", *args]
        done = subprocess.run(command, cwd=cwd or self.root, env=self.env, capture_output=True, text=True, timeout=30)
        assert done.returncode == status, (args, done)
        return done.stdout if status == 0 else done.stderr

    def listed(self, *args: str) -> list[dict]:
        return json.loads(self.cli("--json", *args))["comments"]


def check(what: str, got: object, want: object) -> None:
    assert got == want, f"{what}:\n  got  {got}\n  want {want}"


def places(project: Project) -> None:
    out = project.root.parent / "out0"
    editor = project.start(PLACES)
    said, _ = editor.communicate(timeout=60)
    assert out.exists(), said.decode(errors="replace")
    for got, want in zip(json.loads(out.read_bytes()), PLACES_WANT, strict=True):
        check("place", got, want)


def nothing_changes(project: Project) -> None:
    file = project.root.parent / "out0"
    script = """
      local names = { 'comments', 'restore', '_work' }
      vim.fn.writefile(vim.tbl_map(function(name)
        return tostring(package.loaded['vim.rvim.' .. name]) .. ' ' .. tostring(rawget(vim.rvim, name))
      end, names), vim.env.OUT)
      vim.cmd('qa!')
    """
    project.start(script).communicate(timeout=60)
    check("nothing is loaded at the start", file.read_text(), "nil nil\n" * 3)
    got = project.lua("""
      vim.cmd('silent edit a.txt')
      local tick = vim.b.changedtick
      local c = comments.add('two\\nlines \\t \\\\ ü', { first = 2 })
      comments.edit(c.id, 'new')
      comments.reply(c.id, 'more')
      show({ vim.b.changedtick == tick, vim.bo.modified, vim.fn.undotree().seq_last, #comments.list() })
      finish() vim.cmd('qa!')
    """)
    check("the buffer", got, [[True, False, 0, 1]])
    check("the file", (project.root / "a.txt").read_text().split(), LINES)
    status = subprocess.run(["git", "status", "--porcelain"], cwd=project.root, env=project.env, capture_output=True, text=True, timeout=30)
    check("the repository", status.stdout, "")
    [log] = (project.root.parent / "home/.local/state/rvim/comments").glob("*.log")
    check("the permissions", (log.stat().st_mode & 0o777, log.parent.stat().st_mode & 0o777), (0o600, 0o700))


def reload(project: Project) -> None:
    got = project.lua("""
      vim.o.autoread = true
      vim.cmd('silent edit a.txt')
      local a = comments.add('x', { first = 3 }).id
      local b = comments.add('y', { first = 6 }).id
      comments.sent({ a, b }, 's')
      vim.fn.writefile({ 'n', 'n', 'l1', 'l2', 'l3', 'l4', 'l5', 'l6 changed', 'l7', 'l8' }, 'a.txt')
      vim.cmd('silent checktime')
      show({ vim.fn.getline(5), vim.tbl_map(where, comments.list()) })
      vim.fn.writefile({ 'other' }, 'a.txt')
      vim.cmd('silent edit!')
      show(vim.tbl_map(where, comments.list({ buf = 0 })))
      finish() vim.cmd('qa!')
    """)
    check("reload", got, [["l3", ["5-5", "8-8 changed"]], ["lost", "lost"]])


def restart(project: Project) -> None:
    project.lua("""
      vim.cmd('silent edit a.txt')
      local c = comments.add('x', { first = 3, last = 4 })
      comments.sent({ c.id }, 'one session')
      comments.add('draft', { first = 8 })
      vim.api.nvim_buf_set_lines(0, 2, 4, true, { 'new code', 'in its place', 'here' })
      vim.api.nvim_buf_set_lines(0, 0, 2, true, {})
      vim.cmd('silent write')
      finish() vim.cmd('qa!')
    """)
    sent, draft = project.listed()
    check("sent", [sent[key] for key in ("first", "last", "found", "state", "session", "batch")], [1, 3, True, "changed", "one session", 1])
    check("its code", (sent["code"], sent["current"]), ("l3\nl4\n", "new code\nin its place\nhere\n"))
    check("draft", (draft["first"], draft["state"], draft["changed"]), (7, "draft", False))
    got = project.lua("vim.cmd('silent edit a.txt') show(vim.tbl_map(where, comments.list())) finish() vim.cmd('qa!')")
    check("the next editor", got, [["1-3 changed", "7-7"]])
    # What was never written does not count.
    project.lua("vim.cmd('silent edit a.txt | 1,3delete') comments.list() finish() vim.cmd('qa!')")
    check("after :qa!", project.listed()[0]["first"], 1)


def killed(project: Project) -> None:
    ready = project.root.parent / "ready"
    editor = project.start(COMMON + """
      vim.cmd('silent edit a.txt')
      comments.add('kept', { first = 3 })
      vim.fn.writefile({}, vim.env.READY)
    """, READY=str(ready))
    end = time.monotonic() + 30
    while not ready.exists() and time.monotonic() < end:
        time.sleep(0.05)
    editor.kill()
    editor.communicate(timeout=30)
    check("after a kill", [(c["text"], c["state"]) for c in project.listed()], [("kept", "draft")])
    [log] = (project.root.parent / "home/.local/state/rvim/comments").glob("*.log")
    with log.open("ab") as file:
        file.write(b"0123456789abcdef\treply\t1\t1\tag")
    check("half a line", len(project.listed()[0]["replies"]), 0)
    project.cli("reply", "c1", "whole")
    check("the next line", [r["text"] for r in project.listed()[0]["replies"]], ["whole"])


def together(project: Project) -> None:
    script = COMMON + """
      vim.cmd('silent edit a.txt')
      for i = 1, 30 do comments.add(vim.env.WHO .. i, { first = 1 + i % 8 }) end
      finish() vim.cmd('qa!')
    """
    project.lua("vim.cmd('silent edit a.txt') comments.add('first', { first = 1 }) finish() vim.cmd('qa!')")
    editors = [project.start(script, number, WHO=who) for number, who in enumerate("ab", 1)]
    for n in range(20):
        project.cli("reply", "c1", str(n))
    for editor in editors:
        said, _ = editor.communicate(timeout=60)
        assert editor.returncode == 0, said
    all_ = project.listed()
    check("numbers", [c["id"] for c in all_], list(range(1, 62)))
    for who in "ab":
        check(who, [c["text"] for c in all_ if c["text"][0] == who], [f"{who}{i}" for i in range(1, 31)])
    check("replies", [r["text"] for r in all_[0]["replies"]], [str(n) for n in range(20)])


def command_line(project: Project) -> None:
    check("no comments", project.cli(), f"no comments in {project.root.resolve()}\n")
    project.lua("""
      vim.cmd('silent edit a.txt')
      local a, b = comments.add('why?', { first = 3 }).id, comments.add('later', { first = 5, last = 6 }).id
      comments.sent({ a }, 's')
      finish() vim.cmd('qa!')
    """)
    want = "[c1] a.txt:3 (sent)\n> l3\nwhy?\n\n[c2] a.txt:5-6 (draft)\n> l5\n> l6\nlater\n"
    check("the list", project.cli(), want)
    check("one batch", [c["id"] for c in project.listed("--batch", "1")], [1])
    (project.root / "sub").mkdir()
    check("reply", project.cli("reply", "c1", "because", cwd=project.root / "sub"), "c1: the reply was added\n")
    check("answered", (project.listed()[0]["state"], project.listed()[0]["replies"][0]["by"]), ("answered", "agent"))
    check("no such comment", "there is no comment c9" in project.cli("reply", "c9", "x", status=1), True)
    check("not understood", "Usage:" in project.cli("--what", status=2), True)
    got = project.lua("""
      vim.cmd('silent edit a.txt')
      local c = comments.list()[1]
      show({ c.state, c.replies[1].text })
      comments.resolve(c.id)
      show(comments.list()[1].state)
      comments.resolve(c.id, false)
      show(comments.list()[1].state)
      comments.delete(c.id)
      show(#comments.list())
      show({ pcall(comments.reply, 77, 'x') })
      show({ pcall(comments.add, 'x', { first = 99 }) })
      vim.cmd('enew')
      show({ pcall(comments.add, 'x') })
      finish() vim.cmd('qa!')
    """)
    want = [["answered", "because"], "resolved", "answered", 1, [False, "there is no comment c77"], [False, "there are no lines 99 to 99"],
            [False, "the buffer has no file"]]
    check("the editor", got, want)


def renamed(project: Project) -> None:
    project.write("b.txt", ["b1", "b2"])
    project.lua("""
      vim.cmd('silent edit b.txt') comments.add('b', { first = 2 })
      vim.cmd('silent edit a.txt') comments.add('a', { first = 3 })
      finish() vim.cmd('qa!')
    """)
    (project.root / "a.txt").rename(project.root / "new name.txt")
    got = project.lua("""
      vim.cmd('silent edit b.txt')
      vim.api.nvim_buf_set_lines(0, 0, 0, true, { 'b0' })
      local ran = 0
      local timer = vim.uv.new_timer()
      timer:start(0, 1, function() ran = ran + 1 end)
      comments.locate(nil, function(err, all)
        timer:close()
        for _, c in ipairs(all or {}) do show({ c.file, where(c) }) end
        show(err or ran > 0)
        finish() vim.cmd('qa!')
      end)
    """)
    check("the new name", got, [["b.txt", "3-3"], ["new name.txt", "3-3"], True])
    check("remembered", [c["file"] for c in project.listed()], ["b.txt", "new name.txt"])


def main() -> None:
    cases = [places, nothing_changes, reload, restart, killed, together, command_line, renamed]
    with tempfile.TemporaryDirectory(prefix="rvim-comments-") as directory:
        for case in cases:
            case(Project(Path(directory).resolve() / case.__name__))
            print(f"rvim_comments_verify: {case.__name__}: ok", flush=True)


if __name__ == "__main__":
    main()
