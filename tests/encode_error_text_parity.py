#!/usr/bin/env python3
"""Encoder errors name the failing item and path like nvim.

msgpackdump() of a Funcref printed "argument, index %i": its private formatter knew only
"%d". The label now goes through the formatter every other evaluator error uses.
Usage: encode_error_text_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# Values no encoder accepts, or that contain themselves.
VALUES = ["F", "P", "SelfDict", "SelfList", "BadKey", "SpecialMap", "SpecialSelf", "SpecialArray",
          "[1, [2, {'a b': F}]]", "{'x': SelfDict}"]
CALLS = ["msgpackdump(%)", "msgpackdump([%])", "msgpackdump([1, 2, %], 'B')", "json_encode(%)",
         "json_encode([0, %])", "string(%)", "rpcnotify(0, 'x', %)", "writefile(%, '/dev/null')"]
CASES = [call.replace("%", value) for value in VALUES for call in CALLS]

SCRIPT = r"""
let s:o = []
let F = function('len')
let P = function('len', [1, F], {'z': F})
let SelfDict = {}
let SelfDict.a = [1, SelfDict]
let SelfList = [1]
call add(SelfList, [SelfList])
let BadKey = {'_TYPE': v:msgpack_types.map, '_VAL': [[[F], 1]]}
let SpecialMap = {'_TYPE': v:msgpack_types.map, '_VAL': [[1, 2], ['k', F]]}
let SpecialSelf = {'_TYPE': v:msgpack_types.map, '_VAL': []}
call add(SpecialSelf._VAL, ['q', SpecialSelf])
let SpecialArray = {'_TYPE': v:msgpack_types.array, '_VAL': [1, F]}
for e in {cases}
  try
    call add(s:o, e . ' => ' . string(eval(e)))
  catch
    call add(s:o, e . ' => ' . v:exception)
  endtry
endfor
call writefile(s:o, '{out}')
qa!
"""


def vim_list(items: list[str]) -> str:
    return "[" + ", ".join("'" + s.replace("'", "''") + "'" for s in items) + "]"


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{cases}", vim_list(CASES)).replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env,
                           cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    got, want = run(rvi), run(ORACLE)
    fails = 0
    for i in range(max(len(got), len(want))):
        g = got[i] if i < len(got) else "<missing>"
        w = want[i] if i < len(want) else "<missing>"
        if g != w:
            fails += 1
            print(f"FAIL rvi={g!r} nvim={w!r}")
    print(f"encode_error_text_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
