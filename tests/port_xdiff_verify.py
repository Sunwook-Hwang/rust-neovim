#!/usr/bin/env python3
"""Verify Rust xdiff port against committed C-captured golden fixture.

Runs tests/fixtures/vendored/xdiff/corpus.lua against the built binary and
diffs output byte-for-byte against tests/fixtures/vendored/xdiff/golden.txt.
"""
import argparse
import difflib
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "tests/fixtures/vendored/xdiff"
CORPUS = FIXTURES / "corpus.lua"
GOLDEN_TXT = FIXTURES / "golden.txt"


def run_corpus(binary: Path) -> str:
    env = editor_env(binary)
    env.pop("VIM", None)
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-l", str(CORPUS)],
        env=env,
        capture_output=True,
        timeout=60,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"xdiff corpus failed (rc={proc.returncode}):\n"
            f"stderr={proc.stderr.decode(errors='replace')}"
        )
    return proc.stdout.decode("utf-8")


def default_binary() -> Path:
    candidate = ROOT / "build/reovim/bin/nvim"
    if candidate.is_file():
        return candidate
    return ROOT / "rvim"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=default_binary())
    parser.add_argument(
        "--capture",
        action="store_true",
        help="Record golden.txt from the C-backed .21 binary (one-time)",
    )
    args = parser.parse_args()

    actual = run_corpus(args.binary)
    if args.capture:
        GOLDEN_TXT.write_text(actual, encoding="utf-8")
        print(f"captured {GOLDEN_TXT} ({len(actual.splitlines())} lines)")
        return

    expected = GOLDEN_TXT.read_text(encoding="utf-8")
    if actual != expected:
        diff = "".join(
            difflib.unified_diff(
                expected.splitlines(True),
                actual.splitlines(True),
                fromfile="golden.txt",
                tofile="actual",
                n=2,
            )
        )
        sys.stderr.write(diff[:8000])
        raise SystemExit("xdiff corpus output differs from golden.txt")

    # Pin intentional ASCII-only whitespace behavior on UTF-8 0xA0 ('à' = C3 A0)
    # under UTF-8 locale (macOS libc isspace(0xA0) is true; Rust matches Git/glibc).
    env = editor_env(str(args.binary))
    env.pop("VIM", None)
    env["LC_ALL"] = "en_US.UTF-8"
    lua_check = (
        "local d = vim.text and vim.text.diff or vim.diff; "
        "for _, f in ipairs({'ignore_whitespace','ignore_whitespace_change','ignore_whitespace_change_at_eol'}) do "
        "  assert(#d('a\\xc3\\xa0\\n', 'a\\xc3\\n', { result_type = 'indices', [f] = true }) == 1, f) "
        "end; io.write('utf8_ws_ok\\n')"
    )
    proc = subprocess.run(
        [str(args.binary), "--clean", "--headless", "-u", "NONE", "-c", "lua " + lua_check, "-c", "qa!"],
        env=env,
        capture_output=True,
        timeout=30,
        check=False,
    )
    if proc.returncode != 0 or proc.stdout.decode("utf-8").strip() != "utf8_ws_ok":
        raise SystemExit(
            f"UTF-8 0xA0 whitespace check failed (rc={proc.returncode}): "
            f"stdout={proc.stdout!r} stderr={proc.stderr!r}"
        )

    print(f"port_xdiff_verify: ok ({len(actual.splitlines())} cases match golden.txt + UTF-8 0xA0 check)")


if __name__ == "__main__":
    main()
