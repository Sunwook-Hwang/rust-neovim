"""The message a search shows, with its [n/m] count, is the one nvim 0.12.6 shows.

After "/foo/;/ba" nvim shows no count, and none for the n that repeats it: the pattern after ';'
has no closing delimiter, nvim counts its NUL as part of it and the message ends there. rvim
showed the count.

Usage: search_message_chain_parity.py [rvi-binary]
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
call setline(1, ['foo bar', 'foo baz', 'xx foo', 'bar foo', 'a?b ba', 'foo a/b'])
let s:searches = ['/foo', '/foo/', '/foo/e', '/foo/;/ba', '/foo/;/ba/', '/foo/;/ba/e', '/foo/;?ba', '/foo/;?ba?',
  \ '?foo?;?ba', '?foo?;/ba/;?foo', '?foo?;/ba/;?foo?', '/foo/;/ba/;/a/;/b', '/foo/;/', '/foo/;//', '/foo/;/nomatch',
  \ '?a\?b?;?ba', '/ba/;?a\?b', '/ba/;?a\?b?', '/foo/+1;/ba', '/foo/;/ba/+1', '/foo/;ba', '/foo/;', '/a\/b/;/foo', '//;/ba',
  \ '/foo/;/ba\(z\)\@=', "/xx/;/\u0301", '?a\?b?;?a\?b?', '?a\?b?;?a\?b', '/foo/;?a\?b?;?a\?b',
  \ '?a\?b?e+1;/ba', '/foo;/ba', '/foo/s-1;?a\?b?e']
let s:after = ['n', 'N', '2n', "//e\<CR>", "/\<CR>", "??\<CR>", '*n', ":let @/ = @/\<CR>n", ":s/ba/ba/e\<CR>n",
  \ "/zz\<Esc>n", ":call searchcount({'pattern': 'a'})\<CR>n", ":keeppatterns normal! /foo/;/a\<C-v>\<CR>\<CR>n"]
func Bottom()
  return trim(join(map(range(1, &columns), 'screenstring(&lines, v:val)'), ''), ' ', 2)
endfunc
let s:out = []
for s:setup in ['', 'set shortmess+=S', 'set rightleft', 'set noincsearch wrapscan', 'set nowrapscan']
  for s:search in s:searches
    for s:key in s:after
      set shortmess& rightleft& incsearch& wrapscan&
      exe s:setup
      let @/ = 'old'
      " A new b:changedtick: the count nvim keeps from the case before must not be used.
      call setline(1, getline(1))
      let s:shown = []
      for s:typed in [s:search .. "\<CR>", s:key]
        if s:typed is s:search .. "\<CR>"
          call cursor(1, 1)
        endif
        redraw!
        try
          call feedkeys(s:typed, 'xt')
        catch
        endtry
        let s:shown += [Bottom(), getcurpos()[1:2], @/, histget('/')]
      endfor
      let s:out += [s:setup .. ' ' .. s:search .. ' then ' .. strtrans(s:key) .. ': ' .. string(s:shown)]
    endfor
  endfor
endfor
call writefile(split(join(s:out, "\n"), "\n"), $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=180, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 1500:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"search_message_chain_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
