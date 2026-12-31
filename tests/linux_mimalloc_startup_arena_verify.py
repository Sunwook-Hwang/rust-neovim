#!/usr/bin/env python3
"""Keep Linux x86-64 startup from reserving mimalloc's 1 GiB automatic arena."""
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

from _editor_env import own_home

if sys.platform != "linux" or platform.machine() != "x86_64":
    print("SKIP Linux x86-64 mimalloc startup arena")
    sys.exit(0)

bin_path = Path(sys.argv[1]).resolve()
env = {key: value for key, value in own_home(os.environ).items()
       if not key.upper().startswith("MIMALLOC_")}
runtime = Path(__file__).resolve().parents[1] / "runtime"
if runtime.is_dir():
    env["VIMRUNTIME"] = str(runtime)
with tempfile.TemporaryDirectory() as tmp:
    script = Path(tmp) / "probe.lua"
    script.write_text("""
local ffi = require('ffi')
ffi.cdef('long mi_option_get(int option);')
local largest = 0
for line in io.lines('/proc/self/maps') do
  local first, last = line:match('^(%x+)-(%x+) rw.p %x+ %x+:%x+ 0%s*$')
  if first then
    largest = math.max(largest, tonumber(last, 16) - tonumber(first, 16))
  end
end
print(tonumber(ffi.C.mi_option_get(23)), largest)
""", encoding="utf-8")
    def probe(options):
        result = subprocess.run(
            [str(bin_path), "--headless", "--clean", "-l", str(script)],
            cwd=tmp, env=options, capture_output=True, text=True, check=True, timeout=10,
        )
        fields = (result.stdout + result.stderr).split()
        assert len(fields) == 2, result
        return tuple(map(int, fields))

    option, largest = probe(env)
    assert option == 0 and largest < 1024**3, (option, largest)
    option, largest = probe(dict(env, MIMALLOC_ARENA_RESERVE="1GiB"))
    assert option == 1024**2 and largest >= 1024**3, (option, largest)
print("PASS Linux x86-64 mimalloc startup arena")
