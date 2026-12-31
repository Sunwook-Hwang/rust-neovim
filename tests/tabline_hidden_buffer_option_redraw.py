#!/usr/bin/env python3
"""Reading an option of a buffer no window in the current tab shows redraws the tabline.

after `:tabnew` and an edit, a config tabline that caches its text and clears the
cache on BufModifiedSet kept showing the new buffer without its '+'. In nvim the cached text goes
stale too, but a later `vim.bo[buf]` read for the buffer of the other tab repairs it: the read
enters the autocmd window through `aucmd_prepbuf`, whose `win_enter` sets `redraw_tabline`, and the
next screen update evaluates the tabline again. rvim read the option straight from the buffer
without that flag, so the stale tabline stayed.

The editor runs in a real pty. A TextChangedI hook draws the tabline before BufModifiedSet clears
the cache, which makes the stale state certain. The test then reads `vim.bo[1].buftype` over
--remote-expr and checks that row 1 shows "1 3+" (buffer 2 is an unlisted scratch buffer), and that it equals nvim 0.12.6 when present.

Usage: tabline_hidden_buffer_option_redraw.py [rvim-binary]
"""
from __future__ import annotations
from _pty_process import PtyProcess

import os
import pty
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
CLIENT = ORACLE if ORACLE.is_file() else Path("nvim")
ROW1 = "join(map(range(1, &columns), 'screenstring(1, v:val)'), '')"

INIT = r"""
vim.o.showtabline = 2
local cache
function _G.F87Tabline()
  if not cache then
    local items = {}
    for _, info in ipairs(vim.fn.getbufinfo({ buflisted = 1 })) do
      items[#items + 1] = info.bufnr .. (info.changed == 1 and '+' or '')
    end
    cache = table.concat(items, ' ')
  end
  return cache
end
vim.o.tabline = '%!v:lua.F87Tabline()'
vim.api.nvim_create_autocmd({ 'BufAdd', 'BufEnter', 'BufModifiedSet' }, {
  callback = function() cache = nil end,
})
vim.api.nvim_create_autocmd('TextChangedI', { callback = function() vim.cmd('redrawtabline') end })
-- Allocate the autocmd window now, so the read under test is not its first use.
local scratch = vim.api.nvim_create_buf(false, true)
local _ = vim.bo[scratch].buftype
"""


def drain(fd: int) -> None:
    while select.select([fd], [], [], 0)[0]:
        try:
            if not os.read(fd, 65536):
                return
        except OSError:
            return


def remote(sock: Path, expr: str) -> str | None:
    proc = subprocess.run([str(CLIENT), "--server", str(sock), "--remote-expr", expr],
                          stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10)
    return proc.stdout.strip() if proc.returncode == 0 else None


def wait_for(fd: int, sock: Path, expr: str, want: str) -> bool:
    deadline = time.time() + 10
    while time.time() < deadline:
        drain(fd)
        if sock.exists() and remote(sock, expr) == want:
            return True
        time.sleep(0.05)
    return False


def run(binary: Path, runtime: Path | None) -> dict[str, str]:
    with tempfile.TemporaryDirectory(prefix="f87-") as tmp:
        td = Path(tmp)
        (td / "init.lua").write_text(INIT)
        (td / "a.txt").write_text("alpha\n")
        sock = td / "s"
        env = {k: v for k, v in os.environ.items() if not k.startswith("NVIM") and k not in ("VIMINIT", "MYVIMRC")}
        env.update(TERM="xterm-256color", XDG_CONFIG_HOME=str(td / "c"), XDG_DATA_HOME=str(td / "d"),
                   XDG_STATE_HOME=str(td / "s_"), XDG_CACHE_HOME=str(td / "k"))
        if runtime is None:
            env.pop("VIMRUNTIME", None)
        else:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "-u", "init.lua", "-i", "NONE", "-n", "--listen", sock, "a.txt"],
                            env, cwd=td, size=(10, 40))
        fd = editor.fd
        try:
            result: dict[str, str] = {}
            if not wait_for(fd, sock, "bufname()", "a.txt"):
                return {"error": "editor did not start"}
            os.write(fd, b":tabnew\r")
            if not wait_for(fd, sock, "tabpagenr()", "2"):
                return {"error": ":tabnew did not run"}
            os.write(fd, b"i!\x1b")
            if not wait_for(fd, sock, "&modified . mode()", "1n"):
                return {"error": "edit did not finish"}
            result["before"] = remote(sock, ROW1) or ""
            remote(sock, "luaeval('vim.bo[1].buftype')")
            deadline = time.time() + 2
            while time.time() < deadline:
                drain(fd)
                result["after"] = remote(sock, ROW1) or ""
                if "3+" in result["after"]:
                    break
                time.sleep(0.05)
            return result
        finally:
            editor.close()


def main() -> int:
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory() as tmp:
        got = run(binary, merged_runtime(Path(tmp)))
    print(f"rvim: {got}")
    if "error" in got:
        print(f"FAIL: {got['error']}")
        return 1
    failed = False
    if got["after"] != "1 3+":
        print("FAIL: tabline is not '1 3+' after reading an option of the other tab's buffer")
        failed = True
    if ORACLE.is_file():
        want = run(ORACLE, None)
        print(f"nvim 0.12.6: {want}")
        if got != want:
            print("FAIL: tabline rows differ from nvim 0.12.6")
            failed = True
    else:
        print(f"SKIP nvim comparison: {ORACLE} not found")
    if failed:
        return 1
    print("PASS: reading an option of a buffer shown only in another tab redraws the tabline")
    return 0


if __name__ == "__main__":
    sys.exit(main())
