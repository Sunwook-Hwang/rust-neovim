#!/usr/bin/env python3
"""Every Normal, Visual and Insert command that moves, saves or restores the cursor, compared with Nvim.

Each command runs from several start positions under several window set-ups (wrapped and unwrapped
long lines, closed folds, concealed lines, 'virtualedit', a scrolled window). The view, the Visual
area, the change marks, the registers and the text have to come out the same. Insert mode keys also
report the cursor while the insertion is still open, and what `.` and `u` make of it.
Usage: cursor_command_matrix_parity.py [rvim-binary]
"""
from __future__ import annotations

import json
import os
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env  # noqa: E402
from grid_ascii_runs_regression import Session  # noqa: E402

ORACLE = os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SETUP = r"""
vim.cmd('set noswapfile nomore nomodeline scrolloff=0 nojoinspaces undolevels=100')
_G.lines = {
  '#include "x.h"', 'int total;', '', 'int first(int count)', '{', '\tint item = 1;',
  '\t/* item in a comment */', '\tif (count) {', '\t\tint item = 2;', '\t\tuse(item);', '\t}',
  '\treturn item + count + total;', '}', '', 'int second(int total)', '{', '\t{ int inner; }',
  '\tint x = total, y = item; // total', '\treturn (x + (y * 2)) - [1, 2];', '}', '',
  'éa 한글 e\204\129x word  \t', ('long line of words '):rep(12) .. 'end', '한글'  .. ('가나다라 '):rep(30), '   ',
  'Sentence one. Sentence two.  Three!', '', 'para', 'x',
}
for i = 1, 60 do _G.lines[#_G.lines + 1] = ('  fill %d item'):format(i) end
_G.setups = {
  plain = '', nowrap = 'setlocal nowrap sidescrolloff=0', folds = 'setlocal fdm=manual | 5,13fold | 30,40fold',
  virtual = 'setlocal virtualedit=all', onemore = 'setlocal virtualedit=onemore',
  exclusive = 'set selection=exclusive', smooth = 'setlocal smoothscroll number',
  narrow = 'setlocal textwidth=20 number numberwidth=8 cpoptions+=n linebreak',
  conceal = 'setlocal conceallevel=2 fdm=manual | 30,40fold | lua conceal({6, 7, 9, 21, 24, 32, 50})',
  nosol = 'set nostartofline | setlocal fdm=manual | 5,13fold', showbreak = 'set showbreak=>>>> | setlocal virtualedit=all breakindent',
}
function _G.conceal(lines)
  for _, l in ipairs(lines) do vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), l - 1, 0, { conceal_lines = '' }) end
end
function _G.one(setup, lnum, col, keys)
  vim.cmd('silent! %bwipeout! | enew! | set selection& cpoptions& startofline& showbreak& | setlocal wrap< conceallevel< breakindent< smoothscroll< number< linebreak< virtualedit<')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, _G.lines)
  vim.cmd(_G.setups[setup])
  vim.fn.setreg('a', 'reg\nister', 'v'); vim.fn.setreg('"', 'put'); vim.fn.setreg('/', 'item')
  vim.fn.cursor(lnum, col)
  vim.cmd('normal! zz')
  local ok, err = pcall(vim.cmd, 'silent normal! ' .. vim.api.nvim_replace_termcodes(keys, true, true, true))
  local mode = vim.fn.mode(1)
  local seen = { ok, ok or err, mode, vim.fn.winsaveview(), vim.fn.getpos('v'), vim.fn.getpos('.'), vim.fn.getcurpos(),
    vim.fn.getpos("'["), vim.fn.getpos("']"), vim.fn.getpos("'<"), vim.fn.getpos("'>"), vim.fn.getpos("''"),
    vim.fn.getreg('"'), vim.fn.getreg('/'), vim.fn.sha256(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n')) }
  vim.cmd('normal! \27')
  return seen
end
_G.insert_setups = {
  plain = '', auto = 'setlocal autoindent formatoptions=tcqro2 comments=sr:/*,mb:*,ex:*/,://',
  smart = 'setlocal autoindent smartindent shiftwidth=4 expandtab', cindent = 'setlocal cindent shiftwidth=4 softtabstop=4 noexpandtab',
  para = 'setlocal autoindent textwidth=24 formatoptions+=aw', wide = 'set whichwrap=[,] backspace=indent,eol,start | setlocal wrap',
  strict = 'set backspace= | setlocal autoindent copyindent preserveindent shiftround shiftwidth=3', virtual = 'setlocal virtualedit=all autoindent',
  old = 'set cpoptions+=I$ | setlocal autoindent nowrap sidescrolloff=0', expr = "setlocal indentexpr=v:lnum%5*2 indentkeys=o,O,!^F,0},=end",
  lisp = 'setlocal lisp autoindent shiftwidth=2', reverse = 'set revins backspace=start', vary = 'setlocal vartabstop=3,5,9 varsofttabstop=2,6 expandtab',
  folds = 'setlocal fdm=manual | 5,13fold | 30,40fold', select = 'set keymodel=startsel,stopsel selectmode=key',
  conceal = 'setlocal conceallevel=2 fdm=manual | 30,40fold | lua conceal({6, 7, 9, 21, 24, 32, 50})',
  foldall = 'set foldopen=all | setlocal fdm=manual | 5,13fold | 30,40fold',
  abbrev = 'iabbrev <buffer> teh the | iabbrev <buffer> @@ a@b.c | iabbrev <buffer> 한 one | iabbrev <buffer> #i #include | iabbrev <buffer> <expr> cnt line(".") .. getline(".") | iabbrev <buffer> two a<lt>CR>b',
}
local defaults = 'set whichwrap& backspace& cpoptions& revins& keymodel& selectmode& selection& smarttab& foldopen& | %bwipeout! | enew!'
function _G.snap()
  _G.snaps[#_G.snaps + 1] = { vim.fn.mode(1), vim.fn.getcurpos(), vim.fn.winsaveview(), vim.fn.getline('.'), vim.fn.getpos("'^"), vim.fn.getpos('v') }
end
function _G.insert_one(setup, lnum, col, keys)
  vim.cmd('silent! ' .. defaults .. ' | setlocal wrap< conceallevel< virtualedit< textwidth< formatoptions< comments<')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, _G.lines)
  vim.cmd(_G.insert_setups[setup])
  vim.fn.setreg('a', 'reg\nister', 'v')
  vim.fn.cursor(lnum, col)
  vim.cmd('normal! zz')
  _G.snaps = {}
  -- `silent`: two messages in one command would wait for a key at the hit-enter prompt.
  _G.typed = vim.api.nvim_replace_termcodes(keys, true, true, true)
  local ok, err = pcall(vim.cmd, "silent lua vim.api.nvim_feedkeys(_G.typed, 'ntx', false)")
  local seen = { ok, ok or err, vim.fn.mode(1), _G.snaps, vim.fn.winsaveview(), vim.fn.getcurpos(), vim.fn.getpos("'["), vim.fn.getpos("']"),
    vim.fn.getpos("'^"), vim.fn.getpos("'."), vim.fn.getpos("'<"), vim.fn.getpos("'>"), vim.fn.getreg('.'), vim.fn.getreg('"'), vim.v.errmsg,
    vim.fn.undotree().seq_cur, vim.api.nvim_buf_get_lines(0, 0, -1, false) }
  seen[#seen] = vim.fn.sha256(table.concat(seen[#seen], '\n'))
  vim.v.errmsg = ''
  return seen
end
function _G.insert_batch(setup, keys, starts)
  local out = {}
  for i, s in ipairs(starts) do out[i] = _G.insert_one(setup, s[1], s[2], keys) end
  return vim.json.encode(out)
end
function _G.batch(setup, keys, starts)
  local out = {}
  for i, s in ipairs(starts) do out[i] = _G.one(setup, s[1], s[2], keys) end
  return vim.json.encode(out)
end
"""

STARTS = [(1, 1), (6, 6), (9, 8), (12, 9), (18, 10), (19, 12), (22, 9), (23, 100), (24, 200), (26, 16), (35, 6), (89, 12)]
SCROLL = ["z+", "z^", "z-", "z.", "z<CR>", "zt", "zz", "zb", "20z+", "20z^", "40z-", "5z<CR>", "70z.", "30zt", "zs", "ze", "zL", "zH",
          "3zl", "3zh", "H", "M", "L", "3H", "4L", "99H", "99L", "<C-e>", "3<C-y>", "<C-d>", "<C-u>", "<C-f>", "<C-b>", "5<C-d>"]
SCREEN = ["g0", "g^", "gm", "gM", "30gM", "g$", "2g$", "gj", "gk", "3gj", "3gk", "g$gj", "g$gk", "$gj", "$gk", "g_", "2g_", "g<End>", "j$k", "|", "30|"]
SEARCH = ["gd", "gD", "1gd", "1gD", "*", "#", "g*", "g#", "2*", "n", "N", "3n", "[i", "]i", "[I", "[<C-i>", "gn", "gN", "dgn"]
BRACKET = ["[{", "]}", "2[{", "[(", "])", "[m", "]m", "[M", "]M", "2[m", "2]M", "[*", "]*", "[/", "]/", "[#", "]#", "['", "]`", "[z", "]z",
           "%", "50%", "{", "}", "(", ")", "3)", "[[", "]]", "[]", "]["]
MOTION = ["h", "l", "5l", "99l", "99h", "<BS>", "9<Space>", "j", "k", "4j", "+", "-", "_", "3_", "$", "3$", "0", "^", "w", "4w", "W", "e", "3E", "b", "3B", "ge", "gE",
          "G", "9G", "gg", "12gg", "50go", "fe", "te", "2fe", "Fi", "Ti", "fe;", "te;,", "``", "''", "gi<Esc>", "g;", "g,"]
CHANGE = ["x", "3x", "X", "~", "4~", "rZ", "3rZ", "r<CR>", "r<Tab>", "r<C-e>", "2r<C-y>", "RAB<Esc>", "gRAB<Esc>", "grZ", "2grZ", "J", "3J", "gJ", "D", "2D", "Cq<Esc>", "sq<Esc>",
          "Sq<Esc>", "aq<Esc>", "Aq<Esc>", "Iq<Esc>", "gIq<Esc>", "3iq<Esc>", "oq<Esc>", "Oq<Esc>", "2oq<Esc>", "p", "P", "3p", "gp", "gP", "]p", "[p", "\"ap", "\"a3P", "\"agp",
          "dd", "3dd", "yyp", "yyP", "dw", "d3w", "dG", "db", "d0", "diw", "daw", "yiw", "y$", "yip", "cwq<Esc>", "ccq<Esc>", ">>", "3<lt><lt>", "==", "g~~", "gUiw", "g?w", "guu",
          "gqip", "gwip", "gww", "<C-a>", "3<C-x>", "ddu", "x.u", "xu<C-r>", "ddpu", "&", "g&", "ga", "g8", "iab<Esc>.", "xxu.", "xjU"]
VISUAL = ["vj", "v3l", "Vj", "<C-v>jl", "<C-v>j$", "vjo", "<C-v>jlO", "<C-v>jlo", "vjO", "v<Esc>gv", "v3l<Esc>jgv", "v3ld2v", "Vjd2V", "<C-v>jld2<C-v>", "v3l<Esc>`<v`>o",
          "viwp", "viwP", "Vp", "Vjp", "<C-v>jlp", "v$p", "V\"ap", "vip", "vap", "viwo", "vi{", "va(", "v3ly", "Vjy", "<C-v>jly", "v*", "viw*", "viw#", "vjJ", "vj~", "vju", "vjU", "v3lrZ",
          "Vj>", "Vj=", "<C-v>jIq<Esc>", "<C-v>jAq<Esc>", "<C-v>j$Aq<Esc>", "v3lcq<Esc>", "Vjcq<Esc>", "v3ls", "vG$", "vg$", "v3gj", "vH", "vL", "v[{", "v]}", "v%", "v<C-a>", "Vjg<C-a>",
          "vaw", "vis", "v2as", "vit", "vlgJ", "v3lgv", "v3l<Esc>vwgv"]
INSERT_STARTS = [(1, 1), (6, 2), (10, 6), (22, 9), (23, 100), (25, 2), (89, 1)]
MOVE_KEYS = ["<Left>", "<Right>", "<S-Left>", "<S-Right>", "<C-Left>", "<C-Right>", "<Home>", "<End>", "<C-Home>", "<C-End>", "<Up>", "<Down>", "<S-Up>", "<S-Down>",
             "<PageUp>", "<PageDown>", "<C-g>j", "<C-g>k", "<C-g><Down>", "<C-g><Up>", "<Left><Left><Left>", "<End><Right>", "<Home><Left>", "<C-g>U<Left>", "<C-g>U<Right>",
             "<C-g>u", "<S-Home>", "<S-End>", "<C-o>h", "<C-o>$", "<C-o>D", "<C-o>vl<Esc>", "<C-o>2j", "<End><C-o>:<CR>"]
EDIT_KEYS = ["<BS>", "<BS><BS><BS>", "<C-h>", "<C-w>", "<C-w><C-w>", "<C-u>", "<Del>", "<Del><Del>", "<End><Del>", "<Home><BS>", "<Home><C-w>", "<Home><C-u>", "<Tab>", "<S-Tab>", "x<Tab>", "<Tab><BS>",
             "<Home><Tab>", "<Home><Tab><BS>", "<CR>", "<CR><CR>", "<CR><Up>", "<End><CR>", "<Home><CR>", "<C-j>", "<C-t>", "<C-d>", "3<C-d>", "0<C-d>", "^<C-d>", "<C-t><C-t><C-d>", "<C-y>", "<C-e>",
             "<C-y><C-y>", "<C-r>a", "<C-r><C-r>a", "<C-r><C-o>a", "<C-r><C-p>a", "<C-a>", "<C-v>065", "<C-v>u20ac", "<C-v><Tab>", "<C-k>a:", "<C-f>", "{", "}", "<CR>{<CR>}", "{<CR>x;<CR>}", "<CR>#x", "<CR><CR>}",
             "word word word word word word", "é한", " ", "<CR>*/", "<CR>end", "(a<CR>b)", "<Insert>ab<BS>", "<Insert><CR>", "a<Left>b", "ab<Up>c", "<C-c>", "<C-^>", "<C-]>"]
SNAP = "<Cmd>lua snap()<CR>"
INSERT = {
    "move": [f"{start}{key}{SNAP}Z<Esc>" for key in MOVE_KEYS for start in ("i", "aq", "R")] + [f"I{key}<Esc>j." for key in MOVE_KEYS],
    "edit": [f"{start}{key}{SNAP}Z<Esc>" for key in EDIT_KEYS for start in ("i", "Aqr", "Rst", "gR")] + [f"iq{key}<Esc>j0.u" for key in EDIT_KEYS],
    "end": ["i<Esc>", "a<Esc>", "A<Esc>", "I<Esc>", "o<Esc>", "O<Esc>", "o  <Esc>", "o\t<Up><Esc>", "o<CR><Esc>", "oa<CR><Esc>", "o<C-o>j<Esc>", "o<Esc>o<Esc>", "A  <Esc>", "A<CR><Esc>", "A<CR><Down><Esc>",
            "3ia<Left>b<Esc>", "3ia<Esc>", "3oab<Esc>", "2Axy<CR>z<Esc>", "3Rab<Esc>", "R<CR><Esc>", "s<Esc>", "cc<Esc>", "ccx<Esc>", "cw<Left>x<Esc>", "c$<BS>x<Esc>", "C<C-w>x<Esc>", "ix<Esc>u<C-r>", "ix<Esc>gi<Esc>",
            "ix<Left>y<Esc>gi<BS><Esc>", "ix<C-o>u<Esc>", "ix<C-g>uy<Esc>u", "ix<Left>y<Esc>u", "<C-v>jIx<Left>y<Esc>", "<C-v>jAx<Down>y<Esc>", "<C-v>jcx<BS>y<Esc>", "<C-v>j$Ax<CR><Esc>", "vjcx<Esc>", "a<C-o>~<Esc>"],
    "indent": [">>", "3>>", "<lt><lt>", "2<lt><lt>", ">j", ">ip", "==", "=j", "=ip", "=G", "gg=G", "v>", "vj<lt>", "Vj3>", "Vj=", "<C-v>jl>", "<C-v>jl<lt>", ">>.", ">>u", "gqj", "gqip", "gwip", "gqG", "J", "o{<CR>}<Esc>",
               ":left 4<CR>", ":.,+3right 40<CR>", ":.,+3center<CR>", ":%retab! 4<CR>", ":%retab 3,5<CR>", ":.>><CR>", ":.,+2<lt><CR>", ":.,+1j<CR>", ":%normal! >><CR>", "]p", "\"a]p", "<C-v>j$>", ":set list<CR>>>"],
}
INSERT["abbrev"] = [f"{start}{word}{end}{SNAP}Z<Esc>" for start in ("i", "A ", "R") for word in ("teh", "xteh", "@@", "q@@", "한", "é한", "#i", "cnt", "two", "teh<Left><Right>")
                    for end in (" ", "<CR>", "<C-]>", "<Esc>a", ".", "<Tab>", "<C-v> ", "<C-o>h", "é")] + ["ate<Esc>ah ", "iteh <C-w>teh ", "iteh <Esc>u", "iteh <Esc>j.", "3iteh <Esc>", "Oteh<CR>teh<Esc>"]
INSERT["move"] += [f"o{key}{SNAP}Z<Esc>" for key in MOVE_KEYS]
# The option set-ups that change what a family does.
INSERT_SETUPS = {
    "move": ["auto", "wide", "virtual", "old", "reverse", "folds", "select", "conceal", "foldall"], "end": ["plain", "auto", "old", "virtual", "para"],
    "edit": ["smart", "cindent", "strict", "vary", "expr", "virtual", "reverse", "para"],
    "indent": ["plain", "smart", "cindent", "expr", "lisp", "vary", "strict", "folds"],
    "abbrev": ["abbrev"],
}
# The set-ups that only change how the cursor moves run with the commands that only move it.
MOVE_ONLY_SETUPS = {"conceal", "nosol", "showbreak"}
GROUPS = {"scroll": SCROLL, "screen": SCREEN, "search": SEARCH, "bracket": BRACKET, "motion": MOTION, "change": CHANGE, "visual": VISUAL}
MOVE_ONLY_GROUPS = ("scroll", "screen", "bracket", "motion")


def starts(key: tuple[str, str]) -> list[tuple[int, int]]:
    return INSERT_STARTS if key[0].startswith("insert ") else STARTS


def collect(binary: str, home: Path) -> dict:
    session = Session(binary, editor_env(binary, home))
    try:
        session.request("nvim_exec_lua", [SETUP, []], 60)
        setups = session.request("nvim_exec_lua", ["return vim.tbl_keys(_G.setups)", []], 60)
        seen = {}
        for setup in sorted(s.decode() if isinstance(s, bytes) else s for s in setups):
            groups = MOVE_ONLY_GROUPS if setup in MOVE_ONLY_SETUPS else GROUPS
            for keys in (k for name in groups for k in GROUPS[name]):
                seen[setup, keys] = json.loads(session.request("nvim_exec_lua", ["return _G.batch(...)", [setup, keys, STARTS]], 60))
        for setup, keys in ((s, k) for family, group in INSERT.items() for s in INSERT_SETUPS[family] for k in group):
            cases = session.request("nvim_exec_lua", ["return _G.insert_batch(...)", [setup, keys, INSERT_STARTS]], 60)
            seen[f"insert {setup}", keys] = json.loads(cases)
        return seen
    finally:
        session.close()


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with tempfile.TemporaryDirectory() as tmp:
        homes = [Path(tmp) / name for name in ("rvim", "nvim")]
        for home in homes:
            home.mkdir()
        got, want = collect(binary, homes[0]), collect(ORACLE, homes[1])
    bad = [(key, start, g, w) for key in want for start, g, w in zip(starts(key), got[key], want[key]) if g != w]
    for (setup, keys), start, g, w in bad[:25]:
        parts = [(i, a, b) for i, (a, b) in enumerate(zip(g, w)) if a != b]
        print(f"DIFF {setup} {start} {keys}: " + "; ".join(f"[{i}] rvim={a} nvim={b}" for i, a, b in parts)[:300])
    total = sum(map(len, want.values()))
    print(f"{'FAIL' if bad else 'PASS'} cursor_command_matrix_parity: {total - len(bad)}/{total} equal")
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
