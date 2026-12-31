#!/usr/bin/env python3
"""What vim.uv says about the system is what nvim 0.12.6 says on the same system.

The tables `constants` and `errno`, the names of signals and IP protocols (/etc/protocols), the priority of
a thread and the memory. Linux has names, limits (control groups) and priorities that macOS has not.
"""
from __future__ import annotations

import difflib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
local uv, lines = vim.uv, {}
local function add(name, ...) lines[#lines + 1] = name .. '\t' .. vim.inspect({ ... }):gsub('%s+', ' ') end
for _, group in ipairs({ 'constants', 'errno' }) do
  for name, value in vim.spairs(uv[group]) do add(group .. '.' .. name, tostring(value)) end
end
for code = 0, 140 do add('sys error ' .. code, uv.translate_sys_error(code)) end
local function pair(...)
  local answer = { pcall(uv.socketpair, ...) }
  if type(answer[2]) ~= 'table' then return answer end
  uv.fs_close(answer[2][1]) uv.fs_close(answer[2][2])
  return 'a pair'
end
for _, protocol in ipairs({ 'tcp', 'udp', 'icmp', 'ip', 'TCP', 'IP', 'sctp', 'SCTP', 'ipv6', 'igmp', 'ospf', 'udplite',
                            'ipv6-icmp', 'hopopt', 'nope', '6', '#', '', 0, 1, 2, 6, 17, 41, 58, 132, 300, -1 }) do
  for _, socktype in ipairs({ false, 'stream', 'dgram', 'raw' }) do
    add(('address %s %s'):format(protocol, socktype), pcall(uv.getaddrinfo, '127.0.0.1', nil, { protocol = protocol, socktype = socktype or nil }))
  end
  add('pair ' .. protocol, pair(nil, protocol))
end
for _, socktype in ipairs({ 'stream', 'dgram', 'raw', 'seqpacket', 'rdm', 'bad' }) do add('pair type ' .. socktype, pair(socktype)) end
for _, family in ipairs({ 'unix', 'inet', 'inet6', 'ipx', 'netlink', 'x25', 'ax25', 'atmpvc', 'appletalk', 'packet', 'INET' }) do
  add('family ' .. family, pcall(uv.getaddrinfo, '127.0.0.1', nil, { family = family, socktype = 'stream' }))
end
local signals = { 'sigpwr', 'sigstkflt', 'sigpoll', 'sigio', 'siginfo', 'sigemt', 'sigsys', 'SIGTERM', 'term', 'sigkill' }
for number = 1, 65 do signals[#signals + 1] = number end
for _, signal in ipairs(signals) do
  local handle = uv.new_signal()
  add('signal ' .. signal, pcall(handle.start, handle, signal, function() end))
  handle:close()
end
for _, signal in ipairs({ 'sigpwr', 'sigstkflt', 'sigpoll', 'sigusr1', 16, 29, 30 }) do
  local ended
  local child = uv.spawn('sleep', { args = { '9' } }, function(...) ended = { ... } end)
  add('kill ' .. signal, pcall(child.kill, child, signal))
  vim.wait(200, function() return ended end)
  add('ended ' .. signal, ended)
  if not ended then child:kill('sigkill') vim.wait(5000, function() return ended end) end
  child:close()
end
local thread = uv.thread_self()
add('priority', uv.thread_getpriority(thread), uv.os_getpriority(0))
add('nice', uv.os_setpriority(0, 3), uv.thread_getpriority(thread))
for _, priority in ipairs({ 0, 1, -1, -2, 2, 3 }) do
  add('set priority ' .. priority, pcall(uv.thread_setpriority, thread, priority))
  add('priority', uv.thread_getpriority(thread), uv.os_getpriority(0))
end
add('memory', uv.get_total_memory(), uv.get_constrained_memory())
local memory = { free = 0, available = 0 }
for _ = 1, 5 do
  for kind, most in pairs(memory) do memory[kind] = math.max(most, uv['get_' .. kind .. '_memory']() / uv.get_total_memory()) end
  uv.sleep(20)
end
local out = assert(io.open(vim.env.OUT, 'wb'))
out:write(vim.json.encode({ lines = lines, memory = memory }))
out:close()
"""


def run(binary: Path, tmp: Path) -> dict:
    script, out = tmp / "probe.lua", tmp / f"{binary.parent.parent.name}.json"
    script.write_text(SCRIPT)
    done = subprocess.run([binary, "--clean", "-u", "NONE", "-l", script], env=editor_env(binary, OUT=str(out)), cwd=tmp,
                          capture_output=True, text=True, timeout=120)
    assert done.returncode == 0, f"{binary}: {done.returncode} {done.stderr[-800:]}"
    return json.loads(out.read_text())


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="uv-system-") as tmp:
        first, got, last = run(pinned_nvim(), Path(tmp)), run(rvi, Path(tmp)), run(pinned_nvim(), Path(tmp))
    want = first["lines"]
    failed: list = list(difflib.unified_diff(want, got["lines"], "nvim", "rvim", lineterm="", n=0))
    print(*(line[:300] for line in failed[:60]), sep="\n")
    # The memory moves all the time: it is compared as a part of the whole.
    for kind, part in got["memory"].items():
        parts = first["memory"][kind], last["memory"][kind]
        print(f"{kind} memory: rvim {part:.2f}, nvim {parts[0]:.2f} and {parts[1]:.2f}")
        if not min(parts) - 0.1 < part < max(parts) + 0.1:
            failed.append((kind, part))
    print(f"uv_system_answers_parity: {len(want)} answers, {'FAIL' if failed else 'all as nvim 0.12.6'}")
    return int(bool(failed))


if __name__ == "__main__":
    sys.exit(main())
