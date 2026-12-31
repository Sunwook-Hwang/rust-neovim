#!/usr/bin/env python3
"""What the editor says about a buffer without a name is what nvim says (#256).

`:bdelete` of a terminal made with nvim_open_term() in an unnamed buffer said "E89:  will be killed":
nvim prints a name that is not set as [NULL]. Every message about one buffer is asked for with an
unnamed terminal, job, changed, "nofile", "acwrite", "prompt" and "help" buffer, with and without
'hidden'; the commands that may leave the editor run in an editor of their own. The E484 of readdir() with a
long name is cut where nvim cuts it.
"""

import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out = {}
local function save() vim.fn.writefile(out, vim.env.OUT) end
vim.api.nvim_create_autocmd('VimLeavePre', { callback = function() out[#out + 1] = 'left the editor'; save() end })
local kinds = {
  term = function() vim.api.nvim_open_term(0, {}) end,
  job = function() vim.fn.jobstart({ 'sleep', '20' }, { term = true }); vim.cmd('0file') end,
}
for _, buftype in ipairs({ '', 'nofile', 'acwrite', 'prompt', 'help' }) do
  kinds['type ' .. buftype] = function()
    vim.bo.buftype = buftype
    vim.bo.modifiable = true
    vim.fn.setline(1, 'x')
  end
end
vim.cmd('sign define S text=x')
-- The message for a directory that cannot be opened is cut at 1024 bytes.
for _, length in ipairs(vim.env.ONLY and {} or { 10, 990, 1000, 1024, 3000 }) do
  for _, char in ipairs({ 'x', '漢' }) do
    local text = vim.fn.execute("call readdir('/no/" .. char:rep(math.floor(length / #char)) .. "')", 'silent!')
    out[#out + 1] = ('readdir %d %s | %d %s'):format(length, char, #text, vim.fn.sha256(text))
  end
end
local names = vim.tbl_keys(kinds)
table.sort(names)
for _, kind in ipairs(names) do
  for _, hidden in ipairs({ 'nohidden', 'hidden' }) do
    if not vim.env.ONLY or vim.env.ONLY == kind .. ' ' .. hidden then
      vim.cmd('silent! only! | set ' .. hidden .. ' | enew!')
      kinds[kind]()
      local buf = vim.api.nvim_get_current_buf()
      vim.fn.sign_place(3, '', 'S', buf, { lnum = 1 })
      local commands = vim.env.CMD and { vim.env.CMD } or {
        'bdelete', 'bwipeout', 'bunload', 'bdelete ' .. buf, 'enew', 'edit zz', 'sign place',
        'sign place buffer=' .. buf, 'sign jump 3 buffer=' .. buf, 'write', 'update', 'wall', 'file',
        'registers %', 'recover', 'checktime', 'bnext', 'confirm enew', 'confirm bdelete', 'edit',
      }
      for _, command in ipairs(commands) do
        if not vim.api.nvim_buf_is_valid(buf) then break end
        if vim.api.nvim_get_current_buf() ~= buf then vim.cmd('buffer! ' .. buf) end
        local _, text = pcall(vim.fn.execute, command)
        out[#out + 1] = kind .. ' ' .. hidden .. ' | ' .. command .. ' | ' .. tostring(text):gsub('\\n', '/')
      end
      pcall(vim.cmd, 'silent! bwipe! ' .. buf)
    end
  end
end
save()
vim.cmd('qa!')
"""
KINDS = ["term", "job", "type ", "type nofile", "type prompt"]
LEAVING = ["quit", "qall", "confirm qall", "wqall"]


def run(binary: str, **extra: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out"), **extra),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=60,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary} {extra}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return re.sub(r"//\d+:", "//PID:", out.read_text().replace(str(home), "HOME")).splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    runs = [{}] + [
        {"ONLY": f"{kind} {hidden}", "CMD": command}
        for kind in KINDS for hidden in ("nohidden", "hidden") for command in LEAVING
    ]  # fmt: skip
    with ThreadPoolExecutor(3) as pool:
        got = list(pool.map(lambda extra: run(rvim, **extra), runs))
        want = list(pool.map(lambda extra: run(str(oracle_path()), **extra), runs))
    failures = 0
    for extra, ours, theirs in zip(runs, got, want):
        for a, b in zip(ours, theirs) if len(ours) == len(theirs) else [(ours, theirs)]:
            if a != b:
                failures += 1
                print(f"FAIL {extra} rvim {a}\n     nvim {b}")
    told = sum(map(len, want))
    assert told > 200 and any("[NULL]" in line for line in want[0]), told
    print(f"messages about unnamed buffers: {told}, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
