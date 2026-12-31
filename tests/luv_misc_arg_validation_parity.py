#!/usr/bin/env python3
"""Parity & regression test for uv.os_getenv / os_setenv / os_unsetenv / os_getpriority / os_setpriority.

Verifies exact parity with pinned nvim 0.12.6:
  - uv.os_getenv validates optional arg #2 (size) as integer and returns ENOENT without ': <name>' suffix
  - uv.os_setenv / uv.os_unsetenv return EINVAL without ': <name>' suffix
  - uv.os_getpriority requires integer arg #1 (rejects 0 args and nil)
  - uv.os_setpriority requires 2 integer args (rejects 1 arg)
"""

import argparse
import os
import subprocess
import sys

from _editor_env import editor_env, oracle_path


def find_oracle():
    for candidate in (
        os.environ.get("NVIM_ORACLE"),
        os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim"),
        oracle_path(),
    ):
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


LUA_SCRIPT = r"""
local uv = vim.uv
local out = {}
local function rec(k, ...)
  local parts = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    parts[i] = tostring(v)
  end
  out[#out + 1] = k .. "=" .. table.concat(parts, "|")
end

uv.os_setenv("REOVIM_PARITY_TEST_ENV", "abcdefghij")
rec("getenv_ok", uv.os_getenv("REOVIM_PARITY_TEST_ENV"))
rec("getenv_size_int", uv.os_getenv("REOVIM_PARITY_TEST_ENV", 3))
rec("getenv_size_nil", uv.os_getenv("REOVIM_PARITY_TEST_ENV", nil))
local ok_bad, err_bad = pcall(uv.os_getenv, "REOVIM_PARITY_TEST_ENV", "bad")
rec("getenv_size_bad", ok_bad, type(err_bad))
local ok_bool, err_bool = pcall(uv.os_getenv, "REOVIM_PARITY_TEST_ENV", false)
rec("getenv_size_bool", ok_bool, type(err_bool))
rec("getenv_missing", uv.os_getenv("REOVIM_PARITY_NONEXISTENT_XYZ"))
rec("setenv_empty", uv.os_setenv("", "x"))
rec("unsetenv_empty", uv.os_unsetenv(""))
uv.os_unsetenv("REOVIM_PARITY_TEST_ENV")

local ok_gp0, r_gp0 = pcall(uv.os_getpriority)
rec("getpriority_0arg", ok_gp0, type(r_gp0))
local ok_gpn, r_gpn = pcall(uv.os_getpriority, nil)
rec("getpriority_nil", ok_gpn, type(r_gpn))
local ok_gp_self, prio_self = pcall(uv.os_getpriority, 0)
rec("getpriority_0", ok_gp_self, type(prio_self))

local ok_sp1, r_sp1 = pcall(uv.os_setpriority, 0)
rec("setpriority_1arg", ok_sp1, type(r_sp1))
local ok_sp_nil, r_sp_nil = pcall(uv.os_setpriority, 0, nil)
rec("setpriority_nil2", ok_sp_nil, type(r_sp_nil))
if ok_gp_self and type(prio_self) == "number" then
  local ok_sp2, r_sp2 = pcall(uv.os_setpriority, 0, prio_self)
  rec("setpriority_2arg", ok_sp2, r_sp2)
end

-- #32: uv.os_setpriority validates range [-20, 19] -> EINVAL outside range
rec("setpriority_low_oob", uv.os_setpriority(0, -21))
rec("setpriority_high_oob", uv.os_setpriority(0, 20))
rec("setpriority_huge_oob", uv.os_setpriority(0, 999))

-- #29: tcp:keepalive requires integer arg #3 when enable=true
local tcp = uv.new_tcp()
local ok_ka_t0, r_ka_t0 = pcall(tcp.keepalive, tcp, true)
rec("tcp_keepalive_true_0", ok_ka_t0, type(r_ka_t0))
local ok_ka_tn, r_ka_tn = pcall(tcp.keepalive, tcp, true, nil)
rec("tcp_keepalive_true_nil", ok_ka_tn, type(r_ka_tn))
local ok_ka_t1, r_ka_t1 = pcall(tcp.keepalive, tcp, true, 10)
rec("tcp_keepalive_true_10", ok_ka_t1, r_ka_t1)
local ok_ka_f0, r_ka_f0 = pcall(tcp.keepalive, tcp, false)
rec("tcp_keepalive_false_0", ok_ka_f0, r_ka_f0)
tcp:close()

-- #701: a function that cannot be dumped is no argument error
for _, name in ipairs({ "new_work", "new_thread" }) do
  rec(name .. "_c_function", pcall(uv[name], print, print))
end

-- #910: LuaJIT has one name for both kinds of userdata
local light
local async = uv.new_async(function(x) light = x end)
async:send(vim.NIL)
vim.wait(1000, function() return light ~= nil end, 10)
async:close()
local pipe = uv.new_pipe(false)
rec("light_kind", type(light))
rec("light_new_async", pcall(uv.new_async, light))
rec("light_write", pcall(pipe.write, pipe, light))
rec("light_write_table", pcall(pipe.write, pipe, { light }))
rec("light_new_thread", pcall(uv.new_thread, function() end, light))
rec("light_queue", pcall(function() return uv.new_work(function() end, function() end):queue(light) end))
pipe:close()

-- #30: uv.chdir error string omits ': <path>' suffix
rec("chdir_missing", uv.chdir("/nonexistent_reovim_parity_dir_xyz"))

-- #31: uv.translate_sys_error(0) returns 0 values (nil, nil)
rec("translate_sys_error_0_n", select('#', uv.translate_sys_error(0)))
local tse0_a, tse0_b = uv.translate_sys_error(0)
rec("translate_sys_error_0_vals", tse0_a, tse0_b)
rec("translate_sys_error_2", uv.translate_sys_error(2))

-- #33: uv_ip6_addr Unix zone-id parity (if_nametoindex only -> scope_id=0 -> EADDRNOTAVAIL, no EINVAL throw)
for _, pair in ipairs({
  {"ip6_zone_num", "fe80::1%1"},
  {"ip6_zone_unknown", "fe80::1%no_such_iface_xyz"},
  {"ip6_zone_empty", "fe80::1%"},
}) do
  local u = uv.new_udp()
  local ok_b, r1, r2, r3 = pcall(u.bind, u, pair[2], 0)
  rec(pair[1], ok_b, r1, r3)
  u:close()
end

-- #34: uv.os_homedir / uv.os_tmpdir empty env & single trailing slash strip
local orig_home = uv.os_getenv("HOME")
local orig_tmp = uv.os_getenv("TMPDIR")
uv.os_setenv("HOME", "")
rec("homedir_empty", uv.os_homedir())
uv.os_setenv("TMPDIR", "")
rec("tmpdir_empty", uv.os_tmpdir())
uv.os_setenv("TMPDIR", "///")
rec("tmpdir_slashes", uv.os_tmpdir())
uv.os_setenv("TMPDIR", "/tmp/foo///")
rec("tmpdir_trailing", uv.os_tmpdir())
if orig_home then uv.os_setenv("HOME", orig_home) else uv.os_unsetenv("HOME") end
if orig_tmp then uv.os_setenv("TMPDIR", orig_tmp) else uv.os_unsetenv("TMPDIR") end

-- #35: uv.wtf8_length_as_utf16 / wtf8_to_utf16 embedded NUL truncation & invalid len=-2
rec("wtf8_len_nul", uv.wtf8_length_as_utf16("a\0b\0c"))
rec("wtf8_u16_nul", #(uv.wtf8_to_utf16("a\0b\0c")))
rec("wtf8_len_only_nul", uv.wtf8_length_as_utf16("\0"))
rec("wtf8_u16_only_nul", #(uv.wtf8_to_utf16("\0")))
rec("wtf8_len_invalid", uv.wtf8_length_as_utf16("\255"))

-- #36: uv.get_process_title / set_process_title return ENOBUFS when uv_setup_args not called
rec("get_pt", uv.get_process_title())
rec("set_pt", uv.set_process_title("test_title"))

-- #37: uv.os_getenv(var, 0) -> EINVAL, uv.os_getenv(var, -1) -> alloc error
uv.os_setenv("REOVIM_PARITY_SIZE_ENV", "hello")
rec("getenv_size0_present", uv.os_getenv("REOVIM_PARITY_SIZE_ENV", 0))
rec("getenv_size0_missing", uv.os_getenv("REOVIM_PARITY_NO_SUCH_XYZ", 0))
local ok_neg, err_neg = pcall(uv.os_getenv, "REOVIM_PARITY_SIZE_ENV", -1)
rec("getenv_size_neg", ok_neg, type(err_neg))
uv.os_unsetenv("REOVIM_PARITY_SIZE_ENV")

-- The queries that give Rust values now: a name, numbers and descriptors, or the error triple
rec("if_index_none", uv.if_indextoname(0))
rec("if_index_loopback", (uv.if_indextoname(1):gsub("%d", "")))
rec("if_iid_none", uv.if_indextoiid(0))
rec("loadavg", type(uv.loadavg()), select('#', uv.loadavg()))
rec("rusage", uv.getrusage().maxrss > 0, type(uv.getrusage().utime.usec), type(uv.getrusage_thread().stime.sec))
rec("priority_no_process", uv.os_getpriority(2147483647))
rec("thread_setname_nul", uv.thread_setname and uv.thread_setname("a\0b"))
local socks = uv.socketpair(nil, nil, { nonblock = true })
rec("socketpair", #socks, uv.guess_handle(socks[1]), uv.guess_handle(socks[2]))
rec("socketpair_bad", uv.socketpair("stream", 9999))
rec("uid", uv.os_get_passwd().uid == uv.getuid(), uv.os_get_passwd().gid == uv.getgid())
rec("error_unknown", uv.translate_sys_error(9999))
rec("libcall_no_library", select(2, pcall(vim.fn.libcall, "/nonexistent/reovim.so", "f", 1)):match("^Vim:dlerror = ."))
rec("exepath", vim.v.progpath == uv.fs_realpath(vim.v.progpath))

io.stderr:write("\n" .. table.concat(out, "\n") .. "\n")
"""


def run_case(binary):
    res = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "+lua " + LUA_SCRIPT, "+qa!"],
        env=editor_env(binary), capture_output=True,
        text=True,
        timeout=15,
    )
    assert res.returncode == 0, f"{binary} exited {res.returncode}: {res.stderr}"
    return dict(line.split("=", 1) for line in res.stderr.strip().splitlines() if "=" in line)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default="build/reovim/bin/nvim")
    args = ap.parse_args()

    got = run_case(args.bin)
    expected = {
        "getenv_ok": "abcdefghij",
        "getenv_size_int": "abcdefghij",
        "getenv_size_nil": "abcdefghij",
        "getenv_size_bad": "false|string",
        "getenv_size_bool": "false|string",
        "getenv_missing": "nil|ENOENT: no such file or directory|ENOENT",
        "setenv_empty": "nil|EINVAL: invalid argument|EINVAL",
        "unsetenv_empty": "nil|EINVAL: invalid argument|EINVAL",
        "getpriority_0arg": "false|string",
        "getpriority_nil": "false|string",
        "getpriority_0": "true|number",
        "setpriority_1arg": "false|string",
        "setpriority_nil2": "false|string",
        "setpriority_2arg": "true|true",
        "setpriority_low_oob": "nil|EINVAL: invalid argument|EINVAL",
        "setpriority_high_oob": "nil|EINVAL: invalid argument|EINVAL",
        "setpriority_huge_oob": "nil|EINVAL: invalid argument|EINVAL",
        "tcp_keepalive_true_0": "false|string",
        "tcp_keepalive_true_nil": "false|string",
        "tcp_keepalive_true_10": "true|0",
        "tcp_keepalive_false_0": "true|0",
        "chdir_missing": "nil|ENOENT: no such file or directory|ENOENT",
        "translate_sys_error_0_n": "0",
        "translate_sys_error_0_vals": "nil|nil",
        "translate_sys_error_2": "ENOENT: no such file or directory|ENOENT",
        "ip6_zone_num": "true|nil|EADDRNOTAVAIL",
        "ip6_zone_unknown": "true|nil|EADDRNOTAVAIL",
        "ip6_zone_empty": "true|nil|EADDRNOTAVAIL",
        "homedir_empty": "",
        "tmpdir_empty": "",
        "tmpdir_slashes": "//",
        "tmpdir_trailing": "/tmp/foo//",
        "wtf8_len_nul": "1",
        "wtf8_u16_nul": "2",
        "wtf8_len_only_nul": "0",
        "wtf8_u16_only_nul": "0",
        "wtf8_len_invalid": "-2",
        "get_pt": "nil|ENOBUFS: no buffer space available|ENOBUFS",
        "set_pt": "nil|ENOBUFS: no buffer space available|ENOBUFS",
        "if_index_none": "nil|ENXIO: no such device or address|ENXIO",
        "if_index_loopback": "lo",
        "if_iid_none": "nil|ENXIO: no such device or address|ENXIO",
        "loadavg": "number|3",
        "rusage": "true|number|number",
        "priority_no_process": "nil|ESRCH: no such process|ESRCH",
        "thread_setname_nul": "0",
        "socketpair": "2|pipe|pipe",
        "socketpair_bad": "nil|EPROTONOSUPPORT: protocol not supported|EPROTONOSUPPORT",
        "uid": "true|true",
        "error_unknown": "Unknown system error -9999: Unknown system error -9999|Unknown system error -9999",
        "libcall_no_library": "Vim:dlerror = \"",
        "exepath": "true",
        "getenv_size0_present": "nil|EINVAL: invalid argument|EINVAL",
        "getenv_size0_missing": "nil|EINVAL: invalid argument|EINVAL",
        "getenv_size_neg": "false|string",
        "new_work_c_function": "false|Error: unable to dump given function",
        "new_thread_c_function": "false|Error: unable to dump given function",
        "light_kind": "userdata",
        "light_new_async": "false|bad argument #1 to '?' (function expected, got userdata)",
        "light_write": "false|bad argument #2 to '?' (data must be string or table of strings, got userdata)",
        "light_write_table": "false|bad argument #2 to '?' (expected table of strings, found userdata in the table)",
        "light_new_thread": "false|Error: thread arg not support type 'userdata' at 1",
        "light_queue": "false|Error: thread arg not support type 'userdata' at 1",
    }
    if sys.platform == "linux":
        # The system refuses such an address without an interface with another error.
        expected |= dict.fromkeys(("ip6_zone_num", "ip6_zone_unknown", "ip6_zone_empty"), "true|nil|EINVAL")
    failures = []
    for k, exp in expected.items():
        if got.get(k) != exp:
            failures.append(f"{k}: got {got.get(k)!r}, expected {exp!r}")

    oracle = find_oracle()
    if oracle:
        ref = run_case(oracle)
        for k in expected:
            if got.get(k) != ref.get(k):
                failures.append(f"oracle mismatch {k}: got {got.get(k)!r}, ref {ref.get(k)!r}")

    if failures:
        for f in failures:
            print("FAIL:", f, file=sys.stderr)
        sys.exit(1)
    print(f"luv_misc_arg_validation_parity: OK ({len(expected)} cases)")


if __name__ == "__main__":
    main()
