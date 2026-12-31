#!/usr/bin/env python3
"""Parity test for vim.stricmp across C, en_US.UTF-8, and en_US.ISO8859-1 locales.

Verifies that rvi matches Neovim's STRICMP (strcasecmp) semantics for ASCII,
Latin-1 single-byte characters, UTF-8 multibyte strings, embedded NUL bytes,
and length differences.
"""
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

NVIM_CANDIDATES = [
    os.environ.get("NVIM_BIN", ""),
    os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim"),
    oracle_path() or "",
]


def find_nvim() -> str:
    for p in NVIM_CANDIDATES:
        if p and os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    raise RuntimeError("nvim binary not found for parity comparison")


LUA_SCRIPT = r"""
local cases = {
  { "Hello", "hELLO" },
  { "abc", "ABD" },
  { "ABD", "abc" },
  { "", "" },
  { "a", "" },
  { "", "a" },
  { "\192", "\224" },
  { "\224", "\192" },
  { "\214", "\246" },
  { "\192abc", "\224ABC" },
  { "a\0\192", "A\0\224" },
  { "a\0b", "A\0B" },
  { "a\0b", "a\0c" },
  { "a\0", "a" },
  { "a", "a\0" },
  { "\0", "" },
  { "À", "à" },
}
for i, pair in ipairs(cases) do
  local r = vim.stricmp(pair[1], pair[2])
  io.stdout:write(string.format("%d:%d\n", i, r))
end
"""

LOCALES = ["C", "en_US.UTF-8", "en_US.ISO8859-1"]


def run_one(binary: str, script: str, loc: str, runtime_dir: str | None) -> list[str]:
    env = editor_env(binary)
    if runtime_dir is not None:
        env["VIMRUNTIME"] = runtime_dir
    env["LANG"] = loc
    env["LC_ALL"] = loc
    proc = subprocess.run(
        [binary, "-u", "NONE", "-n", "--headless", "-l", script],
        capture_output=True,
        text=True,
        env=env,
        timeout=20,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"{binary} ({loc}) failed rc={proc.returncode} stderr={proc.stderr!r}"
        )
    return [line.strip() for line in proc.stdout.splitlines() if line.strip()]


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
    nvim_bin = find_nvim()
    repo_root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    runtime_dir = os.path.join(repo_root, "runtime")

    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as f:
        f.write(LUA_SCRIPT)
        script = f.name

    failures = []
    total = 0
    try:
        for loc in LOCALES:
            nvim_out = run_one(nvim_bin, script, loc, None)
            rvi_out = run_one(rvi_bin, script, loc, runtime_dir)
            if len(nvim_out) != len(rvi_out):
                failures.append(f"{loc}: length mismatch nvim={len(nvim_out)} rvi={len(rvi_out)}")
                continue
            for n_line, r_line in zip(nvim_out, rvi_out):
                total += 1
                if n_line != r_line:
                    failures.append(f"{loc} {n_line} (nvim) != {r_line} (rvi)")
    finally:
        os.unlink(script)

    if failures:
        print(f"FAIL vim_stricmp_locale_parity ({len(failures)}/{total} mismatches):")
        for msg in failures:
            print(f"  {msg}")
        return 1

    print(f"PASS vim_stricmp_locale_parity ({total}/{total} cases across {', '.join(LOCALES)})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
