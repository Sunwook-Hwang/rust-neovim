"""Collection ranges under ignorecase/smartcase/\\c/\\C: Rvi must match Neovim exactly.

Runs tests/regex_icase_range.lua (regexpengine 0/1/2, matchstrpos, searchpos,
:s///gn) under the reference Neovim and the built Rvi and compares every result.
Override binaries with NVIM_REF / RVI_BIN; RVI_BIN defaults to build/reovim.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

root = Path(__file__).resolve().parents[1]
script = root / "tests/regex_icase_range.lua"
nvim = pinned_nvim(os.environ.get("NVIM_REF"))
rvi = Path(os.environ.get("RVI_BIN", root / "build/reovim/bin/nvim"))
if not rvi.is_file() or not Path(nvim).is_file():
    sys.exit(f"missing binary: reference {nvim} / rvi {rvi} (run make build)")


def run(binary, runtime, tmp):
    out = tmp / f"{Path(binary).parent.parent.name}-{os.getpid()}.json"
    env = editor_env(binary, REGEX_ICASE_OUT=str(out))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-c", f"luafile {script}"],
        env=env, check=True, timeout=300, stdin=subprocess.DEVNULL,
    )
    return json.loads(out.read_text())


with tempfile.TemporaryDirectory(prefix="regex-icase-") as t:
    tmp = Path(t)
    (tmp / "ref").mkdir()
    (tmp / "rvi").mkdir()
    expected = run(nvim, None, tmp / "ref")
    actual = run(rvi, root / "runtime", tmp / "rvi")

assert [k for k, _ in expected] == [k for k, _ in actual], "case lists differ"
diffs = [(k, e, a) for (k, e), (_, a) in zip(expected, actual) if e != a]
for k, e, a in diffs[:20]:
    print(f"DIFF {k}\n  nvim: {e}\n  rvi:  {a}")
matched = sum(1 for _, v in expected if v and not (isinstance(v, dict) and "err" in v))
print(f"regex_icase_range: {len(expected)} results compared ({matched} non-empty), {len(diffs)} differ")
sys.exit(1 if diffs else 0)
