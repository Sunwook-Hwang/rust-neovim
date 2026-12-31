#!/usr/bin/env python3
"""`make test` must never launch the system opener (macOS `open`, `xdg-open`, `wslview`).

The Makefile puts tests/fake_opener first on PATH for `make test`; the fake records each call in
build/test-opener-calls.log and starts nothing. This check runs last:
1. `open`, `xdg-open` and `wslview` resolve to the fakes, so no test can reach a real opener.
2. No test called one. A call means a test drove `vim.ui.open` / `:Open` / `gx` without
   stubbing the opener (e.g. `ui/set-open-handler!` or `vim.ui.open = ...`); each line names the
   call's cwd and HOME (usually the test's temp dir).
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FAKE = ROOT / "tests" / "fake_opener"
LOG = ROOT / "build" / "test-opener-calls.log"


def main() -> int:
    errors = []
    for name in ("open", "xdg-open", "wslview"):
        found = shutil.which(name)
        if found is None or Path(found).parent.resolve() != FAKE.resolve():
            errors.append(f"`{name}` resolves to {found}, not {FAKE}/{name}: run through `make test`")
    calls = LOG.read_text(encoding="utf-8").splitlines() if LOG.is_file() else []
    if calls:
        errors.append(f"{len(calls)} test call(s) reached the system opener:")
        errors += [f"  {line}" for line in calls]
    if errors:
        print("FAIL: check_no_real_opener", *errors, sep="\n")
        return 1
    print("OK: no test reached the system opener")
    return 0


if __name__ == "__main__":
    sys.exit(main())
