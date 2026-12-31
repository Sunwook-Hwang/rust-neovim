#!/usr/bin/env python3
# mode: --headless (the state directory of a test run, no init.lua involved)
"""No test may read or write the user's config, data, state or cache directories.

Editors that tests started without an environment of their own wrote their errors and swap files
into the user's ~/.local/state. So whatever runs the `make test` commands sets the four XDG
directories, and this test checks it from the inside:
1. `test:` in the Makefile exports all four below build/test-xdg.
2. In this run (make or the gate's parallel runner) they are set and are not the user's own, and
   no NVIM_LOG_FILE of a surrounding editor is inherited.
3. rvim started with the environment of the run and the user's real HOME, as a careless test would,
   uses these directories and writes its log there.

Usage: python3 tests/user_dirs_untouched_verify.py <rvim>
"""

from __future__ import annotations

import json
import os
import pwd
import re
import subprocess
import sys
from pathlib import Path

from _editor_env import ROOT, editor_env

HOME = Path(pwd.getpwuid(os.getuid()).pw_dir)
USERS = {"config": ".config", "data": ".local/share", "state": ".local/state", "cache": ".cache"}
PROBE = """
pcall(vim.fn.serverstart, '/nonexistent-user-dirs-probe/x')
local dirs = {}
for _, kind in ipairs({'config', 'data', 'state', 'cache'}) do dirs[kind] = vim.fn.stdpath(kind) end
io.write(vim.json.encode({dirs = dirs, log = vim.env.NVIM_LOG_FILE}))
"""


def variable(kind: str) -> str:
    return f"XDG_{kind.upper()}_HOME"


def main() -> int:
    makefile = (ROOT / "Makefile").read_text(encoding="utf-8")
    errors = [
        f"Makefile: `test:` does not export {variable(kind)} below build/test-xdg"
        for kind in USERS
        if not re.search(rf"^test: export {variable(kind)} := \$\(CURDIR\)/build/test-xdg/{kind}$", makefile, re.M)
    ]
    run = {}
    for kind, user in USERS.items():
        value = os.environ.get(variable(kind), "")
        run[kind] = Path(value).resolve()
        if not value or run[kind].is_relative_to((HOME / user).resolve()):
            errors.append(f"the test runner sets {variable(kind)}={value!r}: a test can reach ~/{user}")
    if os.environ.get("NVIM_LOG_FILE"):
        errors.append(f"the test runner passes on NVIM_LOG_FILE={os.environ['NVIM_LOG_FILE']}")

    if not errors:
        binary = Path(sys.argv[1]).resolve()
        env = editor_env(binary, home=HOME, **{variable(kind): os.environ[variable(kind)] for kind in USERS})
        command = [str(binary), "--clean", "--headless", f"+lua {PROBE.strip().replace(chr(10), ' ')}", "+qa!"]
        result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=30)
        try:
            seen = json.loads(result.stdout)
        except json.JSONDecodeError:
            print(f"FAIL: no answer from the editor: {result.stdout!r} {result.stderr!r}")
            return 1
        for kind, path in seen["dirs"].items():
            if not Path(path).resolve().is_relative_to(run[kind]):
                errors.append(f"stdpath({kind!r}) is {path}, not below {run[kind]}")
        log = Path(seen["log"]).resolve()
        if not log.is_relative_to(run["state"]):
            errors.append(f"the log is {log}, not below {run['state']}")
        elif "nonexistent-user-dirs-probe" not in log.read_text(encoding="utf-8", errors="replace"):
            errors.append(f"the probe's error is not in {log}")

    for error in errors:
        print("FAIL:", error)
    if not errors:
        print("PASS user_dirs_untouched_verify: tests cannot reach the user's directories")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
