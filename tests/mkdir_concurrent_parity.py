#!/usr/bin/env python3
"""mkdir(path, 'p') succeeds when another process makes the same directories at the same time.

The editor and its UI client both create ~/.local/state/nvim at the first start with a new HOME. The one
that came second to a component took "exists" for a failure, wrote nvim.log into the current directory and
stopped the start at `log: ".../nvim.log" not accessible` with a hit-enter prompt. nvim 0.12.6 has the
same race and loses it less often, so it is not asked here. What must stay an error is compared with it.
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

EDITORS, ROUNDS = 3, 400
RACE = r"""
local root, failed = vim.env.ROOT, {}
vim.fn.writefile({}, root .. '/ready' .. vim.env.NUMBER)
while not vim.uv.fs_stat(root .. '/go') do end
for i = 1, %d do
  local ok, err = pcall(vim.fn.mkdir, ('%%s/%%d/a/b/c/d/e'):format(root, i), 'p')
  if not ok then failed[#failed + 1] = err end
end
vim.fn.writefile({ vim.json.encode({ #failed, failed[1] or '' }) }, root .. '/result' .. vim.env.NUMBER)
""" % ROUNDS
ERRORS = r"""
local root, out = vim.env.ROOT, {}
vim.fn.writefile({}, root .. '/file')
vim.uv.fs_symlink(root .. '/nowhere', root .. '/dangling')
vim.uv.fs_symlink(root, root .. '/linked')
vim.fn.mkdir(root .. '/shut', '', tonumber('500', 8))
for _, path in ipairs({ 'file', 'file/a', 'file/a/b', 'dangling', 'dangling/a', 'linked/new/a', 'shut/a/b', 'new', 'new/', 'x//y/', 'x/../z/w', '' }) do
  for _, flags in ipairs({ '', 'p' }) do
    for time = 1, 2 do
      local ok, result = pcall(vim.fn.mkdir, root .. '/' .. path, flags)
      out[#out + 1] = ('%s %q %d: %s'):format(path, flags, time, tostring(result):gsub(vim.pesc(root), 'ROOT'))
    end
  end
end
vim.fn.writefile(out, root .. '/errors')
"""


def start(binary: str, root: Path, script: str, number: int = 0) -> subprocess.Popen[bytes]:
    file = root / f"script{number}.lua"
    file.write_text(script)
    return subprocess.Popen(
        [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", str(file), "+qa!"],
        env=editor_env(binary, ROOT=str(root), NUMBER=str(number)), stdin=subprocess.DEVNULL,
    )


def race(binary: str, root: Path) -> list[str]:
    editors = [start(binary, root, RACE, n) for n in range(EDITORS)]
    limit = time.monotonic() + 60
    while not all((root / f"ready{n}").exists() for n in range(EDITORS)) and time.monotonic() < limit:
        time.sleep(0.01)
    (root / "go").touch()
    for editor in editors:
        editor.wait(timeout=120)
    results = [json.loads((root / f"result{n}").read_text()) for n in range(EDITORS)]
    return [f"{count} of {ROUNDS} failed, first: {first}" for count, first in results if count]


def errors(binary: str, root: Path) -> list[str]:
    root = root.resolve()
    start(binary, root, ERRORS).wait(timeout=60)
    (root / "shut").chmod(0o700)
    return (root / "errors").read_text().splitlines()


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b, tempfile.TemporaryDirectory() as c:
        failures = race(binary, Path(a))
        got, want = errors(binary, Path(b)), errors(oracle_path(), Path(c))
    failures += [f"nvim {w!r}, rvim {g!r}" for w, g in zip(want, got, strict=True) if w != g]
    for failure in failures:
        print("FAIL:", failure)
    if not failures:
        print(f"mkdir 'p': {EDITORS} editors x {ROUNDS} shared paths, {len(got)} other answers identical to nvim")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
