#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.uv getnameinfo, signal (start/stop/oneshot), poll and socket poll, tcp extras,
stream write-queue/blocking, pipe extras (bind2, getsockname, chmod, pending_*),
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local uv = vim.uv
local l_host, l_serv = uv.getnameinfo({ ip = "127.0.0.1", port = 80 })
local sig = assert(uv.new_signal())
local sig_s = uv.signal_start(sig, "sigusr1", function() end)
local sig_st = uv.signal_stop(sig)
local sig_1 = uv.signal_start_oneshot(sig, "sigusr1", function() end)
uv.signal_stop(sig)
sig:close()
local pf = assert(uv.pipe())
local poll = assert(uv.new_poll(pf.read))
local ps = uv.poll_start(poll, "r", function() end)
local pst = uv.poll_stop(poll)
poll:close()
uv.fs_close(pf.read)
uv.fs_close(pf.write)
local sp = assert(uv.socketpair("stream", nil, { nonblock = true }, { nonblock = true }))
local spoll = assert(uv.new_socket_poll(sp[1]))
local sps = uv.poll_start(spoll, "w", function() end)
local spst = uv.poll_stop(spoll)
spoll:close()
uv.fs_close(sp[1])
uv.fs_close(sp[2])
local tcp = assert(uv.new_tcp())
assert(uv.tcp_bind(tcp, "127.0.0.1", 0))
local nodelay = uv.tcp_nodelay(tcp, true)
local keepalive = uv.tcp_keepalive(tcp, true, 60)
local sim = uv.tcp_simultaneous_accepts(tcp, true)
local wq1 = tcp:get_write_queue_size()
local wq2 = uv.stream_get_write_queue_size(tcp)
local blk1 = tcp:set_blocking(false)
local blk2 = uv.stream_set_blocking(tcp, false)
tcp:close()
-- Relative socket path: each editor runs in its own temp cwd.
local pipe = assert(uv.new_pipe(false))
local pb2 = uv.pipe_bind2(pipe, "l.sock")
local psock = uv.pipe_getsockname(pipe)
local pchmod = uv.pipe_chmod(pipe, "rw")
local pcnt = uv.pipe_pending_count(pipe)
uv.pipe_pending_instances(pipe, 4)
local ptype = uv.pipe_pending_type(pipe)
pipe:close()
vim.fn.writefile({ vim.json.encode({
  gni_host = l_host,
  gni_serv = l_serv,
  sig = { sig_s, sig_st, sig_1 },
  poll = { ps, pst, sps, spst },
  tcp_opts = { nodelay, keepalive, sim },
  stream = { wq1, wq2, blk1, blk2 },
  pipe_opts = { pb2, pchmod, pcnt, ptype == nil },
  psock = psock,
  extra_fns = type(uv.tcp_open) == "function" and type(uv.tcp_close_reset) == "function"
    and type(uv.pipe_connect2) == "function" and type(uv.pipe_getpeername) == "function",
}) }, vim.env.PARITY_RESULT)
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE,
                             check=lambda g: [] if g["psock"] == "l.sock" else [f"rvim pipe: {g}"]))
