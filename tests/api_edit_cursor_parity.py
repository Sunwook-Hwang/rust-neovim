"""API edits leave every window's cursor where nvim 0.12.6 does.

nvim_buf_set_text wrote the cursor computed before its column check back over the checked one:
a cursor inside the replaced text stayed past the end of the line, and an edit that joined the
cursor's last line to the one above threw E315. Every edit function runs here
against cursors in the current window, a second window and a window in another tab page, in
Normal, Insert and Visual mode, with 'virtualedit' and with closed folds.

Usage: api_edit_cursor_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
local api, out = vim.api, {}
local TEXT = { 'alpha beta', '한글 text', '', 'delta', '\tomega tail' }
local buf
local function text(sr, sc, er, ec, ...)
  local new = { ... }
  return function() api.nvim_buf_set_text(buf, sr, sc, er, ec, new) end
end
local function set_lines(first, last, ...)
  local new = { ... }
  return function() api.nvim_buf_set_lines(buf, first, last, false, new) end
end
local function lsp(sr, sc, er, ec, new)
  local range = { start = { line = sr, character = sc }, ['end'] = { line = er, character = ec } }
  return function()
    vim.lsp.util.apply_text_edits({ { range = range, newText = new } }, buf, 'utf-8')
  end
end
local edits = {
  { 'text delete in line', text(0, 2, 0, 9) },
  { 'text shorter', text(0, 0, 0, 10, 'xy') },
  { 'text empty the line', text(0, 0, 0, 10, '') },
  { 'text longer', text(0, 3, 0, 4, 'LONGER') },
  { 'text multibyte', text(1, 0, 1, 6, 'ab') },
  { 'text insert multibyte', text(1, 3, 1, 3, '나다') },
  { 'text join last line', text(3, 5, 4, 0, ' ') },
  { 'text join last two', text(2, 0, 4, 11, 'z') },
  { 'text join all', text(0, 5, 4, 1, '') },
  { 'text remove all', text(0, 0, 4, 11, '') },
  { 'text split', text(0, 5, 0, 6, '', '') },
  { 'text fewer rows', text(0, 2, 3, 2, 'A', 'B') },
  { 'text more rows', text(3, 1, 4, 2, 'A', 'Bee', 'C', 'Dee') },
  { 'text last line shorter', text(4, 1, 4, 11, 'q') },
  { 'text twice in line', function() text(0, 0, 0, 10, '')() text(0, 0, 0, 0, 'mn')() end },
  { 'text twice split', function() text(0, 0, 0, 2, 'P', 'QR')() text(0, 1, 0, 1, 'mn')() end },
  { 'text twice join', function() text(3, 5, 4, 0, '')() text(2, 0, 3, 3, 'z')() end },
  { 'text twice upward', function() text(4, 0, 4, 6, '')() text(0, 2, 1, 6, 'x', '', 'y')() end },
  { 'text bad column', text(0, 0, 0, 99, 'q') },
  { 'text bad order', text(2, 0, 1, 0, 'q') },
  { 'lines drop last', set_lines(3, 5) },
  { 'lines drop all', set_lines(0, -1) },
  { 'lines shorter', set_lines(0, 5, 'a', 'b', 'c', 'd', 'e') },
  { 'lines fewer', set_lines(1, 4, 'x') },
  { 'lines more', set_lines(0, 1, 'x', 'yy', 'zzz') },
  { 'lines before', set_lines(0, 0, 'new', 'new') },
  { 'lsp join', lsp(3, 5, 4, 0, ' ') },
  { 'lsp delete past end', lsp(3, 0, 5, 0, '') },
  { 'lsp replace all', lsp(0, 0, 5, 0, 'one\ntwo\n') },
  { 'deletebufline', function() vim.fn.deletebufline(buf, 2, 5) end },
  { 'setbufline', function() vim.fn.setbufline(buf, 1, { 'a', 'b', 'c', 'd', 'e' }) end },
  { 'appendbufline', function() vim.fn.appendbufline(buf, 0, { 'a', 'b' }) end },
  { 'put lines', function() api.nvim_put({ 'p', 'q' }, 'l', false, true) end },
  { 'put chars', function() api.nvim_put({ 'pp', 'q' }, 'c', true, true) end },
}
local cursors = { { 5, 10 }, { 1, 9 }, { 4, 4 }, { 1, 3 }, { 2, 6 }, { 5, 0 }, { 3, 0 }, { 4, 0 } }
local modes = {
  { 'normal', '' }, { 'insert', 'i' }, { 'append', 'A' }, { 'visual', 'vgg$' }, { 'visual up', 'vk' },
  { 'lines', 'V' }, { 'block', '<C-v>gg' }, { 've', '6l', 'all' }, { 'fold', '', '', true },
}
local function run(edit, mode, at)
  vim.cmd('silent! tabonly! | silent! only! | enew! | set ve= nofoldenable')
  buf = api.nvim_get_current_buf()
  api.nvim_buf_set_lines(buf, 0, -1, false, TEXT)
  local wins = { api.nvim_get_current_win() }
  vim.cmd('tab split')
  wins[2] = api.nvim_get_current_win()
  vim.cmd('tabprevious | split')
  wins[3] = api.nvim_get_current_win()
  vim.o.virtualedit = mode[3] or ''
  for i, win in ipairs(wins) do
    api.nvim_win_set_cursor(win, cursors[(at + i * 3) % #cursors + 1])
  end
  if mode[4] then
    vim.cmd('setlocal foldmethod=manual foldenable | 2,4fold')
  end
  local result
  function _G.Edit()
    local ok, err = pcall(edit[2])
    result = ok and 'ok' or tostring(err):gsub('^.-:%d+: ', '')
    for _, win in ipairs(wins) do
      local info = vim.fn.getwininfo(win)[1]
      result = result .. ' ' .. table.concat(vim.fn.getcurpos(win), ',', 2, 4) .. '/' .. info.topline
    end
    result = result .. ' v=' .. table.concat(vim.fn.getpos('v'), ',', 2, 4)
  end
  local keys = mode[2] .. '<Cmd>lua Edit()<CR>'
  api.nvim_feedkeys(api.nvim_replace_termcodes(keys, true, true, true), 'xt', false)
  api.nvim_feedkeys(vim.keycode('<Esc>'), 'xt', false)
  pcall(vim.cmd, 'normal! x')
  local lines = api.nvim_buf_get_lines(buf, 0, -1, false)
  out[#out + 1] = ('%s | %s | %d: %s then x: %s'):format(
    edit[1], mode[1], at, result, vim.inspect(lines, { newline = '', indent = '' }))
end
for _, edit in ipairs(edits) do
  for _, mode in ipairs(modes) do
    for at = 1, #cursors do run(edit, mode, at) end
  end
end
vim.fn.writefile(vim.split(table.concat(out, '\n'), '\n'), vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.lua"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=240, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 1000:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"api_edit_cursor_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
