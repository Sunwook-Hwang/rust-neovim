#!/usr/bin/env python3
"""Heredoc end markers (`let =<<`, `:lua <<`, trim / no trim, indented / column-0 markers,
inside and outside :function) end where nvim 0.12.6 ends them.

rvim's :function body reader (matches_heredoc_marker) accepted the raw line only when it was
ALL whitespace, while nvim accepts it when it does not START with whitespace
(skipwhite(theline) == theline). So an END at column 0 never closed a trimmed heredoc: the
whole function failed to define (E1145 / E193) and the plugin broke. Found by Vim oldtest
test_let Test_let_heredoc_trim_no_indent_marker.

Usage: func_heredoc_trim_marker_parity.py [rvi-binary]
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
# Each case: function body lines; the function returns the heredoc (or 'after' marker).
CASES = [
    ["  let t =<< trim END", "  Text", "  with", "END", "  return t"],
    ["  let t =<< trim END", "    a", "  b", "  END", "  return t"],
    ["  let t =<< trim END", "  a", "\tEND", "  END", "  return t"],
    ["  let t =<< trim END", "  a", "    END", "  END", "  return t"],
    ["  let t =<< trim eval END", "  {1+1}", "END", "  return t"],
    ["  let t =<< END", "  a", "END", "  return t"],
    ["  let t =<< END", "  a", "  END", "END", "  return t"],
    ["  const t =<< trim END", "  x", "END", "  return t"],
    ["  if 1", "    let t =<< trim END", "    y", "END", "  endif", "  return t"],
    ["  if 1", "    let t =<< trim END", "    y", "  END", "    END", "  endif", "  return t"],
    ["  lua << trim EOF", "    vim.g.hx = 1", "EOF", "  return g:hx"],
    ["  lua << trim EOF", "    vim.g.hy = 2", "    EOF", "  return g:hy"],
    ["  lua << EOF", "vim.g.hz = 3", "EOF", "  return g:hz"],
    ["  lua << EOF", "vim.g.hw = 4", "  EOF", "EOF", "  return g:hw"],
    ["  lua << trim EOF", "    vim.g.hv = 5", "\tEOF", "  EOF", "  return g:hv"],
    ["let t =<< trim END", "  a", "END", "return t"],
    ["let t =<< trim END", "a", "END", "return t"],
    ["  let t =<< trim END", "", "  b", "END", "  return t"],
    ["  let [a, b] =<< trim END", "  1", "  2", "END", "  return [a, b]"],
    ["  let t =<< trim END", "  x", "  END  ", "END", "  return t"],
]
# Each case: script lines sourced at top level (outside :function); result is g:r.
SCRIPT_CASES = [
    ["  let g:r =<< trim END", "  Text", "END"],
    ["  let g:r =<< trim END", "    a", "  END"],
    ["  let g:r =<< END", "  a", "  END", "END"],
    ["let g:r =<< trim END", "  a", "END"],
    ["  let g:r =<< trim END", "  a", "\tEND", "END"],
    ["  lua << trim EOF", "    vim.g.r = 'lt'", "EOF"],
    ["  lua << trim EOF", "    vim.g.r = 'li'", "  EOF"],
    ["  lua << EOF", "vim.g.r = 'ln'", "EOF"],
    ["if 1", "  let g:r =<< trim END", "  x", "END", "endif"],
]


def probe(tmp: Path) -> str:
    lines = ["let g:out = []"]
    for i, body in enumerate(CASES):
        (tmp / f"case{i}.vim").write_text("\n".join([f"func! F{i}()", *body, "endfunc", ""]), encoding="utf-8")
        lines.append("try")
        lines.append(f"  source case{i}.vim")
        lines.append(f"  let g:out += ['{i} ' .. string(F{i}())]")
        lines.append("catch")
        lines.append(f"  let g:out += ['{i} !! ' .. v:exception]")
        lines.append("endtry")
    for i, body in enumerate(SCRIPT_CASES):
        (tmp / f"script{i}.vim").write_text("\n".join(["unlet! g:r", *body, ""]), encoding="utf-8")
        lines.append("try")
        lines.append(f"  source script{i}.vim")
        lines.append(f"  let g:out += ['s{i} ' .. string(get(g:, 'r', '<unset>'))]")
        lines.append("catch")
        lines.append(f"  let g:out += ['s{i} !! ' .. v:exception]")
        lines.append("endtry")
    lines += ["call writefile(g:out, $PARITY_OUT)", "qa!"]
    return "\n".join(lines) + "\n"


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    p = tmp / "probe.vim"
    p.write_text(probe(tmp), encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(p)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=60, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="fnheredoc-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"func_heredoc_trim_marker_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
