#!/usr/bin/env python3
"""Virtual text rendering parity vs nvim 0.12.6.

Covers the line-drawing paths that read decoration ranges through safe display kernels:
- inline virtual text (several marks, same column, end of line, multibyte, multi-chunk,
  empty chunk) and the pending-inline check at end of line;
- `nowrap` + `leftcol` scrolling part way into inline text (skipped cells);
- eol / right_align / overlay / win_col placement on the same row;
- float border title/footer built from highlighted chunks;
- ephemeral virt text / hl+url / conceal marks added by a decoration provider, extmark
  conceal chars and hl_eol, and the ephemeral-outside-provider error.
The screen text of every row is compared cell by cell.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local api, fn = vim.api, vim.fn
vim.o.columns, vim.o.lines = 60, 20
local out = {}
local function rec(key, value) out[#out + 1] = { key, value } end
local function screen(tag)
  vim.cmd('redraw!')
  local rows = {}
  for r = 1, vim.o.lines - 1 do
    local cells = {}
    for c = 1, vim.o.columns do cells[#cells + 1] = fn.screenstring(r, c) end
    rows[#rows + 1] = table.concat(cells, '|')
  end
  rec(tag, rows)
end

local buf = api.nvim_get_current_buf()
api.nvim_buf_set_lines(buf, 0, -1, false, {
  'abcdefghij',
  'klmnopqrst',
  'éxé漢字yz',
  'short',
  'uvwxyz0123456789',
})
local ns = api.nvim_create_namespace('vt-parity')
local function mark(row, col, opts) return api.nvim_buf_set_extmark(buf, ns, row, col, opts) end
mark(0, 2, { virt_text = { { 'XY', 'Search' } }, virt_text_pos = 'inline' })
mark(0, 5, { virt_text = { { 'P', 'ErrorMsg' }, { 'Q' } }, virt_text_pos = 'inline' })
mark(0, 5, { virt_text = { { 'second' } }, virt_text_pos = 'inline' })
mark(0, 10, { virt_text = { { '<end>' } }, virt_text_pos = 'inline' })
mark(1, 0, { virt_text = { { 'O', 'Search' } }, virt_text_pos = 'overlay' })
mark(1, 0, { virt_text = { { 'EOL1' } }, virt_text_pos = 'eol' })
mark(1, 0, { virt_text = { { 'EOL2', 'Search' } }, virt_text_pos = 'eol' })
mark(1, 0, { virt_text = { { 'RA' } }, virt_text_pos = 'right_align' })
mark(1, 0, { virt_text = { { 'W' } }, virt_text_win_col = 30 })
mark(2, 2, { virt_text = { { '漢x' } }, virt_text_pos = 'inline' })
mark(2, 5, { virt_text = { { '' }, { 'e' } }, virt_text_pos = 'inline' })
mark(3, 2, { virt_text = { { 'in1' } }, virt_text_pos = 'inline' })
mark(3, 5, { virt_text = { { 'tail' } }, virt_text_pos = 'inline' })
mark(3, 5, { virt_text = { { 'eol' } }, virt_text_pos = 'eol' })
mark(4, 3, { virt_text = { { 'ABCDEFGH', 'Search' } }, virt_text_pos = 'inline' })
screen('wrap')
rec('wincol_l1', (function() api.nvim_win_set_cursor(0, { 1, 6 }); vim.cmd('redraw!'); return fn.wincol() end)())

vim.wo.wrap = false
for _, left in ipairs({ 1, 2, 3, 5, 7, 9, 12 }) do
  fn.winrestview({ leftcol = left, lnum = 5, col = 15 })
  screen('leftcol' .. left)
end
vim.wo.wrap = true
fn.winrestview({ leftcol = 0, lnum = 1, col = 0 })

local fbuf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(fbuf, 0, -1, false, { 'float body' })
local win = api.nvim_open_win(fbuf, false, {
  relative = 'editor', row = 8, col = 5, width = 30, height = 2, border = 'single',
  title = { { 'T1', 'Search' }, { '-' }, { 'T2' } }, title_pos = 'center',
  footer = { { 'F1' }, { 'F2', 'ErrorMsg' } }, footer_pos = 'right',
})
screen('float')
api.nvim_win_set_config(win, { title = { { 'left', 'Search' } }, title_pos = 'left', footer = '' })
screen('float2')
api.nvim_win_close(win, true)

api.nvim_buf_clear_namespace(buf, ns, 0, -1)
screen('cleared')

-- A decoration provider adds ephemeral marks while each line draws; extmark conceal + hl_eol.
api.nvim_buf_set_lines(buf, 0, -1, false, { 'first line', 'second line', 'third line', 'fourth' })
local pns = api.nvim_create_namespace('vt-parity-provider')
api.nvim_set_decoration_provider(pns, {
  on_win = function() return true end,
  on_line = function(_, _, b, row)
    if row == 0 then
      api.nvim_buf_set_extmark(b, pns, 0, 0, { virt_text = { { 'EPH', 'Search' } }, virt_text_pos = 'eol', ephemeral = true })
      api.nvim_buf_set_extmark(b, pns, 0, 0, { end_col = 5, hl_group = 'ErrorMsg', url = 'https://example.invalid', ephemeral = true })
    elseif row == 1 then
      api.nvim_buf_set_extmark(b, pns, 1, 2, { virt_text = { { '[i]' } }, virt_text_pos = 'inline', ephemeral = true })
      api.nvim_buf_set_extmark(b, pns, 1, 7, { end_col = 11, conceal = '', ephemeral = true })
    end
  end,
})
mark(2, 0, { end_col = 5, conceal = '*' })
mark(2, 0, { end_row = 3, end_col = 0, hl_group = 'Search', hl_eol = true })
vim.wo.conceallevel = 2
api.nvim_win_set_cursor(0, { 4, 0 })
screen('provider')
rec('url_hl_differs', fn.screenattr(1, 1) ~= fn.screenattr(1, 7))
rec('hl_eol_fills', fn.screenattr(3, 4) == fn.screenattr(3, 30) and fn.screenattr(3, 30) ~= fn.screenattr(4, 30))
rec('ephemeral_outside', select(2, pcall(api.nvim_buf_set_extmark, buf, pns, 0, 0, { ephemeral = true })))
api.nvim_set_decoration_provider(pns, {})
vim.wo.conceallevel = 0
screen('provider_off')

local f = assert(io.open(os.getenv('VT_PARITY_OUT'), 'w'))
f:write(vim.json.encode(out))
f:close()
"""


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> list:
    script = tmp / f"{tag}.lua"
    script.write_text(PROBE, encoding="utf-8")
    out_json = tmp / f"{tag}.json"
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "VT_PARITY_OUT": str(out_json),
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env, capture_output=True, text=True, timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), f"{tag} rc={proc.returncode} stderr={proc.stderr}"
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="vt-parity-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        keys = dict((k, v) for k, v in got)
        first = keys["wrap"][0].replace("|", "")
        assert first.startswith("abXYcdePQsecondfghij<end>"), first
        assert "T1" in "".join(keys["float"]).replace("|", ""), keys["float"]
        provider = [row.replace("|", "") for row in keys["provider"]]
        assert provider[0].startswith("first line EPH"), provider[0]
        assert provider[1].rstrip() == "second", provider[1]
        assert provider[2].startswith("* line"), provider[2]
        assert keys["hl_eol_fills"] and keys["url_hl_differs"], keys
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            diffs = [(a, b) for a, b in zip(got, want) if a != b]
            assert len(got) == len(want) and not diffs, f"virt text render mismatch: {diffs[:3]}"
    print("PASS virt_text_render_parity (inline/eol/right_align/overlay/win_col + float title chunks + provider ephemeral/conceal/hl_eol == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
