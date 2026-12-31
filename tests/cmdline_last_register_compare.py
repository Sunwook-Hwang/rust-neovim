"""@: (last_cmdline) and ':' history must follow Neovim exactly.

Runs tests/cmdline_last_register.vim under the reference Neovim and the built Rvi
(typed/untyped feedkeys, functions, :set completion, mappings, <Cmd>, :normal,
timers, @: replay) and compares the logs line by line.
Override binaries with NVIM_REF / RVI_BIN; RVI_BIN defaults to build/reovim.
"""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

root = Path(__file__).resolve().parents[1]
script = root / "tests/cmdline_last_register.vim"
nvim = pinned_nvim(os.environ.get("NVIM_REF"))
rvi = Path(os.environ.get("RVI_BIN", root / "build/reovim/bin/nvim"))
if not rvi.is_file() or not Path(nvim).is_file():
    sys.exit(f"missing binary: reference {nvim} / rvi {rvi} (run make build)")


def run(binary, runtime, out):
    env = editor_env(binary, CMDLINE_LAST_OUT=str(out))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    subprocess.run([str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless", "-S", str(script)],
                   env=env, check=True, timeout=60, stdin=subprocess.DEVNULL,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return out.read_text().splitlines()


with tempfile.TemporaryDirectory(prefix="cmdline-last-") as t:
    expected = run(nvim, None, Path(t) / "nvim.log")
    actual = run(rvi, root / "runtime", Path(t) / "rvi.log")

diffs = [(i, e, a) for i, (e, a) in enumerate(zip(expected, actual)) if e != a]
if len(expected) != len(actual):
    diffs.append((min(len(expected), len(actual)), f"{len(expected)} lines", f"{len(actual)} lines"))
for i, e, a in diffs:
    print(f"DIFF line {i}\n  nvim: {e}\n  rvi:  {a}")
print(f"cmdline_last_register: {len(expected)} lines compared, {len(diffs)} differ")
sys.exit(1 if diffs else 0)
