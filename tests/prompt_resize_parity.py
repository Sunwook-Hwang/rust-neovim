#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for a terminal resize while a prompt waits for a key.

Each case leaves the editor at a blocking prompt (-- More --, hit-enter, confirm(), :s///c, input(),
inputlist(), number prompt, :!cmd output, swap-file ATTENTION, cmdline window, command line, :z=, ui2 windows), resizes the terminal
step by step, and compares the whole screen after every step, then the screen after the prompt is answered.

usage: prompt_resize_parity.py <binary> [case ...]
"""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

LINES = ":for i in range(60)|echo i.repeat('x',70)|endfor\r"
WIDTHS = [(60, 24), (100, 24), (50, 12), (80, 24)]
HEIGHTS = [(80, 14), (80, 30), (80, 8), (80, 24)]
BOTH = HEIGHTS + WIDTHS
# How long a screen must stay the same to be compared, in milliseconds; the second is for a retry.
SETTLE_MS = (400, 2500)
UI2 = ["-c", "lua require('vim._core.ui2').enable()"]
# Messages in their own window; it stays for longer than the test runs.
UI2_WINDOW = ["-c", "lua require('vim._core.ui2').enable({ msg = { targets = 'msg', msg = { timeout = 600000 } } })"]
MARKS = ["-c", "set hidden | for i in range(26) | exe (i % 5 + 1) .. 'mark ' .. nr2char(97 + i) | endfor"]
CHANGES = ["-c", "set hidden | call setline(1, range(60)) | for i in range(1, 40) | exe i | exe 'normal! x' | let &ul = &ul | endfor"]
# Two windows; the current one has more jumps than the screen has lines, the other one has a few.
JUMPS = ["-c", "set hidden | split | for i in range(1, 40) | exe 'normal! ' .. i .. 'G' | endfor"]
# As above, and a full tag stack.
TAGS = [*JUMPS, "-c", "call settagstack(win_getid(), {'items': map(range(1, 19), {_, n -> {'tagname': 't' .. n, 'from': [1, n, 1, 0]}})})"]
FILES = ["-c", "for i in range(2, 31) | exe 'badd f' .. i | endfor"]
AUTOCMDS = ["-c", "for i in range(60) | exe 'au User P' .. i .. ' echo 1' | endfor"]
CASES = {
    # name: (extra arguments, keys to the prompt, resizes, keys that answer it)
    "more": ([], [LINES], BOTH, ["q"]),
    "more-continue": ([], [LINES], HEIGHTS[:1], [" ", "G"]),
    "more-scrolled-back": ([], [LINES, "d", "d", "u", "k"], HEIGHTS, ["j", " ", "q"]),
    "more-help": ([], [LINES, "x"], HEIGHTS, ["q"]),
    "more-listing": ([], [":set all\r"], HEIGHTS, [" ", "q"]),
    # An autocommand of the resize puts another buffer in place of the one that the list is about.
    "more-marks-other-buffer": ([*MARKS, "-c", "au VimResized * ++once enew"], [":marks\r"], HEIGHTS[:2], ["G", "\r"]),
    # The list stands at a global mark: nvim reads a mark of the wiped buffer after it was freed.
    "more-marks-wiped": (["-c", MARKS[1].replace("97", "65"), "-c", "au VimResized * ++once enew | bwipe! #"], [":marks\r"], HEIGHTS[:2], ["G", "\r"]),
    "more-changes-other-buffer": ([*CHANGES, "-c", "au VimResized * ++once enew"], [":changes\r"], HEIGHTS[:2], ["G", "\r"]),
    "more-changes-wiped": ([*CHANGES, "-c", "au VimResized * ++once enew | bwipe! #"], [":changes\r"], HEIGHTS[:2], ["G", "\r"]),
    "more-jumps-other-window": ([*JUMPS, "-c", "au VimResized * ++once wincmd p"], [":jumps\r"], HEIGHTS[:2], ["G", "\r"]),
    "more-jumps-closed": ([*JUMPS, "-c", "au VimResized * ++once close!"], [":jumps\r"], HEIGHTS[:2], ["G", "\r"]),
    "more-tags-other-window": ([*TAGS, "-c", "au VimResized * ++once wincmd p"], [":for i in range(9) | echo i | endfor | tags\r"], HEIGHTS[:1], ["G"]),
    "more-tags-closed": ([*TAGS, "-c", "au VimResized * ++once close!"], [":for i in range(9) | echo i | endfor | tags\r"], HEIGHTS[:1], ["G"]),
    "more-ls-wiped": ([*FILES, "-c", "au VimResized * ++once exe 'bwipe!' join(range(2, 30))"], [":ls\r"], HEIGHTS[:1], ["G"]),
    "more-ls-by-time-wiped": ([*FILES, "-c", "au VimResized * ++once exe 'bwipe!' join(range(2, 30))"], [":ls t\r"], HEIGHTS[:1], ["G"]),
    "more-tabs-closed": (["-c", "for i in range(15) | tab split | endfor", "-c", "au VimResized * ++once tabonly!"], [":tabs\r"], HEIGHTS[:1], ["G"]),
    "more-autocmds": (AUTOCMDS, [":au User\r"], HEIGHTS[:2], ["G"]),
    "more-autocmds-added": ([*AUTOCMDS, "-c", "au VimResized * ++once for i in range(300) | exe 'au User N' .. i .. ' echo 2' | endfor"], [":au User\r"], HEIGHTS[:2], ["G"]),
    "hit-enter": ([], [":echo 'one\\ntwo\\nthree'\r"], BOTH, ["\r"]),
    "hit-enter-after-more": ([], [LINES, "G"], BOTH, ["\r"]),
    "hit-enter-g-less": ([], [":echo 'one\\ntwo\\nthree'\r", "\r", "g<"], BOTH, ["\r"]),
    "confirm": ([], [":call confirm('Really?', \"&Yes\\n&No\")\r"], BOTH, ["y"]),
    "confirm-long": ([], [":call confirm(join(range(20), \"\\n\"), \"&Yes\\n&No\")\r"], BOTH, ["y"]),
    "substitute": ([], [":%s/line/LINE/gc\r"], BOTH, ["y", "n", "q"]),
    "input": ([], [":let x = input('name: ')\r", "abc"], BOTH, ["d\r"]),
    "inputlist": ([], [":let x = inputlist(['pick', '1. a', '2. b', '3. c'])\r", "2"], BOTH, ["\r"]),
    "spell": ([], [":set spell\r", "ihelllo\x1b", "z="], BOTH, ["1\r"]),
    "getchar": ([], [":let x = getchar()\r"], BOTH, ["a"]),
    "shell": ([], [":!printf 'a\\nb\\nc\\n'\r"], BOTH, ["\r"]),
    "shell-long": ([], [":!seq 40\r"], BOTH, ["\r"]),
    "cmdwin": ([], [":echo 1\r", "q:"], BOTH, [":q\r"]),
    "cmdline": ([], [":echo 'partial"], BOTH, ["'\r"]),
    "cmdline-wrapped": ([], [":echo '" + "abcdefghi " * 12], BOTH, ["'\r"]),
    "incsearch": ([], ["/line 7"], BOTH, ["\r"]),
    "cmdline-after-messages": ([], [":echo 'one\\ntwo\\nthree'\r", ":echo 'partial"], BOTH, ["'\r"]),
    "swap": (["-c", "set shortmess-=A"], [":edit held.txt\r"], BOTH, ["q"]),
    "cmdheight0-more": (["-c", "set cmdheight=0"], [LINES], BOTH, ["q"]),
    "cmdheight0-hit-enter": (["-c", "set cmdheight=0"], [":echo 'one\\ntwo'\r"], BOTH, ["\r"]),
    "cmdheight3-more": (["-c", "set cmdheight=3"], [LINES], BOTH, ["q"]),
    "exmode": ([], ["gQ", "echo 'one'\r", "echo 'two'\r"], BOTH, ["visual\r"]),
    "ext-messages": (UI2, [LINES], BOTH, ["q"]),
    "ext-messages-confirm": (UI2, [":call confirm('Really?', \"&Yes\\n&No\")\r"], BOTH, ["y"]),
    "ext-messages-confirm-long": (UI2, [":call confirm(join(range(9), \"\\n\"), \"&Yes\\n&No\")\r"], BOTH, ["y"]),
    "ext-messages-substitute": (UI2, [":%s/line/LINE/gc\r"], BOTH, ["y", "q"]),
    "ext-messages-echo": (UI2, [":echo 'one\\ntwo\\nthree'\r"], BOTH, ["j"]),
    "ext-messages-pager": (UI2, [LINES, "g<"], BOTH, ["q"]),
    "ext-messages-input": (UI2, [":let x = input('name: ')\r", "abc"], BOTH, ["d\r"]),
    "ext-messages-inputlist": (UI2, [":let x = inputlist(['pick', '1. a', '2. b'])\r", "2"], BOTH, ["\r"]),
    "ext-messages-cmdline": (UI2, [":echo '" + "abcdefghi " * 12], BOTH, ["'\r"]),
    "ext-messages-incsearch": (UI2, ["/line 7"], BOTH, ["\r"]),
    "ext-messages-showcmd": ([*UI2, "-c", "set showcmd ruler laststatus=0"], ["2d"], BOTH, ["d"]),
    "ext-messages-cmdheight0": ([*UI2, "-c", "set cmdheight=0"], [":echo 'one\\ntwo'\r"], BOTH, ["j"]),
    "ext-messages-window": (UI2_WINDOW, [":echo 'one\\ntwo\\nthree'\r"], BOTH, ["j"]),
    "ext-messages-window-confirm": (UI2_WINDOW, [":call confirm('Really?', \"&Yes\\n&No\")\r"], BOTH, ["y"]),
    # The prompt comes while the line of dashes above or below the current line is written.
    "z-equals-first-dashes": ([], [":30z=46\r"], [(60, 24)], [" ", "q"]),
    "z-equals-second-dashes": ([], [":30z=42\r"], [(100, 24), (60, 24)], [" ", "q"]),
}


# nvim reads the tag stack of the closed window after it was freed: it has to show what it shows when
# the window stays.
NVIM_CASE = {
    "more-tags-closed": "more-tags-other-window",
    # Its table of autocommands moves while the list is at the prompt: nvim can end there.
    "more-autocmds-added": "more-autocmds",
}
# nvim goes on from a buffer or a tab page that it freed: here the list has to come to this last row.
LAST_ROW = {
    "more-ls-wiped": '"f31"',
    "more-ls-by-time-wiped": '"f31"',
    "more-tabs-closed": ">   text.txt",
    "more-autocmds-added": "N299",
}


# Runs in the oracle, whose terminal emulator shows the editor under test.
DRIVER = r"""
local job = vim.json.decode(table.concat(vim.fn.readfile(vim.env.JOB), '\n'))
vim.o.columns, vim.o.lines = 200, 60

local function open(command, env)
  local self = { buf = vim.api.nvim_create_buf(false, true) }
  self.win = vim.api.nvim_open_win(self.buf, true, { relative = 'editor', row = 0, col = 0, width = 80, height = 24 })
  self.channel = vim.fn.jobstart(command, { term = true, env = env, clear_env = true, cwd = job.cwd })
  return self
end

-- The screen once it is stable. A blank one counts, except while the editor starts.
local function screen(self, starting)
  local last, since = nil, vim.uv.now()
  vim.wait(20000, function()
    local lines = vim.api.nvim_buf_get_lines(self.buf, 0, -1, false)
    for i, line in ipairs(lines) do lines[i] = line:gsub('%s+$', '') end
    local now = table.concat(lines, '\n')
    if now ~= last then
      last, since = now, vim.uv.now()
    end
    return (not starting or last:find('%S')) and vim.uv.now() - since > job.settle
  end, 20)
  return last
end

local holder
if job.holder then
  holder = open(job.holder, job.env)
  screen(holder, true)
end
local terminal, out = open(job.command, job.env), {}
screen(terminal, true)
for _, step in ipairs(job.steps) do
  if step.keys then
    vim.fn.chansend(terminal.channel, step.keys)
  else
    vim.api.nvim_win_set_config(terminal.win, { width = step.width, height = step.height })
  end
  out[#out + 1] = screen(terminal)
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
for _, editor in ipairs({ terminal, holder }) do
  vim.fn.jobstop(editor.channel)
  vim.fn.jobwait({ editor.channel }, 1000)
end
"""


def play(binary: Path, name: str, home: Path, settle: int) -> list[tuple[str, str]]:
    args, keys, sizes, answers = CASES[name]
    home.mkdir(parents=True)
    (home / "text.txt").write_text("".join(f"line {n} text\n" for n in range(1, 60)), encoding="utf-8")
    (home / "driver.lua").write_text(DRIVER, encoding="utf-8")
    steps = [{"keys": key} for key in keys]
    steps += [{"width": width, "height": height} for width, height in sizes]
    steps += [{"keys": key} for key in answers]
    oracle = pinned_nvim()
    job = {
        "cwd": str(home), "steps": steps, "settle": settle,
        # ui2 highlights the command line with the "vim" parser: both editors use the oracle's.
        "command": [str(binary), "--clean", "--cmd", f"set rtp+={oracle.parents[1] / 'lib/nvim'}",
                    "-n", "text.txt", *args],
        "env": editor_env(binary, home, TERM="xterm-256color", SHELL="/bin/sh"),
    }
    if name == "swap":
        (home / "held.txt").write_text("held\n", encoding="utf-8")
        job["holder"] = [str(binary), "--clean", "held.txt"]
    (home / "job.json").write_text(json.dumps(job), encoding="utf-8")
    result = subprocess.run(
        [str(oracle), "--clean", "-l", "driver.lua"], cwd=home, capture_output=True, text=True, timeout=600,
        env=editor_env(oracle, home, JOB=str(home / "job.json"), OUT=str(home / "out.json")),
    )
    if not (home / "out.json").is_file():
        raise SystemExit(f"{name}: {binary}: no result\n{result.stderr[-2000:]}")
    return list(zip(steps, json.loads((home / "out.json").read_text(encoding="utf-8")), strict=True))


def play_both(binary: Path, names: list[str], directory: Path, settle: int) -> dict[str, list]:
    """For each case: (step, nvim's screen, the editor's screen) of every step."""
    with ThreadPoolExecutor(8) as pool:
        results = {name: [pool.submit(play, editor, case, directory / name / who / "home", settle)
                          for who, editor, case in (("a", pinned_nvim(), NVIM_CASE.get(name, name)), ("b", binary, name))]
                   for name in names}
    return {name: [(step, expected, actual) for (step, expected), (_, actual) in
                   zip(want.result(), got.result(), strict=True)] for name, (want, got) in results.items()}


def agree(name: str, steps: list) -> bool:
    if name in LAST_ROW:
        last = steps[-1][2]
        return LAST_ROW[name] in last and "E685" not in last
    return all(want == got for _, want, got in steps)


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    names = sys.argv[2:] or list(CASES)
    failed = names
    with tempfile.TemporaryDirectory(prefix="prompt-resize-") as directory:
        # On a busy machine a screen can rest before it is finished: a difference counts when it is
        # still there after a longer wait.
        for settle in SETTLE_MS:
            played = play_both(binary, failed, Path(directory).resolve() / str(settle), settle)
            failed = [name for name, steps in played.items() if not agree(name, steps)]
            if not failed:
                break
    for name in failed:
        step, want, got = next((entry for entry in played[name] if entry[1] != entry[2]), played[name][-1])
        print(f"{name}: {step}\n--- nvim\n{want}\n--- rvim\n{got}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(names)} prompts differ after a resize: {' '.join(failed)}")
    print(f"PASS: {len(names)} prompts redraw as nvim does when the terminal is resized")


if __name__ == "__main__":
    main()
