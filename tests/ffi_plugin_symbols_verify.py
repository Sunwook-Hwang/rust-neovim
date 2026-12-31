#!/usr/bin/env python3
"""Plugin `ffi.cdef` symbols behave the same in rvi as in C Neovim v0.12.5.

Runs one LuaJIT FFI probe against the pinned C editor (build/baseline/bin/nvim) and every built rvi
binary (build/reovim/bin/nvim, target/release/rvi), and requires byte-identical output. The probe
uses the symbols that popular plugins declare with ffi.cdef: nvim-ufo, statuscol.nvim, snacks.nvim
and nvim-bqf (find_window_by_handle), statuscol.nvim (display_tick, next_namespace_id), plenary
(utf_ptr2len), fzf-lua (channel_close), mini.nvim (CancelRedo); find_buffer_by_handle is the buffer
twin. Pointers are compared within a process, never printed.
"""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
C_NVIM = ROOT / "build/baseline/bin/nvim"
RVI_BINARIES = [ROOT / "build/reovim/bin/nvim", ROOT / "target/release/rvi"]

PROBE = r"""
local ffi = require('ffi')
ffi.cdef[[
typedef struct window_S win_T;
typedef struct file_buffer buf_T;
typedef struct { int type; char *msg; } Error;
win_T *find_window_by_handle(int window, Error *err);
buf_T *find_buffer_by_handle(int buffer, Error *err);
int utf_ptr2len(const char *p);
bool channel_close(uint64_t id, int part, const char **error);
void CancelRedo(void);
extern uint64_t display_tick;
extern int next_namespace_id;
]]
local C = ffi.C
local out = {}
local function put(...) out[#out + 1] = table.concat({ ... }, '\t') end
local function err() local e = ffi.new('Error'); e.type = -1; return e end
local function msg(e) return e.msg ~= nil and ffi.string(e.msg) or '' end

local e0, e1, e2 = err(), err(), err()
local w0 = C.find_window_by_handle(0, e0)
local w1 = C.find_window_by_handle(vim.api.nvim_get_current_win(), e1)
local wx = C.find_window_by_handle(424242, e2)
put('win', tostring(w0 ~= nil), tostring(w0 == w1), tostring(wx == nil), e0.type, e1.type, e2.type, msg(e2))
vim.cmd('vsplit')
local e3 = err()
local w2 = C.find_window_by_handle(vim.api.nvim_get_current_win(), e3)
put('win_split', tostring(w2 ~= nil), tostring(w2 ~= w1), e3.type)

local b0, b1, b2 = err(), err(), err()
local p0 = C.find_buffer_by_handle(0, b0)
local p1 = C.find_buffer_by_handle(vim.api.nvim_get_current_buf(), b1)
local px = C.find_buffer_by_handle(424242, b2)
put('buf', tostring(p0 ~= nil), tostring(p0 == p1), tostring(px == nil), b0.type, b1.type, b2.type, msg(b2))

for _, s in ipairs({ '', 'a', '\195\169', '\237\149\156', '\240\159\152\128', '\255', '\195' }) do
  put('utf_ptr2len', #s, C.utf_ptr2len(s))
end

local before = C.next_namespace_id
local ns = vim.api.nvim_create_namespace('ffi-probe')
put(
  'next_namespace_id',
  tostring(before >= 1),
  tostring(ns == before),
  tostring(C.next_namespace_id == ns + 1)
)

local t0 = tonumber(C.display_tick)
vim.cmd('redraw!')
local t1 = tonumber(C.display_tick)
put('display_tick', tostring(t1 >= t0))

local perr = ffi.new('const char *[1]')
local ok = C.channel_close(987654, 0, perr)
put('channel_close', tostring(ok), perr[0] ~= nil and ffi.string(perr[0]) or '')

vim.cmd('normal! ix')
C.CancelRedo()
put('CancelRedo', 'ok', vim.api.nvim_get_current_line())

io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def run(binary: Path, probe: Path) -> str:
    env = editor_env(binary)
    result = subprocess.run(
        [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "--noplugin", "-l", str(probe)],
        env=env, capture_output=True, text=True, timeout=60,
    )
    assert result.returncode == 0, (binary, result.returncode, result.stderr)
    return result.stdout


def main() -> None:
    rvis = [b for b in RVI_BINARIES if b.is_file()]
    if not C_NVIM.is_file() or not rvis:
        if os.environ.get("REOVIM_FFI_PROBE_OPTIONAL") == "1":
            print("ffi plugin symbols: skipped (missing C baseline or rvi binary)")
            return
        raise SystemExit(f"need {C_NVIM} (make baseline) and one of {RVI_BINARIES}")
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.lua"
        probe.write_text(PROBE)
        expected = run(C_NVIM, probe)
        for binary in rvis:
            got = run(binary, probe)
            if got != expected:
                sys.stderr.write(f"--- C {C_NVIM}\n{expected}--- rvi {binary}\n{got}")
                raise SystemExit(f"ffi probe differs: {binary}")
    print(f"ffi plugin symbols: {len(expected.splitlines())} probe lines identical to C v0.12.5 "
          f"({', '.join(b.name for b in rvis)})")


if __name__ == "__main__":
    main()
