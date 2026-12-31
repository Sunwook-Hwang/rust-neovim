"""matchfuzzy()/matchfuzzypos() with a pattern word longer than 1024 chars match like nvim 0.12.6.

nvim truncates each pattern word to 1024 chars; rvim rejected the whole word, so a pattern
of 1025+ chars never matched (matchfuzzypos then returned [[], [], []]). Found by Vim
oldtest test_matchfuzzy Test_matchfuzzypos. Words that only together exceed 1024 chars were
rejected too, and a pattern lowered under one 'casemap' was reused under another.

Usage: matchfuzzy_long_pattern_parity.py [rvi-binary]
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
PROBE = r"""
let g:out = []
for s:n in [1, 255, 256, 1023, 1024, 1025, 1030, 2000]
  for s:h in [1024, 1030, 2000]
    let s:m = matchfuzzypos([repeat('a', s:h)], repeat('a', s:n))
    let g:out += [s:n .. '/' .. s:h .. ' pos ' .. len(s:m[0]) .. ' ' .. (len(s:m[1]) ? len(s:m[1][0]) .. ' ' .. s:m[1][0][-1] : '-') .. ' ' .. string(s:m[2])]
    let g:out += [s:n .. '/' .. s:h .. ' mf ' .. len(matchfuzzy([repeat('a', s:h)], repeat('a', s:n)))]
    let g:out += [s:n .. '/' .. s:h .. ' seq ' .. len(matchfuzzy([repeat('a', s:h)], repeat('a', s:n), {'matchseq': 1}))]
  endfor
endfor
let s:m = matchfuzzypos([repeat('a', 1030) .. ' b'], repeat('a', 1025) .. ' b')
let g:out += ['twoword ' .. string(s:m[0]) [:20] .. ' ' .. (len(s:m[1]) ? len(s:m[1][0]) : -1)]
" Words that together are longer than the 1024 positions nvim keeps. Later words lie past the
" text's first 1024 chars: nvim leaves their positions unset, so only the first word's count.
for [s:a, s:b, s:c] in [[1000, 24, 0], [1000, 25, 0], [1000, 100, 0], [1023, 1, 1], [1023, 2, 0], [600, 600, 600]]
  let s:pat = join(filter([repeat('a', s:a), repeat('b', s:b), repeat('c', s:c)], '!empty(v:val)'))
  let s:text = 'x' .. repeat('a', s:a) .. repeat('b', s:b) .. repeat('c', s:c)
  for s:o in [{}, {'matchseq': 1}]
    let s:m = matchfuzzypos([s:text, 'zz', s:text .. 'c'], s:pat, s:o)
    let g:out += [string([s:a, s:b, s:c, s:o]) .. ' ' .. string(map(copy(s:m[0]), 'len(v:val)')) .. ' '
          \ .. string(map(copy(s:m[1]), '[len(v:val), get(v:val, 0, -1), get(v:val, s:a - 1, -1)]')) .. ' ' .. string(s:m[2])]
  endfor
endfor
let s:m = matchfuzzypos([repeat('a', 1001)], repeat('a', 1000) .. ' ' .. repeat('a', 24))
let g:out += ['overlap ' .. string(s:m[1]) .. ' ' .. string(s:m[2])]
" The same pattern again after 'casemap' changed how it is lowered.
for s:cmp in ['internal,keepascii', 'keepascii', 'internal', '', 'internal,keepascii']
  let &casemap = s:cmp
  for s:pat in ['É', 'é', 'Éa', 'I', 'i', 'ÉB']
    let g:out += [s:cmp .. ' ' .. s:pat .. ' ' .. string(matchfuzzypos(['é', 'É', 'xÉab', 'xéAb', 'Ii', 'xéb', 'İı'], s:pat))]
  endfor
endfor
call writefile(g:out, $PARITY_OUT)
qa!
"""

# nvim 0.12.6 writes past its 1024 positions here and crashes; rvim keeps the first 1024.
OVERFLOW_PROBE = r"""
let g:out = []
for s:b in [25, 100, 1000]
  let s:m = matchfuzzypos([repeat('a', 1001)], repeat('a', 1000) .. ' ' .. repeat('a', s:b))
  let s:pos = s:m[1][0]
  let g:out += [s:b .. ' ' .. len(s:m[0]) .. ' ' .. len(s:pos) .. ' ' .. (s:pos[1000:] ==# range(s:pos[1000], s:pos[1000] + 23))]
endfor
call writefile(g:out, $PARITY_OUT)
qa!
"""
OVERFLOW_WANT = ["25 1 1024 1", "100 1 1024 1", "1000 1 1024 1"]


def run(binary: Path, tmp: Path, tag: str, script: str = PROBE) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(script, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=60, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
        got += run(rvi, tmp, "rvi-overflow", OVERFLOW_PROBE)
        want += OVERFLOW_WANT
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"matchfuzzy_long_pattern_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
