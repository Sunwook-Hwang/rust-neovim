#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.uv UDP loopback round trip and options (broadcast, ttl, multicast, send queue,
connect, getpeername, try_send), tty_reset_mode, and the udp/tty function set,
rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local uv = vim.uv

-- 1. Lua UDP loopback round-trip + options
local l_rx = assert(uv.new_udp())
assert(uv.udp_bind(l_rx, "127.0.0.1", 0))
local l_rx_addr = assert(uv.udp_getsockname(l_rx))
local l_got = nil
assert(uv.udp_recv_start(l_rx, function(err, data)
  assert(not err, err)
  if data then l_got = data end
end))

local l_tx = assert(uv.new_udp())
assert(uv.udp_bind(l_tx, "127.0.0.1", 0))
local l_bcast = uv.udp_set_broadcast(l_tx, true)
local l_ttl = uv.udp_set_ttl(l_tx, 32)
local l_mloop = uv.udp_set_multicast_loop(l_tx, true)
local l_mttl = uv.udp_set_multicast_ttl(l_tx, 2)
local l_sq_sz = uv.udp_get_send_queue_size(l_tx)
local l_sq_cnt = uv.udp_get_send_queue_count(l_tx)
assert(uv.udp_connect(l_tx, "127.0.0.1", l_rx_addr.port))
local l_peer = assert(uv.udp_getpeername(l_tx))
local l_sent = assert(uv.udp_try_send(l_tx, "ping-udp", nil, nil))

assert(vim.wait(30000, function() return l_got ~= nil end, 10), "Lua UDP recv timed out")
uv.udp_recv_stop(l_rx)
l_rx:close()
l_tx:close()

-- 2. Lua TTY (reset_mode + vterm_state)
local l_reset = uv.tty_reset_mode()
local l_vt_ok = uv.tty_get_vterm_state()

local lua = {
  got = l_got,
  sent = l_sent,
  peer_ip = l_peer.ip,
  peer_port_ok = l_peer.port == l_rx_addr.port,
  opts = { l_bcast, l_ttl, l_mloop, l_mttl, l_sq_sz, l_sq_cnt },
  tty_reset = l_reset,
  all_procs = type(uv.udp_open) == "function"
    and type(uv.udp_send) == "function"
    and type(uv.udp_try_send2) == "function"
    and type(uv.udp_set_membership) == "function"
    and type(uv.udp_set_multicast_interface) == "function"
    and type(uv.udp_set_source_membership) == "function"
    and type(uv.new_tty) == "function"
    and type(uv.tty_set_mode) == "function"
    and type(uv.tty_get_winsize) == "function"
    and type(uv.tty_set_vterm_state) == "function"
    and type(uv.tty_get_vterm_state) == "function",
}

vim.fn.writefile({ vim.json.encode(lua) }, vim.env.PARITY_RESULT)
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE,
                             check=lambda g: [] if g.get("got") == "ping-udp" else [f"rvim udp: {g}"]))
