#!/usr/bin/env python3
"""Guard: scripts run by `make test` / `make verify` read the repo runtime/, not the upstream checkout's runtime.

Upstream independence removes the upstream source checkout, so a make-test script
that points VIMRUNTIME (or a file read) at it would stop working. Each remaining
reference must sit in ALLOWED with the reason it has to compare against upstream.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
UPSTREAM_RUNTIME = re.compile(r"upstream[\"' ,/]+neovim[\"' ,/]+runtime")
SCRIPT = re.compile(r"python3 ((?:tests|scripts)/\S+\.py)")
TARGETS = ("test:", "verify:", "verify-render:")

# path -> reason it must keep reading the upstream checkout's runtime.
ALLOWED: dict[str, str] = {}


def make_test_scripts() -> list[str]:
    scripts = []
    in_target = False
    for line in (ROOT / "Makefile").read_text().splitlines():
        if line and not line.startswith("\t"):
            in_target = line.startswith(TARGETS)
        elif in_target:
            scripts += SCRIPT.findall(line)
    return list(dict.fromkeys(scripts))


def main() -> int:
    scripts = make_test_scripts()
    assert len(scripts) > 100, f"parsed only {len(scripts)} make-test scripts"
    offenders = []
    for rel in scripts:
        text = (ROOT / rel).read_text()
        hits = [n for n, line in enumerate(text.splitlines(), 1) if UPSTREAM_RUNTIME.search(line)]
        if hits and rel not in ALLOWED:
            offenders.append(f"{rel}:{','.join(map(str, hits))}")
    stale = [rel for rel in ALLOWED if rel not in scripts or not UPSTREAM_RUNTIME.search((ROOT / rel).read_text())]
    for rel in offenders:
        print(f"FAIL upstream runtime reference: {rel}")
    for rel in stale:
        print(f"FAIL stale allowlist entry: {rel}")
    if offenders or stale:
        return 1
    print(f"ok: {len(scripts)} make-test scripts read runtime/ ({len(ALLOWED)} allowlisted)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
