"""'completeopt' fuzzy keyword completion that collects from another buffer picks nvim 0.12.6's
matches in order and does not crash.

With completeopt+=fuzzy and the candidates in another window's buffer, rvim offered
"Composite" first (nvim: "completeness") and segfaulted on the second CTRL-N / CTRL-P.
Found by Vim oldtest test_ins_complete Test_complete_fuzzy_collect. (A third CTRL-N
crashes nvim 0.12.6 too, so it is not tested.)

Usage: fuzzy_collect_other_buffer_parity.py [rvi-binary]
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
CASE = r"""set completeopt+=fuzzy
new
vnew
call setline(1, ["completeness,", "compatibility", "Composite", "Omnipotent"])
wincmd p
call feedkeys(%s, 'tx!')
call writefile([%r .. ' -> ' .. getline('.')], $PARITY_OUT)
qa!
"""
CASES = ['"Somp\\<C-N>\\<Esc>0"', '"Somp\\<C-N>\\<C-N>\\<Esc>0"', '"Somp\\<C-P>\\<Esc>0"', '"Somp\\<C-P>\\<C-P>\\<Esc>0"', '"S omp\\<C-N>\\<Esc>0"', '"Scompl\\<C-N>\\<Esc>0"']


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "case.vim"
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
        got, want = [], []
        for i, keys in enumerate(CASES):
            (tmp / "case.vim").write_text(CASE % (keys, keys), encoding="utf-8")
            got += run(rvi, tmp, f"rvi{i}")
            want += run(ORACLE, tmp, f"nvim{i}")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"fuzzy_collect_other_buffer_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
