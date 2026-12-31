#!/usr/bin/env python3
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
"""RED-first regression for RS-164 (per-row work on plain `win_line` rows).

Every drawn row used to blank the three linebufs one cell at a time (reloading the
window width per cell), read the clock in `next_search_hl` for the default
'hlsearch' even with no search pattern, and scan every cell for Arabic text one
cell at a time before the grid flush.

1. Parity: with an attached 200x60 UI, the screen text equals official `nvim` for
   empty and short lines, wide/multibyte/Arabic text, 'list', 'number',
   'cursorcolumn'/'colorcolumn', 'hlsearch' with and without a pattern, and
   `matchaddpos()` positions; and, for the per-window render plan, extmark
   signs/virt_lines/conceal_lines, marks added by an `on_win` provider,
   'statuscolumn' and a closed fold.
2. Cost: the extra instructions a full `redraw!` of empty lines retires going from 40 to
   400 columns are at most 0.75x of nvim's (now 0.51x; 1.03x with the old per-cell work).
"""

from __future__ import annotations

import os
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env  # noqa: E402
from _work_meter import available, lua_work  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402
from grid_ascii_runs_regression import COLS, ROWS, capture, text_of  # noqa: E402

ORACLE = os.environ.get("ORACLE_NVIM") or os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SLOPE_RATIO_MAX = 0.75
REDRAWS = 300

SETUP = r"""
" The default <C-L> mapping runs :nohlsearch; keep it a plain redraw.
silent! nunmap <C-L>
set number list listchars=tab:>-,trail:~ cursorcolumn colorcolumn=30,90 laststatus=2 noruler noshowcmd
let s:lines = ['', 'short', "\tcafé naïve 漢字テキスト wide   ", 'مرحبا بالعالم arabic', repeat('y', 260)]
for i in range(1, 60)
  call add(s:lines, i % 3 == 0 ? '' : printf('%03d alpha beta gamma %s', i, repeat('-', i)))
endfor
call setline(1, s:lines)
call matchaddpos('Search', [[7, 2, 5], [9]])
"""

CASES = {
    "no pattern": "",
    "pattern": "set hlsearch\ncall feedkeys(\"/gamma\\<CR>gg\", 'nt')\n",
    "nohlsearch": "let @/ = 'alpha'\nset nohlsearch\n",
    # RS-164 render plan: each decoration kind present, so the per-row queries must run.
    "extmarks": """set conceallevel=2
lua << EOF
local ns = vim.api.nvim_create_namespace('rs164')
vim.api.nvim_buf_set_extmark(0, ns, 2, 0, { sign_text = 'S>', sign_hl_group = 'Error' })
vim.api.nvim_buf_set_extmark(0, ns, 4, 0, { virt_lines = { { { 'virt below', 'Comment' } } } })
vim.api.nvim_buf_set_extmark(0, ns, 9, 0, { virt_lines = { { { 'virt above' } } }, virt_lines_above = true })
vim.api.nvim_buf_set_extmark(0, ns, 11, 0, { conceal_lines = '' })
EOF
""",
    # A provider's on_win runs before the plan is taken; marks it adds must be drawn.
    "on_win marks": """lua << EOF
local ns = vim.api.nvim_create_namespace('rs164w')
vim.api.nvim_set_decoration_provider(ns, { on_win = function(_, _, buf)
  if #vim.api.nvim_buf_get_extmarks(buf, ns, 0, -1, {}) == 0 then
    vim.api.nvim_buf_set_extmark(buf, ns, 6, 0, { sign_text = 'W', virt_lines = { { { 'from on_win' } } } })
  end
end })
EOF
""",
    "statuscolumn": "set statuscolumn=%l\\ %s\ncall sign_define('rs', {'text': 'R'})\ncall sign_place(1, '', 'rs', bufnr(), {'lnum': 4})\n",
    "closed fold": "set foldmethod=manual\n7,9fold\n",
}

EMPTY_LINES = """
local lines = {}
for i = 1, 2000 do lines[i] = '' end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
for _ = 1, 30 do vim.cmd('redraw!') end
"""


def screen_of(grid) -> list[str]:
    """Text rows, then each row's highlight layout with attr ids renumbered by first use."""
    ids: dict[int, str] = {}
    layout = ["".join(ids.setdefault(attr, chr(65 + len(ids))) for _, attr in row) for row in grid]
    return text_of(grid) + layout


def redraw_work(binary: str, env: dict[str, str], width: int) -> int:
    """Instructions of REDRAWS full redraws of an empty-line window `width` columns wide."""
    return lua_work(binary, env, EMPTY_LINES, f"for _ = 1, {REDRAWS} do vim.cmd('redraw!') end", ui=width)[0]


def column_work(binary: str, env: dict[str, str]) -> float:
    """Instructions per redraw that 360 more columns cost; the least of three runs."""
    return min(redraw_work(binary, env, 400) - redraw_work(binary, env, 40) for _ in range(3)) / REDRAWS


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    if not Path(ORACLE).exists():
        print("SKIP: official nvim not found")
        return 0
    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="rs164-") as tmp:
        env, o_env = editor_env(binary), editor_env(ORACLE)
        for name, extra in CASES.items():
            script = Path(tmp) / f"setup-{len(extra)}.vim"
            script.write_text(SETUP + extra, encoding="utf-8")
            got = screen_of(capture(binary, env, {}, script)[0])
            want = screen_of(capture(ORACLE, o_env, {}, script)[0])
            if got != want:
                diff = [f"  row {r}: rvi {g!r}\n          nvim {w!r}" for r, (g, w) in enumerate(zip(got, want)) if g != w]
                failures.append(f"{name}: screen text/highlights differ from nvim ({COLS}x{ROWS}, rows >= {ROWS} are highlight layout):\n" + "\n".join(diff[:5]))
        if available():
            mine, theirs = column_work(binary, env), column_work(ORACLE, o_env)
            ratio = mine / theirs
            print(f"40->400 columns, empty lines: rvi +{mine:.0f}, nvim +{theirs:.0f} instructions per redraw ({ratio:.2f}x)")
            if ratio > SLOPE_RATIO_MAX:
                failures.append(f"per-cell row cost {ratio:.2f}x of nvim > {SLOPE_RATIO_MAX}x")
        else:
            print("SKIP: no instruction counter here; the cost bound is not checked")
    for failure in failures:
        print("FAIL:", failure)
    if failures:
        return 1
    print("win_line plain rows: screen identical to nvim, per-cell cost within bound")
    return 0


if __name__ == "__main__":
    sys.exit(main())
