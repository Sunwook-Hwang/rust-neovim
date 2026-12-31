#!/usr/bin/env python3
"""Fresh swap headers must reflect changes in the OS username lookup."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from _editor_env import editor_env

# A process-local fixture simulates a username change without modifying user accounts.
SHIM = r"""
#ifdef __linux__
#define _GNU_SOURCE
#include <dlfcn.h>
#endif
#include <pwd.h>
#include <stdlib.h>
#include <unistd.h>

#ifdef __APPLE__
static struct passwd *fixture_getpwuid(uid_t uid) {
  struct passwd *original = getpwuid(uid);
#else
struct passwd *getpwuid(uid_t uid) {
  struct passwd *(*next)(uid_t) = dlsym(RTLD_NEXT, "getpwuid");
  struct passwd *original = next(uid);
#endif
  const char *name = getenv("RS176_TEST_USERNAME");
  static struct passwd entry;
  if (!original || !name || uid != getuid()) return original;
  entry = *original;
  entry.pw_name = (char *)name;
  return &entry;
}

/* Neovim asks with getpwuid, rvim with getpwuid_r. */
#ifdef __APPLE__
static int fixture_getpwuid_r(uid_t uid, struct passwd *entry, char *text, size_t len, struct passwd **found) {
  int code = getpwuid_r(uid, entry, text, len, found);
#else
int getpwuid_r(uid_t uid, struct passwd *entry, char *text, size_t len, struct passwd **found) {
  int (*next)(uid_t, struct passwd *, char *, size_t, struct passwd **) = dlsym(RTLD_NEXT, "getpwuid_r");
  int code = next(uid, entry, text, len, found);
#endif
  const char *name = getenv("RS176_TEST_USERNAME");
  if (code == 0 && *found && name && uid == getuid()) (*found)->pw_name = (char *)name;
  return code;
}

#ifdef __APPLE__
__attribute__((used, section("__DATA,__interpose")))
static const struct { const void *replacement; const void *original; } interpose[] = {
  {(const void *)fixture_getpwuid, (const void *)getpwuid},
  {(const void *)fixture_getpwuid_r, (const void *)getpwuid_r},
};
#endif
"""

LUA = r"""
vim.opt.directory = vim.fn.getcwd()
vim.opt.updatecount = 100
vim.opt.swapfile = true
local ffi = require("ffi")
ffi.cdef([[int setenv(const char *, const char *, int);]])
local usernames = {}
for i, user in ipairs({"first-user", "second-user"}) do
  assert(ffi.C.setenv("RS176_TEST_USERNAME", user, 1) == 0)
  local file = "fixture" .. i .. ".txt"
  vim.cmd("edit! " .. file)
  vim.bo.swapfile = false
  vim.bo.swapfile = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {"text"})
  vim.cmd.preserve()
  local swap = vim.fn.swapname(vim.api.nvim_get_current_buf())
  assert(vim.fn.fnamemodify(swap, ":t") == file .. ".swp", swap)
  usernames[i] = assert(vim.fn.swapinfo(swap).user)
end
vim.fn.writefile({vim.json.encode(usernames)}, "users.json")
vim.cmd("qa!")
"""


def probe(binary: Path, runtime: Path | None, root: Path, shim: Path) -> list[str]:
    for i in (1, 2):
        (root / f"fixture{i}.txt").write_text(f"line {i}\n")
    (root / "probe.lua").write_text(LUA)
    env = editor_env(binary)
    preload = "DYLD_INSERT_LIBRARIES" if sys.platform == "darwin" else "LD_PRELOAD"
    env.update({preload: str(shim), "RS176_TEST_USERNAME": "first-user",
                "NVIM_LOG_FILE": str(root / "editor.log")})
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [binary, "--headless", "-u", "NONE", "-i", "NONE", "-S", "probe.lua"],
        cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15,
    )
    output = root / "users.json"
    if result.returncode or not output.is_file():
        raise SystemExit(f"{binary}: no swap result ({result.returncode}): {result.stderr}")
    return json.loads(output.read_text())


if __name__ == "__main__":
    if sys.platform not in {"darwin", "linux"}:
        print("SKIP: getpwuid fixture supports macOS and Linux")
        sys.exit(0)
    cc = shutil.which("cc")
    if cc is None:
        raise SystemExit("getpwuid fixture needs a C compiler")
    oracle = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
    binary = Path(sys.argv[1]).resolve()
    expected = ["first-user", "second-user"]
    with tempfile.TemporaryDirectory(prefix="swap-username-") as tmp:
        root = Path(tmp)
        src = root / "shim.c"
        src.write_text(SHIM)
        shim = root / "shim.so"
        flags = ["-dynamiclib"] if sys.platform == "darwin" else ["-shared", "-fPIC"]
        libs = [] if sys.platform == "darwin" else ["-ldl"]
        subprocess.run([cc, *flags, "-Wall", "-Wextra", "-o", shim, src, *libs], check=True)
        if oracle.is_file():
            control = root / "oracle"
            control.mkdir()
            reference = probe(oracle, None, control, shim)
            assert reference == expected, (oracle, reference, expected)
        runtime = Path(__file__).resolve().parents[1] / "runtime"
        observed = probe(binary, runtime, root, shim)
        assert observed == expected, (binary, observed, expected)
    print("swap_username_refresh_parity: new swap headers pick up username changes")
