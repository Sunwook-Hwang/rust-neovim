#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for keys that a prompt gets in parts, or after keys that it skips.

`get_keystroke()` (-- More --) counts only the bytes of its latest read: a mouse key that it skips can
take more bytes than that, and nvim's length is negative then. Each case brings the editor to a prompt,
gives it input piece by piece (`nvim_input()` in one call, so what one read sees does not depend on the
load, or the bytes a terminal sends) and compares the whole screen after every piece. No editor may end.

The editor says when it waits for input again, so a step takes as long as the editor needs for it.
Cases that differ run again with a fixed wait after each step. At most EDITORS editors run at a time.

usage: prompt_split_keys_parity.py <binary> [case ...]
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ORACLE = pinned_nvim()

EDITORS = 3
# How long a screen must stay the same to be compared, in milliseconds. None: until the editor waits for
# input, and a moment for its terminal; the others are for a retry.
SETTLE_MS = (None, 250, 2000)
# At -- More -- get_keystroke() skips mouse keys and waits 100 ms for the rest of a key again and again, which
# neither the screen nor the event loop tells. From the first mouse key on, the pieces come this far apart, which
# is in the middle of such a wait.
SKIPPED_MS = 150


class Part(bytes):
    """Input that ends in the middle of a key: the next piece comes after the editor stopped waiting for the rest."""


WHEEL, DRAG = "<ScrollWheelDown><5,5>", "<RightDrag><5,5>"
# Prompts: (extra arguments, keys to the prompt, keys after the input).
PROMPTS = {
    "more": ([], [":for i in range(200)|echo i|endfor\r"], ["q", ":echo mode(1)\r"]),
    "more-scrolled": ([], [":for i in range(200)|echo i|endfor\r", "d", "d", "u"], ["q", ":echo mode(1)\r"]),
    "hit-enter": ([], [":echo 'one\\ntwo\\nthree'\r"], ["\r", ":echo mode(1)\r"]),
    "confirm": ([], [":let x = confirm('Really?', \"&Yes\\n&No\\n&Jump\")\r"], ["y", "\r", ":echo x\r"]),
    "substitute": ([], [":%s/line/LINE/gc\r"], ["y", "q", ":echo getline(1, 9)\r"]),
    "yes-no": ([], [":4,2delete\r"], ["y", ":echo line('$')\r"]),
    # This prompt shows each mouse key until a -- More -- prompt comes, which gets the keys that are not in the
    # typeahead yet. How many of a long burst are there depends on how much one read takes: what is free in
    # nvim's typeahead buffer, after typed keys that went through it or after a mapping that made it larger.
    "yes-no-after-keys": ([], ["l" * 40, "h" * 40, ":4,2delete\r"], ["y", ":echo line('$')\r"]),
    "yes-no-after-mapping": (["-c", f"nnoremap Q :let x = '{'x' * 400}'<CR>:4,2delete<CR>"], ["Q"],
                             ["y", ":echo line('$')\r"]),
    "input": ([], [":let x = input('name: ')\r"], ["d\r", ":echo strtrans(x)\r"]),
    "inputlist": ([], [":let x = inputlist(['pick', '1. a', '2. b', '3. c'])\r"], ["2\r", ":echo x\r"]),
    "getchar": ([], [":let x = getchar()\r"], ["a", "\x1b", ":echo x v:mouse_lnum\r"]),
    "getcharstr": ([], [":let x = getcharstr()\r"], ["a", "\x1b", ":echo strtrans(x)\r"]),
    "getchar-loop": ([], [":let x = map(range(4), 'strtrans(getcharstr())')\r"], ["abcd", "\x1b", ":echo x\r"]),
    "spell": ([], [":set spell\r", "ihelllo\x1b", "z="], ["1\r", ":echo getline(1)\r"]),
    "debug": ([], [":debug echo 'debugged'\r"], ["\x15cont\r", ":echo mode(1)\r"]),
    "swap": (["-c", "set shortmess-=A"], [":edit held.txt\r"], ["q", ":echo mode(1)\r"]),
    "replace": ([], ["r"], ["\x1b", ":echo getline(1)\r"]),
    "literal": ([], ["i\x16"], ["\x1b", ":echo strtrans(getline(1))\r"]),
    "digraph": ([], ["i\x0b"], ["\x1b\x1b", ":echo strtrans(getline(1))\r"]),
}
# Input: pieces for `nvim_input()`, or bytes from the terminal. The buffer of get_keystroke() has room
# for 48 bytes at first, so a key after 16 mouse keys comes with a read of its own.
INPUTS = {
    "skipped-then-key": [WHEEL * 16 + "j", "j", "<Down>", "j"],
    "skipped-then-keys": [WHEEL * 16 + "jj", "j", "<Down>", "j"],
    "skipped-then-character": [WHEEL * 16 + "é", "j", "<Down>", "j"],
    "skipped-then-short-reads": [DRAG * 16 + "j", "j", "é", WHEEL, "j"],
    "skipped-many": [WHEEL * 64, "j", "j", WHEEL, "j"],
    "skipped-many-then-key": [WHEEL * 63 + "d", "j", "<Up>", "j"],
    "skipped-few-then-key": [WHEEL * 3 + "j", "j"],
    "modifiers": [WHEEL * 14 + "<C-ScrollWheelDown><5,5>" + "j", "<Down>", "j", "<S-Down>", "<D-j>"],
    "split-character": [Part(b"\xc3"), b"\xa9", "j", "jj"],
    "split-long-character": [Part(b"\xf0\x9f"), b"\x98\x80", "j", "jj"],
    "characters": ["é", "한", "😀", "e\u0301"],
    "special-bytes": [Part(b"\x80"), Part(b"\x80\xfd"), "<Nul>", "j"],
    "focus": ["<FocusLost>", "<FocusGained>", WHEEL + "<FocusGained>" + "j"],
    "terminal-wheel": [("tty", "\x1b[<65;5;5M" * 40), ("tty", "j")],
    "terminal-drag": [("tty", "\x1b[<2;5;5M" + "\x1b[<34;6;6M\x1b[<34;7;7M" * 8), ("tty", "\x1b[<2;7;7m"), ("tty", "j")],
    "terminal-paste": [("tty", "\x1b[200~jé\x1b[201~"), ("tty", "j")],
    "terminal-split": [("tty", Part(b"\x1b[<65;5")), ("tty", ";5M"), ("tty", "\x1b[I\x1b[O"), ("tty", "\x1b[1;5B"), ("tty", "j")],
}
# The other prompts read a key by another way: one long and one short burst, and whatever comes in parts.
FOR_ALL = ["skipped-then-key", "skipped-many-then-key", "modifiers", "split-character", "characters",
           "special-bytes", "focus", "terminal-wheel", "terminal-drag", "terminal-paste", "terminal-split"]
CASES = {f"{prompt}/{given}": (prompt, given) for prompt in PROMPTS
         for given in (INPUTS if prompt.startswith("more") else FOR_ALL)}

# In the editor under test: gives each line it reads from the port FEED to nvim_input(). It answers an empty
# line when the editor waits for input after it took all that came before: its event loop had nothing to do
# for the most part of the time between two calls of the timer.
FEEDER = r"""
local tcp, timer, rest = vim.uv.new_tcp(), vim.uv.new_timer(), ''
vim.uv.loop_configure('metrics_idle_time')
local function when_idle(call)
  local before = vim.uv.metrics_idle_time()
  timer:start(2, 0, function()
    if vim.uv.metrics_idle_time() - before > 1e6 then
      call()
    else
      when_idle(call)
    end
  end)
end
tcp:connect('127.0.0.1', tonumber(vim.env.FEED), function(failed)
  assert(not failed, failed)
  tcp:read_start(function(_, bytes)
    rest = rest .. (bytes or '')
    for line in rest:gmatch('(.-)\n') do
      if line == '' then
        when_idle(function() tcp:write('\n') end)
      else
        vim.api.nvim_input((line:gsub('%x%x', function(hex) return string.char(tonumber(hex, 16)) end)))
      end
    end
    rest = rest:match('[^\n]*$')
  end)
end)
"""

# Runs in the oracle, whose terminal emulators show the editors under test: EDITORS jobs at a time.
DRIVER = r"""
local jobs = vim.json.decode(table.concat(vim.fn.readfile(vim.env.JOBS), '\n'))
vim.o.columns, vim.o.lines = 200, 60
-- In milliseconds: the terminal emulator shows its output after 10; a key goes to the editor and back in less
-- than TRAVEL (or three times what it took before); a part of a key was given up by the
-- terminal ('ttimeoutlen' is 50) and by get_keystroke() (100).
local SHOWN, TRAVEL, KEY_ENDS, INPUT_ENDS = 12, 16, 65, 110

local function sleep(ms)
  local co = coroutine.running()
  vim.defer_fn(function() assert(coroutine.resume(co)) end, ms)
  coroutine.yield()
end

local function open(job, command)
  local self = { job = job, output = 0, lag = 0, buf = vim.api.nvim_create_buf(false, true) }
  if job.feeder then
    local server = vim.uv.new_tcp()
    server:bind('127.0.0.1', 0)
    job.env.FEED = tostring(server:getsockname().port)
    server:listen(1, function()
      self.peer = vim.uv.new_tcp()
      server:accept(self.peer)
      server:close()
      self.peer:read_start(function(_, bytes) self.waits = self.waits or bytes ~= nil end)
    end)
  end
  self.win = vim.api.nvim_open_win(self.buf, true, { relative = 'editor', row = 0, col = 0, width = job.size[1], height = job.size[2] })
  self.channel = vim.fn.jobstart(command, {
    term = true, env = job.env, clear_env = true, cwd = job.cwd,
    on_stdout = function() self.output = vim.uv.now() end,
    on_exit = function(_, code) self.ended = code end,
  })
  return self
end

local function text(self)
  local lines = vim.api.nvim_buf_get_lines(self.buf, 0, -1, false)
  for i, line in ipairs(lines) do lines[i] = line:gsub('%s+$', '') end
  return table.concat(lines, '\n')
end

-- Gives the FEEDER of the editor a line; it answers an empty one by `self.waits`.
local function tell(self, line)
  while not self.peer and not self.ended do sleep(3) end
  if self.peer then self.peer:write(line .. '\n') end
end

-- The screen after `act`, which stays the same for `settle` milliseconds.
local function settled(self, settle, starting, act)
  local last, since, ends = nil, vim.uv.now(), vim.uv.now() + 20000
  if act then act() end
  repeat
    sleep(5)
    local now = text(self)
    if now ~= last then last, since = now, vim.uv.now() end
  until vim.uv.now() > ends or ((not starting or last:find('%S')) and vim.uv.now() - since > settle)
  return last
end

-- The screen after `act`, when the editor waits for input again.
local function answered(self, act, by_terminal, part)
  local sent, asked, waits = vim.uv.now(), false, nil
  self.output = 0
  if act then act() end
  repeat
    sleep(2)
    local now, travel = vim.uv.now(), math.max(TRAVEL, 3 * self.lag)
    if by_terminal and not part and self.output > 0 and not asked then
      self.lag = math.max(self.lag, self.output - sent)
    end
    -- What comes by the terminal is on its way, until there is an answer or none is expected any more.
    if not asked and (not by_terminal or now - sent > (part and KEY_ENDS or self.output > 0 and 0 or travel)) then
      asked, self.waits = true, false
      tell(self, '')
    end
    waits = waits or asked and self.waits and now
  until self.ended or now - sent > 20000
    or waits and now - waits > travel / 2 and now - self.output > SHOWN and now - sent > (part and not by_terminal and INPUT_ENDS or 0)
  return text(self)
end

local function close(self)
  if self.peer then self.peer:close() end
  vim.fn.jobstop(self.channel)
  local ends = vim.uv.now() + 1000
  while not self.ended and vim.uv.now() < ends do sleep(3) end
  vim.api.nvim_buf_delete(self.buf, { force = true })
end

local function run(job)
  local holder
  if job.holder ~= vim.NIL then
    holder = open({ env = job.env, cwd = job.cwd, size = job.size }, job.holder)
    settled(holder, 250, true)
  end
  local terminal, out = open(job, job.command), {}
  local quick = job.settle == vim.NIL
  if quick then
    answered(terminal, nil, false)
  else
    settled(terminal, job.settle, true)
  end
  for i, step in ipairs(job.steps) do
    local function act()
      if step.width then
        vim.api.nvim_win_set_config(terminal.win, { width = step.width, height = step.height })
      elseif step.keys then
        pcall(vim.fn.chansend, terminal.channel, step.keys)
      else
        tell(terminal, step.feed)
      end
    end
    local shown
    if quick and not step.settle then
      shown = answered(terminal, act, step.keys ~= nil, step.part)
    else
      shown = settled(terminal, step.settle or job.settle, false, act)
    end
    out[i] = terminal.ended and ('ENDED %d\n%s'):format(terminal.ended, shown) or shown
  end
  close(terminal)
  if holder then close(holder) end
  return out
end

local results, working, next_job, failure = {}, 0, 1, nil
for _ = 1, math.min(tonumber(vim.env.EDITORS), #jobs) do
  working = working + 1
  coroutine.wrap(function()
    while jobs[next_job] do
      local i = next_job
      next_job = i + 1
      local ok, result = xpcall(run, debug.traceback, jobs[i])
      if not ok then failure = result end
      results[i] = result
    end
    working = working - 1
  end)()
end
vim.wait(600000, function() return working == 0 or failure ~= nil end, 20)
if failure or working > 0 then error(failure or 'the editors did not finish') end
vim.fn.writefile({ vim.json.encode(results) }, vim.env.OUT)
"""


def job(binary: Path, command: list[str], steps: list[dict], home: Path, settle: int | None, *, size: tuple[int, int] = (80, 24),
        holder: list[str] | None = None, feeder: bool = False, **env: str) -> dict:
    """An editor in a terminal of `size`, and what it gets. Without `settle` it must be one that runs FEEDER."""
    return {
        "cwd": str(home), "steps": steps, "settle": settle, "command": command, "holder": holder, "size": size, "feeder": feeder,
        "env": editor_env(binary, home, TERM="xterm-256color", SHELL="/bin/sh", **env),
    }


def drive_all(jobs: list[dict], home: Path) -> list[list[str]]:
    """For each job the screen of its editor after every step."""
    (home / "driver.lua").write_text(DRIVER, encoding="utf-8")
    (home / "jobs.json").write_text(json.dumps(jobs), encoding="utf-8")
    result = subprocess.run(
        [str(ORACLE), "--clean", "-l", "driver.lua"], cwd=home, capture_output=True, text=True, timeout=620,
        env=editor_env(ORACLE, home, JOBS=str(home / "jobs.json"), OUT=str(home / "out.json"), EDITORS=str(EDITORS)),
    )
    if not (home / "out.json").is_file():
        raise SystemExit(f"{home}: no result\n{result.stderr[-2000:]}")
    return json.loads((home / "out.json").read_text(encoding="utf-8"))


def drive(binary: Path, command: list[str], steps: list[dict], home: Path, settle: int, **options) -> list[str]:
    """The screen of the editor in a terminal after every step."""
    return drive_all([job(binary, command, steps, home, settle, **options)], home)[0]


def case_job(binary: Path, name: str, home: Path, settle: int | None) -> dict:
    prompt, given = CASES[name]
    args, keys, answers = PROMPTS[prompt]
    home.mkdir(parents=True)
    (home / "text.txt").write_text("".join(f"line {n} text\n" for n in range(1, 60)), encoding="utf-8")
    (home / "feeder.lua").write_text(FEEDER, encoding="utf-8")
    steps = [{"keys": key, "part": key.endswith("\x1b")} for key in keys]
    skips = False
    for piece in INPUTS[given]:
        by_terminal = isinstance(piece, tuple)
        piece = piece[1] if by_terminal else piece
        step = {"part": isinstance(piece, Part)}
        if by_terminal:
            step["keys"] = piece.decode() if isinstance(piece, bytes) else piece
        else:
            step["feed"] = (piece if isinstance(piece, bytes) else piece.encode()).hex()
        skips = skips or prompt.startswith("more") and any(key in str(piece) for key in ("<5,5>", "[<"))
        if skips and settle is None:
            step["settle"] = SKIPPED_MS
        steps.append(step)
    steps += [{"keys": key, "part": key.endswith("\x1b")} for key in answers]
    command = [str(binary), "--clean", "--cmd", "set mouse=ar noruler", "--cmd", "luafile feeder.lua",
               "--cmd", f"set rtp+={ORACLE.parents[1] / 'lib/nvim'}", "-n", "text.txt", *args]
    holder = None
    if prompt == "swap":
        (home / "held.txt").write_text("held\n", encoding="utf-8")
        holder = [str(binary), "--clean", "held.txt"]
    return job(binary, command, steps, home, settle, holder=holder, feeder=True)


def play_both(binary: Path, names: list[str], directory: Path, settle: int | None) -> dict[str, list]:
    """For each case: (step, nvim's screen, the editor's screen) of every step."""
    jobs = [case_job(editor, name, directory / name / who / "home", settle)
            for name in names for who, editor in (("a", ORACLE), ("b", binary))]
    screens = drive_all(jobs, directory)
    return {name: [(str(step), *pair) for step, *pair in zip(jobs[2 * i]["steps"], screens[2 * i], screens[2 * i + 1], strict=True)]
            for i, name in enumerate(names)}


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    names = sys.argv[2:] or list(CASES)
    failed, ended, attempts = names, set(), 0
    with tempfile.TemporaryDirectory(prefix="prompt-split-keys-") as scratch:
        # nvim reads outside of its buffer when it skips keys at -- More --: on Linux that ends it in some runs, so it
        # is asked more often there.
        for settle in SETTLE_MS * (3 if sys.platform == "linux" else 1):
            attempts += 1
            results = play_both(binary, failed, Path(scratch) / str(attempts), settle)
            ended |= {name for name in failed if any(got.startswith("ENDED") for _, _, got in results[name])}
            failed = [name for name in failed if any(want != got for _, want, got in results[name]) or name in ended]
            if not failed:
                break
            print(f"prompt_split_keys_parity: {len(failed)} cases differ (settle {settle}): {' '.join(failed)}", flush=True)
    for name in failed:
        step, want, got = next((r for r in results[name] if r[1] != r[2]), results[name][-1])
        print(f"{name}: after {step}\n--- nvim\n{want}\n--- {binary.name}\n{got}")
    if failed:
        raise SystemExit(f"{len(failed)} of {len(names)} cases differ, {len(ended)} ended the editor: {' '.join(failed)}")
    print(f"prompt_split_keys_parity: ok ({len(names)} cases)")


if __name__ == "__main__":
    main()
