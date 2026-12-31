"""Keyword completion from another buffer offers nvim 0.12.6's matches in nvim's scan order.

Words from a buffer other than the edited one come from a per-buffer word index (WS-M3). The
index must answer each scan step exactly like the buffer scan: the next match after the scan
position, one at a time, so typed keys can interrupt collection (<Esc>) or move the selection
(<C-N>/<C-P>) between matches as in nvim. Covers keyword and fuzzy ('completeopt' fuzzy)
collection, both directions, repeated words, words on one line, 'ignorecase'/'smartcase',
non-ASCII words, "longest" and 'infercase' (which change the leader while the search pattern
stays), 'casemap'/'arabicshape' changes between two equal queries, and buffers large enough for
the background indexer (ASCII only: the index also serves 'ignorecase' there). #163 offered
'Composite' (nvim: 'completeness') and crashed on the second CTRL-N.

Three CTRL-Ns before the first redraw open the popup menu in a window without a grid: nvim
0.12.6 crashes there too, so only nvim runs `:redraw` first; rvim must give the same result
without it.

Usage: word_index_scan_order_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

SMALL = [
    "alpha beta alphabet alpha_beta Alpine",
    "beta gamma ALPHA alps alpaca beta alpha",
    "한글단어 한글 abc한글 émile Émile naïve",
    "x alpha zeta alps palp",
    "completeness, compatibility Composite Omnipotent",
    "한 é K12 k12 e É",
]
LARGE = [f"w{i} alpha{i % 7} common{i % 3} lap{i % 5}" for i in range(600)]

SETTINGS = [
    "", "set ic", "set ic scs", "set cot+=fuzzy", "set cot+=fuzzy ic", "set cot+=fuzzy ic scs",
    "set ic scs cot+=longest", "set cot+=fuzzy,longest", "set ic | set infercase", "set cot+=noselect,nearest",
]
KEYS = [
    r"al\<C-N>",
    r"al\<C-N>\<C-N>\<C-N>",
    r"al\<C-P>",
    r"al\<C-P>\<C-P>",
    r"Al\<C-N>\<C-N>",
    r"a\<C-N>\<C-N>",
    r"\<C-N>\<C-N>",
    r"한\<C-N>",
    r"é\<C-N>",
    r"Émi\<C-P>",
    r"lp\<C-N>\<C-N>",
    r"omp\<C-N>",
    r"omp\<C-P>",
    r"eta\<C-N>",
    r"co\<C-P>",
    r"k\<C-N>",
    r"omp\<C-N>\<C-N>\<C-N>",
    r"omp\<C-P>\<C-P>\<C-P>\<C-P>",
]

# The same fuzzy query again after an option that changes its scores.
OPTION_CHANGES = ["casemap=internal", "casemap=keepascii", "casemap=", "casemap&", "termbidi", "termbidi&"]

PROBE = r"""%(settings)s
let s:lines = %(lines)s
new
vnew
call setline(1, s:lines)
wincmd p
%(redraw)s
inoremap <F2> <Cmd>let g:ci = complete_info(['items', 'selected'])<CR>
let s:out = []
for s:step in %(keys)s
  let s:keys = s:step
  if s:step =~# '^set '
    let [s:option, s:keys] = matchlist(s:step, '^\(set \S*\) \(.*\)')[1:2]
    exe s:option
  endif
  let g:ci = {}
  " Typeahead <Esc> interrupts collection after the first match, as in nvim.
  call feedkeys('S' .. eval('"' .. s:keys .. '"') .. "\<Esc>", 'tx!')
  let s:typed = getline('.')
  " <F2> lets collection finish and records every match in order.
  call feedkeys('S' .. eval('"' .. s:keys .. '"') .. "\<F2>\<Esc>", 'tx!')
  call add(s:out, s:step .. ' | ' .. s:typed .. ' | ' .. getline('.') .. ' | '
        \ .. string(map(get(g:ci, 'items', []), 'v:val.word')) .. ' sel=' .. get(g:ci, 'selected', -9))
endfor
call writefile(s:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, probe: str, tag: str) -> list[str]:
    script = tmp / f"{tag}.vim"
    out = tmp / f"{tag}.out"
    script.write_text(probe, encoding="utf-8")
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(script)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=120, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else [f"<no output: {tag}>"]


def vim_list(items: list[str]) -> str:
    return "[" + ", ".join("'" + s.replace("'", "''") + "'" for s in items) + "]"


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    total = matched = 0
    failed = False
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        for size, lines in (("small", SMALL), ("large", LARGE + SMALL), ("ascii", LARGE)):
            for i, settings in enumerate(SETTINGS):
                # nvim 0.12.6 crashes on a fourth typeahead CTRL-P with fuzzy "longest".
                keys = KEYS[:-1] if "fuzzy,longest" in settings else KEYS
                keys = keys + [f"set {o} {k}" for o in OPTION_CHANGES for k in (r"é\<C-N>", r"É\<C-P>")]
                values = {"settings": settings, "lines": vim_list(lines), "keys": vim_list(keys)}
                tag = f"{size}{i}"
                got = run(rvi, tmp, PROBE % {**values, "redraw": ""}, f"rvi-{tag}")
                want = run(ORACLE, tmp, PROBE % {**values, "redraw": "redraw"}, f"nvim-{tag}")
                if len(got) != len(want):
                    failed = True
                    print(f"FAIL [{size} {settings!r}] {len(got)} lines vs nvim {len(want)}")
                for g, w in zip(got, want):
                    total += 1
                    if g == w:
                        matched += 1
                    else:
                        failed = True
                        print(f"FAIL [{size} {settings!r}]\n  rvi:  {g}\n  nvim: {w}")
    print(f"word_index_scan_order_parity: {matched}/{total} match")
    return 1 if failed or total == 0 else 0


if __name__ == "__main__":
    sys.exit(main())
