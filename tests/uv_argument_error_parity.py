"""vim.uv refuses a bad argument with the text nvim 0.12.6 has, and takes what nvim takes.

Every function gets a call that works and then the same call with each argument replaced by values
of other types, by names that do not exist and by nothing. Eleven of the texts were different (#270).

Usage: uv_argument_error_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
local uv, out = vim.uv, {}
local handles = {}
local function handle(make)
  return function()
    local h = make()
    if type(h) == 'userdata' then handles[#handles + 1] = h end
    return h
  end
end
local tcp, udp = handle(function() return uv.new_tcp() end), handle(function() return uv.new_udp() end)
local pipe, timer = handle(function() return uv.new_pipe() end), handle(function() return uv.new_timer() end)
local signal, async = handle(function() return uv.new_signal() end), handle(function() return uv.new_async(function() end) end)
local idle, check = handle(function() return uv.new_idle() end), handle(function() return uv.new_check() end)
local prepare, event = handle(function() return uv.new_prepare() end), handle(function() return uv.new_fs_event() end)
local fs_poll = handle(function() return uv.new_fs_poll() end)
local function cb() end
local function lazy(f) return { lazy = f } end
local T, U, P, M, S, A = lazy(tcp), lazy(udp), lazy(pipe), lazy(timer), lazy(signal), lazy(async)
local I, C, R, E, F = lazy(idle), lazy(check), lazy(prepare), lazy(event), lazy(fs_poll)
local FILE = lazy(function() return assert(uv.fs_open('file', 'r+', 420)) end)
local DIR = lazy(function() return assert(uv.fs_opendir('.')) end)
local SEM = lazy(function() return assert(uv.new_sem(1)) end)
local WORK = lazy(function() return uv.new_work(function() end, cb) end)
-- Not here: what ends or stops the editor, signals a process or changes it (kill, setuid, stop, ...).
local calls = {
  { 'new_tcp', 'inet' }, { 'new_udp', 'inet' }, { 'new_udp', { family = 'inet', mmsgs = 1 } }, { 'new_pipe', false },
  { 'tcp_open', T, 12345 }, { 'tcp_nodelay', T, true }, { 'tcp_keepalive', T, true, 3 }, { 'tcp_simultaneous_accepts', T, true },
  { 'tcp_bind', T, '127.0.0.1', 0, { ipv6only = false } }, { 'tcp_getpeername', T }, { 'tcp_getsockname', T },
  { 'tcp_connect', T, '127.0.0.1', 1, cb }, { 'tcp_close_reset', T, cb }, { 'socketpair', 'stream', 'tcp', {}, {} },
  { 'udp_get_send_queue_size', U }, { 'udp_get_send_queue_count', U }, { 'udp_open', U, 12345, {} },
  { 'udp_bind', U, '127.0.0.1', 0, { reuseaddr = false } }, { 'udp_getsockname', U }, { 'udp_getpeername', U },
  { 'udp_set_membership', U, '224.0.0.1', '127.0.0.1', 'leave' }, { 'udp_set_source_membership', U, '224.0.0.1', '127.0.0.1', '127.0.0.1', 'leave' },
  { 'udp_set_multicast_loop', U, true }, { 'udp_set_multicast_ttl', U, 1 }, { 'udp_set_multicast_interface', U, '127.0.0.1' },
  { 'udp_set_broadcast', U, true }, { 'udp_set_ttl', U, 5 }, { 'udp_send', U, 'x', '127.0.0.1', 9, cb }, { 'udp_try_send', U, 'x', '127.0.0.1', 9 },
  { 'udp_try_send2', U, { { data = 'x', addr = { ip = '127.0.0.1', port = 9 } } }, 0 }, { 'udp_recv_start', U, cb }, { 'udp_recv_stop', U },
  { 'udp_connect', U, '127.0.0.1', 9 },
  { 'pipe_open', P, 12345 }, { 'pipe_bind', P, 'sock' }, { 'pipe_bind2', P, 'sock2', {} }, { 'pipe_connect', P, 'none', cb },
  { 'pipe_connect2', P, 'none', 0, cb }, { 'pipe_getsockname', P }, { 'pipe_getpeername', P }, { 'pipe_pending_instances', P, 1 },
  { 'pipe_pending_count', P }, { 'pipe_pending_type', P }, { 'pipe_chmod', P, 'r' }, { 'pipe', {}, {} },
  { 'listen', T, 1, cb }, { 'accept', T, T }, { 'shutdown', T, cb }, { 'read_start', T, cb }, { 'read_stop', T }, { 'write', P, 'x', cb },
  { 'write2', P, 'x', P, cb }, { 'try_write', P, 'x' }, { 'try_write2', P, 'x', P }, { 'is_readable', T }, { 'is_writable', T },
  { 'stream_set_blocking', T, false }, { 'stream_get_write_queue_size', T },
  { 'is_active', M }, { 'is_closing', M }, { 'close', M, cb }, { 'ref', M }, { 'unref', M }, { 'has_ref', M }, { 'handle_get_type', M },
  { 'send_buffer_size', T, 0 }, { 'recv_buffer_size', T, 0 }, { 'fileno', T },
  { 'timer_start', M, 9999, 0, cb }, { 'timer_stop', M }, { 'timer_again', M }, { 'timer_set_repeat', M, 5 }, { 'timer_get_repeat', M },
  { 'timer_get_due_in', M }, { 'signal_start', S, 'sigusr2', cb }, { 'signal_start_oneshot', S, 'sigusr2', cb }, { 'signal_stop', S },
  { 'new_async', cb }, { 'async_send', A, 1, 'x' }, { 'idle_start', I, cb }, { 'idle_stop', I }, { 'check_start', C, cb }, { 'check_stop', C },
  { 'prepare_start', R, cb }, { 'prepare_stop', R }, { 'fs_event_start', E, '.', {}, cb }, { 'fs_event_stop', E }, { 'fs_event_getpath', E },
  { 'fs_poll_start', F, 'file', 9999, cb }, { 'fs_poll_stop', F }, { 'fs_poll_getpath', F }, { 'new_poll', 12345 }, { 'new_socket_poll', 12345 },
  { 'poll_start', T, 'r', cb }, { 'poll_stop', T }, { 'new_tty', 12345, false }, { 'tty_set_mode', T, 'normal' }, { 'tty_get_winsize', T },
  { 'tty_set_vterm_state', 'supported' }, { 'guess_handle', 12345 },
  { 'spawn', '/none/x', { args = { 'a' }, stdio = { 0 }, env = { 'A=1' }, cwd = '.', verbatim = false, detached = false, hide = false }, cb },
  { 'process_get_pid', T },
  { 'getaddrinfo', '127.0.0.1', '80', { family = 'inet', socktype = 'stream', protocol = 'tcp', numerichost = true } },
  { 'getnameinfo', { ip = '127.0.0.1', port = 80, family = 'inet' } },
  { 'fs_open', 'file', 'r', 420 }, { 'fs_open', 'file', 0, 420 }, { 'fs_read', FILE, 2, 0 }, { 'fs_write', FILE, 'ab', 0 }, { 'fs_unlink', 'none' },
  { 'fs_mkdir', '/none/d', 448 }, { 'fs_mkdtemp', '/none/dXXXXXX' }, { 'fs_mkstemp', '/none/dXXXXXX' }, { 'fs_rmdir', 'none' },
  { 'fs_scandir', '.' }, { 'fs_scandir_next', 1 }, { 'fs_stat', 'file' }, { 'fs_lstat', 'file' }, { 'fs_fstat', 12345 },
  { 'fs_rename', 'none', 'none2' }, { 'fs_fsync', 12345 }, { 'fs_fdatasync', 12345 }, { 'fs_ftruncate', 12345, 1 }, { 'fs_sendfile', 12345, 12346, 0, 1 },
  { 'fs_access', 'file', 'r' }, { 'fs_access', 'file', 4 }, { 'fs_chmod', 'none', 420 }, { 'fs_fchmod', 12345, 420 },
  { 'fs_utime', 'file', 1, 2 }, { 'fs_utime', 'file', 'now', 'omit' }, { 'fs_futime', FILE, 1, 2 }, { 'fs_lutime', 'file', 1, 2 },
  { 'fs_link', 'none', 'none2' }, { 'fs_symlink', '/none/a', '/none/b', { dir = true } }, { 'fs_symlink', '/none/a', '/none/b', 1 },
  { 'fs_readlink', 'file' }, { 'fs_realpath', 'file' }, { 'fs_chown', 'none', 1, 1 }, { 'fs_fchown', 12345, 1, 1 }, { 'fs_lchown', 'none', 1, 1 },
  { 'fs_copyfile', 'none', 'none2', { excl = true } }, { 'fs_copyfile', 'none', 'none2', 1 }, { 'fs_opendir', '.', nil, 3 }, { 'fs_readdir', DIR },
  { 'fs_closedir', DIR }, { 'fs_statfs', 'none' },
  { 'os_getenv', 'NOT_SET', 100 }, { 'os_unsetenv', 'NOT_SET' }, { 'if_indextoname', 99999 }, { 'if_indextoiid', 99999 },
  { 'ip4_addr', '1.2.3.4', 5 }, { 'ip6_addr', '::1', 5 }, { 'ip_name', 1 }, 
  { 'clock_gettime', 'monotonic' }, { 'random', 0, 0 }, { 'random', 0, {} }, { 'utf16_length_as_wtf8', 'ab' }, { 'utf16_to_wtf8', 'ab' },
  { 'wtf8_length_as_utf16', 'ab' }, { 'wtf8_to_utf16', 'ab' }, { 'strerror', 'ENOENT' }, { 'err_name', -2 }, { 'translate_sys_error', 2 },
  { 'new_sem', 1 }, { 'sem_post', SEM }, { 'sem_trywait', SEM }, { 'new_work', function() end, cb }, { 'queue_work', WORK, 1 },
  { 'cancel', 1 }, { 'req_get_type', 1 }, { 'loop_configure', 'none' }, { 'os_getpriority', 0 }, { 'chdir', '/none/x' },
  { 'set_process_title', false }, { 'thread_setname', 'x' }, { 'thread_equal', 1, 2 }, { 'thread_join', 1 }, { 'thread_getaffinity', 1 }, { 'thread_getpriority', 1 },
}
local bad = { 'x', 'in\0et', '', '12345', -1, 1.5, 300, true, false, {}, { 1 }, { 'x' }, { [1] = { 1 } }, { x = 1 }, cb }
local fields = {
  new_udp = { 'family', 'mmsgs' }, spawn = { 'args', 'stdio', 'env', 'cwd', 'uid', 'gid', 'verbatim' },
  getaddrinfo = { 'family', 'socktype', 'protocol', 'flags', 'numerichost' }, getnameinfo = { 'ip', 'port', 'family' },
  tcp_bind = { 'ipv6only' }, udp_bind = { 'reuseaddr' }, fs_symlink = { 'dir', 'junction' }, fs_copyfile = { 'excl', 'ficlone' },
  fs_event_start = { 'recursive', 'watch_entry' }, socketpair = { 'nonblock' }, pipe = { 'nonblock' }, pipe_bind2 = { 'no_truncate' },
}
local shown = { ['nil'] = true, boolean = true, string = true, number = true }
local function show(v)
  if type(v) == 'function' or type(v) == 'userdata' then return type(v) end
  return (vim.inspect(v, { newline = '', indent = '' }):gsub('<function %d+>', 'function'))
end
local unstable = { fs_open = true, fs_stat = true, fs_lstat = true, os_getpriority = true, clock_gettime = true, fs_statfs = true }
local fails = 0
local function call(name, args, n, what)
  local f = uv[name]
  if not f then out[#out + 1] = name .. ': no such function' return end
  local real = {}
  for i = 1, n do
    local v = args[i]
    if type(v) == 'table' and v.lazy then v = v.lazy() end
    real[i] = v
  end
  local r = { pcall(f, unpack(real, 1, n)) }
  local text = {}
  for i = 1, 4 do
    local v = r[i]
    if type(v) == 'userdata' and type(v.close) == 'function' and name:match('^new_') and name ~= 'new_work' then handles[#handles + 1] = v end
    if type(v) == 'table' and r[1] then v = 'table' end
    if type(v) == 'number' and unstable[name] and i == 2 then v = 'number' end
    if name == 'fs_mkdtemp' or name == 'fs_mkstemp' then v = tostring(v):gsub('d%w%w%w%w%w%w', 'dNAME') end
    if name == 'fs_realpath' then v = tostring(v):gsub('^.*/', '') end
    if type(v) == 'string' and name == 'random' and r[1] then v = #v .. ' bytes' end
    text[i] = shown[type(v)] and tostring(v):gsub('0x%x+', 'PTR') or type(v)
  end
  if name == 'fs_open' and type(r[2]) == 'number' then uv.fs_close(r[2]) end
  if name == 'socketpair' or name == 'pipe' then
    if type(r[2]) == 'table' then for _, fd in pairs(r[2]) do uv.fs_close(fd) end end
  end
  out[#out + 1] = name .. ' ' .. what .. ': ' .. table.concat(text, ' ')
  while #handles > 0 do
    local h = table.remove(handles)
    pcall(function() if not h:is_closing() then h:close() end end)
  end
end
for _, spec in ipairs(calls) do
  local name, n = spec[1], 0
  for i in pairs(spec) do n = math.max(n, i - 1) end
  local args = {}
  for i = 1, n do args[i] = spec[i + 1] end
  call(name, args, n, 'as it should be')
  for count = 0, n - 1 do call(name, args, count, 'with ' .. count .. ' arguments') end
  -- From argument #i on all are bad: which one is named?
  for i = 1, n do
    for _, v in ipairs({ {}, true, 'x\0y' }) do
      local all = {}
      for k = 1, n do all[k] = k < i and args[k] or v end
      call(name, all, n, 'from #' .. i .. ' on ' .. show(v))
    end
  end
  for i = 1, n do
    local old = args[i]
    for k = 0, #bad do
      args[i] = bad[k]
      call(name, args, n, '#' .. i .. ' ' .. show(bad[k]))
    end
    args[i] = old
    if type(old) == 'table' and not old.lazy and fields[name] then
      for _, field in ipairs(fields[name]) do
        for k = 1, #bad do
          args[i] = vim.tbl_extend('force', old, { [field] = bad[k] })
          call(name, args, n, '#' .. i .. ' ' .. field .. ' = ' .. show(bad[k]))
        end
      end
      args[i] = old
    end
  end
end
vim.fn.writefile(vim.tbl_map(function(l) return (l:gsub('\n', '\\n'):gsub('%z', '\\0')) end, out), vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.lua"
    probe.write_text(PROBE, encoding="utf-8")
    work = tmp / tag
    work.mkdir()
    (work / "file").write_text("text", encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", probe],
        cwd=work, env=editor_env(binary, work, PARITY_OUT=str(out)), stdin=subprocess.DEVNULL,
        capture_output=True, timeout=120, check=False,
    )
    assert out.is_file(), f"{tag} ended before the last call"
    return out.read_text(encoding="utf-8", errors="replace").splitlines()


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as tmp:
        want = run(ORACLE, Path(tmp), "nvim")
        have = run(binary, Path(tmp), "rvim")
    assert len(want) == len(have), f"{len(want)} calls in nvim, {len(have)} in rvim"
    wrong = [(w, h) for w, h in zip(want, have) if w != h]
    for w, h in wrong[:40]:
        print(f"nvim: {w}\nrvim: {h}")
    assert not wrong, f"{len(wrong)} of {len(want)} calls differ"
    print(f"uv_argument_error_parity: {len(want)} calls equal")


if __name__ == "__main__":
    main()
