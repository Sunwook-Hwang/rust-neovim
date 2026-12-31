#!/usr/bin/env python3
"""`vim.rvim.restore` brings the files of a project back, and leaves its repository as it is.

The tests of the crate `reovim-review` have the kinds of files and repositories. These cases need an editor: buffers with
and without changes, that input is not blocked, an editor that is killed while it records, and a full disk.

usage: rvim_restore_verify.py <binary>
"""

import json
import resource
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path

from _editor_env import editor_env

BINARY = str(Path(sys.argv[1]).resolve())
GIT = "/usr/bin/git"

COMMON = """
local restore = vim.rvim.restore
local out = {}
local function show(v) out[#out + 1] = v end
local function finish()
  local file = assert(io.open(vim.env.OUT, 'wb'))
  file:write(vim.json.encode(out))
  file:close()
  vim.cmd('qa!')
end
-- Calls a function of the module and waits for its answer.
local function get(name, ...)
  local args = { ... }
  local done, err, result = false, nil, nil
  args[#args + 1] = function(e, r) done, err, result = true, e, r end
  restore[name](unpack(args))
  assert(vim.wait(30000, function() return done end, 5), name)
  return result or err
end
"""


class Project:
    def __init__(self, directory: Path) -> None:
        self.root = directory / "project"
        self.root.mkdir(parents=True)
        (directory / "home").mkdir()
        self.env = editor_env(BINARY, home=directory / "home")
        self.store = directory / "home/.local/state/rvim/restore"
        self.git("init", "-q", "-b", "main")
        for name in "abc":
            self.write(name, f"{name} 1\n")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")
        self.write("a", "a 2\n")
        self.repository = self.state()

    def git(self, *args: str) -> str:
        who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "maintenance.auto=false"]
        command = [GIT, "--no-optional-locks", *who, *args]
        return subprocess.run(command, cwd=self.root, env=self.env, check=True, timeout=30, capture_output=True, text=True).stdout

    def write(self, name: str, text: str) -> None:
        (self.root / name).write_text(text)

    def text(self, name: str) -> str:
        return (self.root / name).read_text()

    def state(self) -> dict[str, tuple[int, bytes]]:
        files = (path for path in (self.root / ".git").rglob("*") if path.is_file())
        return {str(path): (path.stat().st_mtime_ns, path.read_bytes()) for path in files}

    def slow_git(self, seconds: float) -> dict[str, str]:
        """An environment in which writing files into the store takes time."""
        folder = self.root.parent / "bin"
        folder.mkdir(exist_ok=True)
        program = folder / "git"
        program.write_text(f'#!/bin/sh\ncase "$*" in *--stdin*) : >"$READY"; sleep {seconds};; esac\nexec {GIT} "$@"\n')
        program.chmod(0o755)
        return {"PATH": f"{folder}:{self.env['PATH']}", "READY": str(self.root.parent / "ready")}

    def start(self, script: str, before: Callable[[], None] | None = None, **extra: str) -> subprocess.Popen:
        file = self.root.parent / "script.lua"
        file.write_text(COMMON + script)
        env = self.env | {"OUT": str(self.root.parent / "out")} | extra
        command = [BINARY, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", str(file)]
        return subprocess.Popen(
            command, cwd=self.root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, preexec_fn=before
        )

    def lua(self, script: str, before: Callable[[], None] | None = None, **extra: str) -> list:
        out = self.root.parent / "out"
        out.unlink(missing_ok=True)
        editor = self.start(script, before, **extra)
        try:
            said, _ = editor.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            editor.kill()
            said, _ = editor.communicate()
        assert out.exists(), said.decode(errors="replace")
        return json.loads(out.read_bytes())


def check(what: str, got: object, want: object) -> None:
    assert got == want, f"{what}:\n  got  {got}\n  want {want}"


def buffers(project: Project) -> None:
    got = project.lua("""
      vim.o.autoread = true
      vim.cmd('silent edit b')
      vim.cmd('silent edit a')
      local point = get('record', { label = 'before' })
      show({ point.label, #point.left_out })
      for _, name in ipairs({ 'a', 'b', 'c', 'new' }) do vim.fn.writefile({ name .. ' damage' }, name) end
      vim.cmd('silent checktime')
      show(vim.fn.getline(1))
      vim.cmd('silent buffer b')
      vim.fn.setline(1, 'not saved')
      show(get('changes', point.id, {}).changes)
      show(get('read', point.id, 'b', {}).content)
      local one = get('restore', point.id, { files = { 'c' } })
      show({ one.written, one.removed, one.skipped })
      local done = get('restore', point.id, {})
      show({ done.written, done.removed, done.skipped })
      show({ vim.fn.getline(1), vim.fn.getbufline('a', 1)[1], vim.bo.modified })
      vim.cmd('silent edit!')
      get('restore', done.undo, {})
      show({ vim.fn.getline(1), vim.fn.getbufline('a', 1)[1] })
      local undoes = vim.tbl_map(function(p) return p.undoes == point.id end, get('list', {}).points)
      show(undoes)
      show(get('restore', 7, {}))
      finish()
    """)
    unsaved = {"file": "b", "reason": "a buffer has changes that are not saved"}
    names = [("a", "modified"), ("b", "modified"), ("c", "modified"), ("new", "added")]
    want = [
        ["before", 0],
        "a damage",
        [{"file": file, "status": status} for file, status in names],
        "b 1\n",
        [["c"], {}, {}],
        [["a"], ["new"], [unsaved]],
        ["not saved", "a 2", True],
        ["b damage", "a damage"],
        [False, True, True, False],
        "there is no restore point 7: No such file or directory (os error 2)",
    ]
    for got_, want_ in zip(got, want, strict=True):
        check("buffers", json.loads(json.dumps(got_).replace("[]", "{}")), want_)
    check("the undone files", [project.text(name) for name in ("a", "c", "new")], ["a damage\n", "c 1\n", "new damage\n"])
    check("the repository", project.state() == project.repository, True)


def input_is_not_blocked(project: Project) -> None:
    [longest, took, point] = project.lua(
        """
      local last, longest = vim.uv.hrtime(), 0
      local timer = vim.uv.new_timer()
      timer:start(0, 5, vim.schedule_wrap(function()
        local now = vim.uv.hrtime()
        last, longest = now, math.max(longest, now - last)
      end))
      local start = vim.uv.hrtime()
      local point = get('record', {})
      timer:close()
      show(longest / 1e6)
      show((vim.uv.hrtime() - start) / 1e6)
      show(type(point))
      finish()
    """,
        **project.slow_git(1.5),
    )
    check("recorded", point, "table")
    assert took > 1500, f"the recording took {took:.0f} ms, so this shows nothing"
    # A blocked editor would wait for all of it. A machine with much to do can stop any process for a moment.
    assert longest < 750, f"the editor did nothing for {longest:.0f} ms"


def killed(project: Project) -> None:
    project.lua("get('record', { label = 'whole' }) finish()")
    extra = project.slow_git(3)
    editor = project.start("restore.record({ label = 'half' }, function() end)", **extra)
    end = time.monotonic() + 30
    while not Path(extra["READY"]).exists() and time.monotonic() < end:
        time.sleep(0.02)
    editor.kill()
    editor.wait(timeout=30)
    editor.stdout.close()
    # The Git that it had started ends by itself, and has the store until then.
    time.sleep(3.5)
    got = project.lua("""
      vim.fn.writefile({ 'damage' }, 'a')
      show(vim.tbl_map(function(p) return p.label end, get('list', {}).points))
      get('record', { label = 'next' })
      show(get('restore', get('list', {}).points[2].id, {}).written)
      finish()
    """)
    check("after the kill", got, [["whole"], ["a"]])
    check("the file", project.text("a"), "a 2\n")
    check("the repository", project.state() == project.repository, True)
    [store] = project.store.iterdir()
    check("nothing is left", [path.name for path in store.iterdir() if path.name.startswith("tmp-")], [])


def full_disk(project: Project) -> None:
    project.write("large", "".join(f"{n * 7919 % 100003}\n" for n in range(20000)))

    def limit() -> None:
        resource.setrlimit(resource.RLIMIT_FSIZE, (20000, 20000))

    [failed] = project.lua("show(get('record', {})) finish()", limit)
    check("an error", (type(failed), str(failed).startswith("git ")), (str, True))
    [points, done] = project.lua("""
      show(#get('list', {}).points)
      local point = get('record', {})
      vim.fn.writefile({}, 'large')
      show(get('restore', point.id, {}).written)
      finish()
    """)
    check("later", (points, done), (0, ["large"]))
    check("the repository", project.state() == project.repository, True)


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="rvim-restore-") as directory:
        for case in (buffers, input_is_not_blocked, killed, full_disk):
            case(Project(Path(directory).resolve() / case.__name__))
            print(f"rvim_restore_verify: {case.__name__}: ok", flush=True)


if __name__ == "__main__":
    main()
