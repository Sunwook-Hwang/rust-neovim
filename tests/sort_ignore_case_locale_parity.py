#!/usr/bin/env python3
"""Parity test: :sort i / :sort iu / :sort! i / :sort /pat/ i across en_US.UTF-8 and C locales.

Regression test: replacing libc strcasecmp (Neovim STRICMP)
with ASCII-only u8::to_ascii_lowercase broke locale-aware byte ordering on UTF-8 inputs
under en_US.UTF-8.
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from _editor_env import editor_env, oracle_path


CASES = [
    (
        "sort_i_multibyte",
        ["한글", "가나다", "αβγ", "ΑΒΓ", "日本語", "banana", "Apple", "apple"],
        "%sort i",
    ),
    (
        "sort_iu_multibyte",
        ["한글", "가나다", "αβγ", "ΑΒΓ", "日本語", "Apple", "apple", "BANANA", "banana"],
        "%sort iu",
    ),
    (
        "sort_bang_i_multibyte",
        ["한글", "가나다", "αβγ", "ΑΒΓ", "日本語", "banana", "Apple"],
        "%sort! i",
    ),
    (
        "sort_pat_i_multibyte",
        ["1:한글", "2:가나다", "3:αβγ", "4:ΑΒΓ", "5:日本語", "6:banana", "7:Apple"],
        "%sort /:/ i",
    ),
]


def run_case(binary: str, lines: list[str], cmd: str, locale: str) -> list[str]:
    env = editor_env(binary)
    env["LC_ALL"] = locale
    env["LANG"] = locale
    setup = (
        f"call setline(1, {json.dumps(lines, ensure_ascii=False)})"
        f" | {cmd}"
        " | echo json_encode(getline(1, '$'))"
        " | qall!"
    )
    proc = subprocess.run(
        [binary, "--headless", "-u", "NONE", "-i", "NONE", "-c", setup],
        env=env,
        capture_output=True,
        text=True,
        timeout=15,
        check=True,
    )
    out = (proc.stdout + proc.stderr).strip()
    start = out.rfind("[")
    end = out.rfind("]")
    if start == -1 or end == -1 or end < start:
        raise RuntimeError(f"unexpected output from {binary} ({locale}, {cmd}): {out!r}")
    return json.loads(out[start : end + 1])


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("bin_pos", nargs="?", help="Path to rvi binary")
    ap.add_argument("--bin", dest="bin_opt", help="Path to rvi binary")
    ap.add_argument("--nvim", default=oracle_path(), help="Path to oracle nvim")
    args = ap.parse_args()

    rvi_bin = args.bin_opt or args.bin_pos or "target/verify/rvi"
    nvim_bin = args.nvim
    if not os.path.exists(rvi_bin):
        print(f"FAIL: rvi binary not found: {rvi_bin}", file=sys.stderr)
        return 1

    failures = 0
    for locale in ("en_US.UTF-8", "C"):
        for name, lines, cmd in CASES:
            expected = run_case(nvim_bin, lines, cmd, locale)
            actual = run_case(rvi_bin, lines, cmd, locale)
            if actual != expected:
                print(
                    f"FAIL [{locale}] {name} ({cmd}):\n"
                    f"  nvim: {expected}\n"
                    f"  rvi : {actual}",
                    file=sys.stderr,
                )
                failures += 1
    if failures:
        return 1
    print(f"PASS sort_ignore_case_locale_parity ({len(CASES) * 2} cases across en_US.UTF-8 and C)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
