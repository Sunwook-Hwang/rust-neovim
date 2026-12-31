#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""`syntax/editorconfig.vim` keywords and provider detection, rvim vs official Neovim.

1. `.editorconfig` with syntax on: the `editorconfigProperty` keywords and `b:current_syntax`.
2. With no python/ruby/perl/node host on PATH, and with a fake python3 host: `has()`,
   `g:loaded_*_provider` and the provider#python3 functions after opening a `.py` file.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, report, run_probe  # noqa: E402

PROVIDERS = ("python3", "ruby", "perl", "node")

EC_PROBE = r"""
vim.cmd("syntax on")
vim.cmd("edit .editorconfig")
local syn = vim.api.nvim_exec2("silent syntax list editorconfigProperty", { output = true }).output
vim.fn.writefile({ vim.json.encode({ syn = syn, current = vim.b.current_syntax }) }, vim.env.PARITY_RESULT)
"""

PV_PROBE = r"""
vim.cmd("filetype plugin indent on")
vim.cmd("edit s.py")
vim.fn.writefile({ vim.fn.json_encode(vim.fn.eval(vim.env.PV_EXPR)) }, vim.env.PARITY_RESULT)
"""


def collect(binary: Path, root: Path) -> dict:
    ec = run_probe(binary, EC_PROBE, cwd=root, env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"})
    keywords = set(re.findall(r"\b[a-z_]+\b", ec["syn"].split("xxx", 1)[-1]))
    keywords -= {"links", "to", "dosinilabel", "contained"}
    expr = "[" + ", ".join(f"has('{p}'), get(g:, 'loaded_{p}_provider', -1)" for p in PROVIDERS) + "]"
    # An empty directory as PATH hides every provider host.
    providers = run_probe(binary, PV_PROBE, cwd=root,
                          env={"PATH": str(root / "empty"), "LC_ALL": "C", "PV_EXPR": expr})
    host_expr = ("[has('python3'), get(g:, 'loaded_python3_provider', -1), "
                 "exists('*provider#python3#Call'), exists('*provider#python3#Require')]")
    with_host = run_probe(binary, PV_PROBE, cwd=root,
                          env={"PATH": str(root / "fake"), "LC_ALL": "C", "PV_EXPR": host_expr})
    return {"keywords": sorted(keywords), "current_syntax": ec["current"],
            "providers": providers, "with_host": with_host}


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    with tempfile.TemporaryDirectory(prefix="provider-ec-") as td:
        root = Path(td).resolve()
        (root / ".editorconfig").write_text("root = true\n[*]\nindent_size = 2\n", encoding="utf-8")
        (root / "s.py").write_text("print(1)\n", encoding="utf-8")
        (root / "empty").mkdir()
        (root / "fake").mkdir()
        # A fake python3 that passes the `import neovim` probe: the host is "present".
        py = root / "fake" / "python3"
        py.write_text("#!/bin/sh\nprintf 3.12\nexit 0\n", encoding="utf-8")
        py.chmod(0o755)
        got, ref = collect(rvim, root), collect(nvim, root)

    def check(s: dict) -> list[str]:
        bad = []
        if "charset" not in s["keywords"]:
            bad.append(f"rvim editorconfig keywords look wrong: {s['keywords']}")
        if s["with_host"] != [1, 2, 1, 1]:
            bad.append(f"rvim did not detect the fake python3 host: {s['with_host']}")
        return bad

    return report(name, got, ref, extra_failures=check(got))


if __name__ == "__main__":
    raise SystemExit(main())
