#!/usr/bin/env python3
"""#111: nvim_parse_expression() Float values round like nvim 0.12.6 on this platform.

Upstream accumulates digits as `significand_part * 10 + digit` (viml_pexpr_next_token). The release
builds compile that differently: macOS arm64 (clang) contracts it into one fused multiply-add
(`fmadd`), Linux x86_64 (gcc, no FMA) does mulsd + addsd. rvim matches per architecture, so the
expected values here are per architecture too. eval() uses strtod and agrees everywhere.
Usage: parse_expression_float_rounding_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import platform
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

EXPRS = ["9007199254740991.25e0", "9007199254740993.5", "123456789012345678.9", "0.1", "1.5e300",
         "4503599627370497.5e0", "18014398509481985.0", "3.0e-5", "1.0", "99999999999999999999.0"]

CASE = r"""
local out = {}
for _, e in ipairs(vim.json.decode(os.getenv('EXPRS'))) do
  local ast = vim.api.nvim_parse_expression(e, '', false).ast
  out[#out + 1] = { e, string.format('%.17g', type(ast.fvalue) == 'table' and ast.fvalue[false] or ast.fvalue), string.format('%.17g', vim.fn.eval(e)) }
end
io.stdout:write(vim.json.encode(out))
"""

FUSED = platform.machine() in ("arm64", "aarch64")
# [expr, parse_expression fvalue, eval()] from nvim 0.12.6 release builds.
EXPECTED = json.loads(r"""{"fused": [["9007199254740991.25e0", "9007199254740992", "9007199254740991"], ["9007199254740993.5", "9007199254740992", "9007199254740994"], ["123456789012345678.9", "1.234567890123457e+17", "1.2345678901234568e+17"], ["0.1", "0.10000000000000001", "0.10000000000000001"], ["1.5e300", "1.500000000000001e+300", "1.5000000000000001e+300"], ["4503599627370497.5e0", "4503599627370498", "4503599627370498"], ["18014398509481985.0", "18014398509481984", "18014398509481984"], ["3.0e-5", "2.9999999999999997e-05", "3.0000000000000001e-05"], ["1.0", "1", "1"], ["99999999999999999999.0", "1.0000000000000002e+20", "1e+20"]], "separate": [["9007199254740991.25e0", "9007199254740991", "9007199254740991"], ["9007199254740993.5", "9007199254740992", "9007199254740994"], ["123456789012345678.9", "1.234567890123457e+17", "1.2345678901234568e+17"], ["0.1", "0.10000000000000001", "0.10000000000000001"], ["1.5e300", "1.500000000000001e+300", "1.5000000000000001e+300"], ["4503599627370497.5e0", "4503599627370498", "4503599627370498"], ["18014398509481985.0", "18014398509481984", "18014398509481984"], ["3.0e-5", "2.9999999999999997e-05", "3.0000000000000001e-05"], ["1.0", "1", "1"], ["99999999999999999999.0", "1.0000000000000002e+20", "1e+20"]]}""")[ "fused" if FUSED else "separate"]


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="pexprf-") as tmp:
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"], cwd=tmp,
                           env=editor_env(binary, EXPRS=json.dumps(EXPRS)), capture_output=True, text=True,
                           timeout=30, stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim parse_expression floats ({'fused' if FUSED else 'separate'}): {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
