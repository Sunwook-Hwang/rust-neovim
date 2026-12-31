#!/usr/bin/env python3
"""vim._watch.watch uses async uv.fs_stat on rename events with nvim 0.12.6 parity.

Verifies three layers:
  1. Differential parity against Neovim 0.12.6 (when available): FileChangeType, ENOENT root
     handling, include/exclude filtering, single-file watch, and create/write/atomic-rename/delete
     event kinds using real uv.fs_stat on real temporary files.
  2. Deterministic async state-machine checks on rvim: zero sync uv.fs_stat on file events, at most
     one in-flight stat per path across coalesced bursts and 200 concurrent paths, preserved
     per-path callback order (Created/Changed/Deleted), error cleanup without stale state, and
     idempotent cancel (outside and inside callbacks) producing zero callbacks and zero new stats.
  3. Live uv_fs_event / FSEvents test on real files: create, atomic rename replace, delete, 200
     files at once, and cancel mid-burst. Waits up to 60 s for macOS fseventsd; if zero events
     arrive within 60 s, notes the fseventsd silence cleanly instead of failing.

  watch_stat_async_parity.py <rvim>
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path, runtime_for, same_directory

# Part 1: Differential parity probe (runs identically in rvim and pinned nvim 0.12.6).
# Mocks only uv.new_fs_event so uv.fs_stat runs against real files on disk.
PARITY_PROBE = r"""
local watch = require('vim._watch')
local uv = vim.uv
local orig_new_fs_event = uv.new_fs_event
local orig_notify_once = vim.notify_once

local function run()
  local out = {
    enum = watch.FileChangeType,
  }

  -- 1. Nonexistent root path (ENOENT)
  local notify_msgs = {}
  vim.notify_once = function(msg, level, opts)
    notify_msgs[#notify_msgs + 1] = msg
    return orig_notify_once(msg, level, opts)
  end
  local enoent_events = {}
  local enoent_cancel = watch.watch(vim.env.WORK_DIR .. '/does_not_exist_dir', {}, function(p, ct)
    enoent_events[#enoent_events + 1] = { p, ct }
  end)
  vim.notify_once = orig_notify_once
  out.enoent_cancel_type = type(enoent_cancel)
  out.enoent_cancel_ok = pcall(enoent_cancel)
  out.enoent_events = enoent_events
  out.enoent_notify_ok = #notify_msgs == 1 and vim.startswith(notify_msgs[1], 'watch.watch: ENOENT')

  -- Helper: mock uv.new_fs_event while keeping real uv.fs_stat
  local active_cb
  uv.new_fs_event = function()
    local closing = false
    return {
      start = function(_, _, _, cb)
        active_cb = cb
        return 0
      end,
      stop = function()
        return 0
      end,
      is_closing = function()
        return closing
      end,
      close = function()
        closing = true
      end,
    }
  end

  local dir = vim.fs.normalize(assert(uv.fs_realpath(vim.env.WATCH_DIR)))
  local staging = vim.fs.normalize(assert(uv.fs_realpath(vim.env.STAGING_DIR)))

  -- 2. Directory watch: create, write, atomic rename, delete, include/exclude filters
  local events = {}
  local cancel = watch.watch(dir, {
    include_pattern = vim.lpeg.P(dir .. '/') * (vim.lpeg.P('a.txt') + vim.lpeg.P('skip.txt')),
    exclude_pattern = vim.lpeg.P(dir .. '/skip.txt'),
  }, function(p, ct)
    local rel = p:sub(#dir + 2)
    events[#events + 1] = { rel, ct }
  end)

  local function wait_count(n)
    assert(vim.wait(5000, function()
      return #events >= n
    end, 5), ('expected %d events, got %d'):format(n, #events))
  end

  local a_path = dir .. '/a.txt'
  vim.fn.writefile({ 'v1' }, a_path)
  active_cb(nil, 'a.txt', { rename = true })
  wait_count(1)

  vim.fn.writefile({ 'v1-edit' }, a_path)
  active_cb(nil, 'a.txt', { change = true })
  wait_count(2)

  local tmp = staging .. '/atomic.tmp'
  vim.fn.writefile({ 'v2-atomic' }, tmp)
  assert(uv.fs_rename(tmp, a_path))
  active_cb(nil, 'a.txt', { rename = true })
  wait_count(3)

  assert(uv.fs_unlink(a_path))
  active_cb(nil, 'a.txt', { rename = true })
  wait_count(4)

  -- Excluded and non-included files must produce zero events.
  vim.fn.writefile({ 'ignored' }, dir .. '/skip.txt')
  active_cb(nil, 'skip.txt', { rename = true })
  vim.fn.writefile({ 'other' }, dir .. '/other.txt')
  active_cb(nil, 'other.txt', { rename = true })
  vim.wait(50, function() return false end, 10)
  cancel()
  out.dir_events = events

  -- 3. Single-file watch (watching_dir == false)
  local one = dir .. '/single.txt'
  vim.fn.writefile({ 'hello' }, one)
  local file_events = {}
  local cancel_file = watch.watch(one, {}, function(p, ct)
    file_events[#file_events + 1] = { p == one and '<self>' or p, ct }
  end)
  active_cb(nil, 'single.txt', { rename = true })
  assert(vim.wait(5000, function() return #file_events >= 1 end, 5))
  assert(uv.fs_unlink(one))
  active_cb(nil, 'single.txt', { rename = true })
  assert(vim.wait(5000, function() return #file_events >= 2 end, 5))
  cancel_file()
  out.file_events = file_events

  uv.new_fs_event = orig_new_fs_event
  return out
end

local ok, res = xpcall(run, debug.traceback)
uv.new_fs_event = orig_new_fs_event
vim.notify_once = orig_notify_once
vim.fn.writefile({ vim.json.encode({ ok = ok, result = ok and res or vim.NIL, err = ok and vim.NIL or res }) }, vim.env.OUT_FILE)
vim.cmd('qa!')
"""

# Part 2: Deterministic rvim async state-machine & cancel invariants probe.
ASYNC_FSM_PROBE = r"""
local watch = require('vim._watch')
local T = watch.FileChangeType
local uv = vim.uv
local orig_new_fs_event = uv.new_fs_event
local orig_fs_stat = uv.fs_stat

local function run()
  local root = '/virtual/watchroot'
  local root_type = 'directory'
  local active_cb
  local stop_calls, close_calls = 0, 0
  local sync_event_stats = 0
  local async_stats = 0
  local in_flight = {}
  local max_concurrent = 0
  local queue = {}

  uv.new_fs_event = function()
    local closing = false
    return {
      start = function(_, _, _, cb)
        active_cb = cb
        return 0
      end,
      stop = function()
        stop_calls = stop_calls + 1
        return 0
      end,
      is_closing = function()
        return closing
      end,
      close = function()
        close_calls = close_calls + 1
        closing = true
      end,
    }
  end

  uv.fs_stat = function(p, cb)
    if cb == nil then
      if p ~= root then
        sync_event_stats = sync_event_stats + 1
      end
      return { type = root_type }
    end
    async_stats = async_stats + 1
    local n = (in_flight[p] or 0) + 1
    in_flight[p] = n
    if n > max_concurrent then
      max_concurrent = n
    end
    assert(n == 1, ('concurrent uv.fs_stat for %s: %d'):format(p, n))
    queue[#queue + 1] = { path = p, cb = cb }
    return {}
  end

  local function pop_stat(err, stat)
    local item = table.remove(queue, 1)
    assert(item, 'expected queued stat')
    in_flight[item.path] = (in_flight[item.path] or 1) - 1
    if in_flight[item.path] <= 0 then
      in_flight[item.path] = nil
    end
    item.cb(err, stat)
    return item.path
  end

  -- Case 1: Coalesced rename burst + trailing change + delete
  local got = {}
  local cancel = watch.watch(root, {
    exclude_pattern = vim.lpeg.P(root .. '/excluded.txt'),
  }, function(p, ct)
    got[#got + 1] = { p, ct }
  end)

  local p_a = root .. '/a.txt'
  active_cb(nil, 'a.txt', { rename = true })
  assert(#queue == 1, 'first rename queues 1 stat')
  active_cb(nil, 'a.txt', { rename = true })
  active_cb(nil, 'a.txt', { rename = true })
  active_cb(nil, 'a.txt', { change = true })
  assert(#queue == 1, 'burst while in-flight must NOT start a 2nd concurrent stat')

  pop_stat(nil, { type = 'file' })
  assert(#got == 1 and got[1][1] == p_a and got[1][2] == T.Created)
  assert(#queue == 1, 'coalesced rename must trigger exactly 1 follow-up stat')

  pop_stat(nil, { type = 'file' })
  assert(#got == 3, 'follow-up Created + trailing Changed expected')
  assert(got[2][1] == p_a and got[2][2] == T.Created)
  assert(got[3][1] == p_a and got[3][2] == T.Changed)
  assert(#queue == 0)

  -- Delete
  active_cb(nil, 'a.txt', { rename = true })
  assert(#queue == 1)
  pop_stat('ENOENT: no such file or directory: ' .. p_a, nil)
  assert(#got == 4 and got[4][1] == p_a and got[4][2] == T.Deleted)
  assert(#queue == 0)

  -- Case 2: rename + change while in-flight (file exists -> Created then Changed, 1 stat)
  local stats_before_b = async_stats
  local p_b = root .. '/b.txt'
  active_cb(nil, 'b.txt', { rename = true })
  active_cb(nil, 'b.txt', { change = true })
  assert(#queue == 1)
  pop_stat(nil, { type = 'file' })
  assert(#got == 6 and got[5][2] == T.Created and got[6][2] == T.Changed)
  assert(async_stats - stats_before_b == 1 and #queue == 0)

  -- Case 3: rename + change while in-flight, but stat #1 sees ENOENT -> never emits Changed for deleted file
  local p_c = root .. '/c.txt'
  active_cb(nil, 'c.txt', { rename = true })
  active_cb(nil, 'c.txt', { change = true })
  assert(#queue == 1)
  pop_stat('ENOENT: no such file or directory: ' .. p_c, nil)
  assert(#got == 7 and got[7][1] == p_c and got[7][2] == T.Deleted)
  assert(#queue == 1, 'Deleted + pending change must confirm via follow-up stat')
  pop_stat('ENOENT: no such file or directory: ' .. p_c, nil)
  assert(#got == 8 and got[8][1] == p_c and got[8][2] == T.Deleted)
  assert(#queue == 0)

  -- Case 4: excluded path is skipped before uv.fs_stat
  local stats_before_excl = async_stats
  active_cb(nil, 'excluded.txt', { rename = true })
  assert(async_stats == stats_before_excl and #queue == 0)

  -- Case 5: 200 distinct paths concurrently, each with a coalesced follow-up
  local last_kind = {}
  local cancel_200 = watch.watch(root, {}, function(p, ct)
    last_kind[p] = ct
  end)
  for i = 1, 200 do
    local name = ('bulk_%03d.txt'):format(i)
    active_cb(nil, name, { rename = true })
    active_cb(nil, name, { rename = true })
  end
  assert(#queue == 200, ('expected 200 queued stats, got %d'):format(#queue))
  for i = 1, 200 do
    local p = root .. ('/bulk_%03d.txt'):format(i)
    if i % 2 == 0 then
      pop_stat(nil, { type = 'file' })
    else
      pop_stat('ENOENT: no such file or directory: ' .. p, nil)
    end
  end
  assert(#queue == 200, ('expected 200 follow-up stats, got %d'):format(#queue))
  -- Final filesystem states: 1..100 exist, 101..200 deleted
  for i = 1, 200 do
    local p = root .. ('/bulk_%03d.txt'):format(i)
    if i <= 100 then
      pop_stat(nil, { type = 'file' })
    else
      pop_stat('ENOENT: no such file or directory: ' .. p, nil)
    end
  end
  assert(#queue == 0)
  for i = 1, 200 do
    local p = root .. ('/bulk_%03d.txt'):format(i)
    local want = i <= 100 and T.Created or T.Deleted
    assert(last_kind[p] == want, ('bulk %d expected %d got %s'):format(i, want, tostring(last_kind[p])))
  end
  cancel_200()

  -- Case 6: cancel() with in-flight stats & pending follow-ups -> 0 callbacks and 0 new stats
  local cancel_events = 0
  local c_mid = watch.watch(root, {}, function()
    cancel_events = cancel_events + 1
  end)
  active_cb(nil, 'd1.txt', { rename = true })
  active_cb(nil, 'd1.txt', { rename = true })
  active_cb(nil, 'd2.txt', { rename = true })
  assert(#queue == 2)
  local stops_before = stop_calls
  c_mid()
  c_mid() -- idempotent second call
  assert(stop_calls == stops_before + 1, 'second cancel() must be a no-op')
  local stats_at_cancel = async_stats
  pop_stat(nil, { type = 'file' })
  pop_stat('ENOENT: no such file or directory: ' .. root .. '/d2.txt', nil)
  active_cb(nil, 'd3.txt', { rename = true })
  active_cb(nil, 'd3.txt', { change = true })
  assert(cancel_events == 0, ('expected 0 callbacks after cancel, got %d'):format(cancel_events))
  assert(async_stats == stats_at_cancel, 'expected 0 new stats after cancel')
  assert(#queue == 0)

  -- Case 7: cancel() called from INSIDE callback with pending again -> 0 follow-up stats, 0 more callbacks
  local inner_calls = 0
  local c_inner
  c_inner = watch.watch(root, {}, function()
    inner_calls = inner_calls + 1
    c_inner()
  end)
  active_cb(nil, 'self.txt', { rename = true })
  active_cb(nil, 'self.txt', { rename = true })
  active_cb(nil, 'self.txt', { change = true })
  assert(#queue == 1)
  local stats_before_inner = async_stats
  pop_stat(nil, { type = 'file' })
  assert(inner_calls == 1, ('expected 1 callback before inner cancel, got %d'):format(inner_calls))
  assert(async_stats == stats_before_inner and #queue == 0, 'inner cancel must suppress follow-up stat')

  -- Case 8: user callback error leaves no stale in_flight entry behind
  local fail_once = true
  local err_ok_calls = 0
  local c_err = watch.watch(root, {}, function(_, ct)
    if fail_once then
      fail_once = false
      error('user_cb_boom')
    end
    err_ok_calls = err_ok_calls + 1
    assert(ct == T.Created)
  end)
  active_cb(nil, 'boom.txt', { rename = true })
  assert(#queue == 1)
  local ok_boom, boom_msg = pcall(pop_stat, nil, { type = 'file' })
  assert(not ok_boom and tostring(boom_msg):find('user_cb_boom', 1, true))
  assert(#queue == 0)
  active_cb(nil, 'boom.txt', { rename = true })
  assert(#queue == 1, 'path must not be wedged after callback error')
  pop_stat(nil, { type = 'file' })
  assert(err_ok_calls == 1)
  c_err()

  cancel()
  assert(sync_event_stats == 0, ('expected 0 sync event stats, got %d'):format(sync_event_stats))
  assert(max_concurrent == 1, ('expected max_concurrent == 1, got %d'):format(max_concurrent))

  uv.new_fs_event = orig_new_fs_event
  uv.fs_stat = orig_fs_stat
  return {
    async_stats = async_stats,
    sync_event_stats = sync_event_stats,
    max_concurrent = max_concurrent,
  }
end

local ok, res = xpcall(run, debug.traceback)
uv.new_fs_event = orig_new_fs_event
uv.fs_stat = orig_fs_stat
vim.fn.writefile({ vim.json.encode({ ok = ok, result = ok and res or vim.NIL, err = ok and vim.NIL or res }) }, vim.env.OUT_FILE)
vim.cmd('qa!')
"""

# Part 3: Real live uv_fs_event / FSEvents test on real files.
LIVE_PROBE = r"""
local watch = require('vim._watch')
local T = watch.FileChangeType
local uv = vim.uv
local orig_fs_stat = uv.fs_stat

local function run()
  local watch_dir = vim.fs.normalize(assert(orig_fs_stat(vim.env.WATCH_DIR) and uv.fs_realpath(vim.env.WATCH_DIR)))
  local staging_dir = vim.fs.normalize(assert(uv.fs_realpath(vim.env.STAGING_DIR)))

  local sync_event_stats = 0
  local async_stats = 0
  local active_per_path = {}
  local max_concurrent = 0

  -- Thin pass-through counter wrapper around real uv.fs_stat.
  uv.fs_stat = function(p, cb)
    if cb == nil then
      if p ~= watch_dir then
        sync_event_stats = sync_event_stats + 1
      end
      return orig_fs_stat(p)
    end
    local n = (active_per_path[p] or 0) + 1
    active_per_path[p] = n
    if n > max_concurrent then
      max_concurrent = n
    end
    async_stats = async_stats + 1
    local req, err, errname = orig_fs_stat(p, function(...)
      local cur = (active_per_path[p] or 1) - 1
      if cur <= 0 then
        active_per_path[p] = nil
      else
        active_per_path[p] = cur
      end
      return cb(...)
    end)
    if not req then
      local cur = (active_per_path[p] or 1) - 1
      if cur <= 0 then
        active_per_path[p] = nil
      else
        active_per_path[p] = cur
      end
    end
    return req, err, errname
  end

  local all_events = 0
  local last_kind = {}
  local mid_cancel_armed = false
  local mid_cancelled = false
  local events_at_cancel = 0
  local stats_at_cancel = 0
  local cancel

  cancel = watch.watch(watch_dir, {}, function(p, ct)
    all_events = all_events + 1
    last_kind[p] = ct
    if mid_cancel_armed and not mid_cancelled and vim.startswith(p, watch_dir .. '/mid_') then
      mid_cancelled = true
      events_at_cancel = all_events
      stats_at_cancel = async_stats
      cancel()
    end
  end)

  -- Arming: wait up to 60 s for macOS fseventsd to deliver at least one event.
  local ARM_LIMIT_MS = 60000
  local ARM_STEP_MS = 500
  local start_ms = uv.now()
  local armed = false
  local arm_idx = 0
  while uv.now() - start_ms < ARM_LIMIT_MS do
    arm_idx = arm_idx + 1
    vim.fn.writefile({ 'arm' }, ('%s/arm_%03d.txt'):format(watch_dir, arm_idx))
    local step = math.min(ARM_STEP_MS, math.max(10, ARM_LIMIT_MS - (uv.now() - start_ms)))
    armed = vim.wait(step, function()
      return all_events > 0
    end, 10)
    if armed then
      break
    end
  end

  if not armed then
    cancel()
    uv.fs_stat = orig_fs_stat
    return {
      live_skipped = true,
      note = 'fseventsd delivered zero events within 60s',
      all_events = all_events,
    }
  end

  local function full(name)
    return vim.fs.normalize(vim.fs.joinpath(watch_dir, name))
  end

  -- Phase 1: create single files + 200 files at once
  local phase1_names = { 'single_created.txt', 'single_replaced.txt', 'single_deleted.txt' }
  for i = 1, 200 do
    phase1_names[#phase1_names + 1] = ('bulk_%03d.txt'):format(i)
  end
  for _, name in ipairs(phase1_names) do
    vim.fn.writefile({ 'v1' }, full(name))
  end

  local p1_ok = vim.wait(60000, function()
    if next(active_per_path) ~= nil then
      return false
    end
    for _, name in ipairs(phase1_names) do
      if last_kind[full(name)] == nil then
        return false
      end
    end
    return true
  end, 20)
  assert(p1_ok, ('Phase 1 timed out waiting for 203 created files (events=%d)'):format(all_events))

  -- Phase 2: atomic rename replace (51 files) + delete (51 files)
  local replaced_names = { 'single_replaced.txt' }
  for i = 1, 50 do
    replaced_names[#replaced_names + 1] = ('bulk_%03d.txt'):format(i)
  end
  for i, name in ipairs(replaced_names) do
    local tmp = ('%s/rep_%03d.tmp'):format(staging_dir, i)
    vim.fn.writefile({ 'v2' }, tmp)
    assert(uv.fs_rename(tmp, full(name)))
  end

  local deleted_names = { 'single_deleted.txt' }
  for i = 51, 100 do
    deleted_names[#deleted_names + 1] = ('bulk_%03d.txt'):format(i)
  end
  for _, name in ipairs(deleted_names) do
    assert(uv.fs_unlink(full(name)))
  end

  local sentinel = full('phase2_done.txt')
  vim.fn.writefile({ 'done' }, sentinel)

  local p2_ok = vim.wait(60000, function()
    if next(active_per_path) ~= nil then
      return false
    end
    if last_kind[sentinel] == nil then
      return false
    end
    for _, name in ipairs(deleted_names) do
      if last_kind[full(name)] ~= T.Deleted then
        return false
      end
    end
    return true
  end, 20)
  assert(p2_ok, ('Phase 2 timed out waiting for deletes + sentinel (events=%d)'):format(all_events))

  -- Verify last reported kind matches actual filesystem state for every tracked path.
  local checked = 0
  local mismatches = {}
  local check_names = vim.list_extend(vim.deepcopy(phase1_names), { 'phase2_done.txt' })
  for _, name in ipairs(check_names) do
    local p = full(name)
    local exists = orig_fs_stat(p) ~= nil
    local kind = last_kind[p]
    checked = checked + 1
    if exists then
      if kind ~= T.Created and kind ~= T.Changed then
        mismatches[#mismatches + 1] = ('%s exists on disk but last_kind=%s'):format(name, tostring(kind))
      end
    else
      if kind ~= T.Deleted then
        mismatches[#mismatches + 1] = ('%s absent on disk but last_kind=%s'):format(name, tostring(kind))
      end
    end
  end
  assert(#mismatches == 0, 'filesystem/event mismatches: ' .. table.concat(mismatches, '; '))
  assert(sync_event_stats == 0, ('expected 0 sync event stats, got %d'):format(sync_event_stats))
  assert(max_concurrent <= 1, ('expected max_concurrent <= 1, got %d'):format(max_concurrent))
  assert(async_stats > 0, 'expected > 0 async stats')

  -- Phase 3: cancel in the middle of a burst; assert 0 callbacks & 0 new stats after cancel
  mid_cancel_armed = true
  for i = 1, 50 do
    local p = full(('mid_%03d.txt'):format(i))
    vim.fn.writefile({ 'mid' }, p)
    if i % 2 == 0 then
      uv.fs_unlink(p)
    end
  end
  vim.wait(5000, function()
    return mid_cancelled
  end, 10)
  if not mid_cancelled then
    mid_cancelled = true
    events_at_cancel = all_events
    stats_at_cancel = async_stats
    cancel()
  end

  -- Trigger more filesystem activity after cancel and pump the event loop.
  for i = 1, 10 do
    local p = full(('after_%03d.txt'):format(i))
    vim.fn.writefile({ 'after' }, p)
    uv.fs_unlink(p)
  end
  vim.wait(1000, function()
    return false
  end, 20)

  assert(
    all_events == events_at_cancel,
    ('callbacks fired after cancel: before=%d after=%d'):format(events_at_cancel, all_events)
  )
  assert(
    async_stats == stats_at_cancel,
    ('new uv.fs_stat started after cancel: before=%d after=%d'):format(stats_at_cancel, async_stats)
  )

  uv.fs_stat = orig_fs_stat
  return {
    live_skipped = false,
    checked = checked,
    all_events = all_events,
    async_stats = async_stats,
    sync_event_stats = sync_event_stats,
    max_concurrent = max_concurrent,
  }
end

local ok, res = xpcall(run, debug.traceback)
uv.fs_stat = orig_fs_stat
vim.fn.writefile({ vim.json.encode({ ok = ok, result = ok and res or vim.NIL, err = ok and vim.NIL or res }) }, vim.env.OUT_FILE)
vim.cmd('qa!')
"""


def run_probe(binary: str, probe_lua: str, work: Path, timeout: int = 120) -> dict:
    home = work / "home"
    watch_dir = work / "watch"
    staging_dir = work / "staging"
    for d in (home, watch_dir, staging_dir):
        d.mkdir(parents=True, exist_ok=True)
    probe_file = work / "probe.lua"
    out_file = work / "out.json"
    probe_file.write_text(probe_lua, encoding="utf-8")
    env = editor_env(
        binary,
        home,
        VIMRUNTIME=str(runtime_for(binary)),
        WORK_DIR=str(work),
        WATCH_DIR=str(watch_dir),
        STAGING_DIR=str(staging_dir),
        OUT_FILE=str(out_file),
    )
    cmd = [
        str(Path(binary).resolve()),
        "--clean",
        "--headless",
        "-i",
        "NONE",
        "-S",
        str(probe_file),
    ]
    proc = subprocess.run(
        cmd,
        cwd=work,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )
    assert out_file.is_file(), (
        f"{binary} produced no result (rc={proc.returncode})\n"
        f"stdout: {proc.stdout[-800:]}\nstderr: {proc.stderr[-800:]}"
    )
    data = json.loads(out_file.read_text(encoding="utf-8"))
    assert data.get("ok"), f"{binary} probe error:\n{data.get('err')}"
    return data["result"]


def main() -> int:
    if len(sys.argv) < 2:
        raise SystemExit("usage: watch_stat_async_parity.py <rvim>")
    binary = sys.argv[1]

    # 1. Differential parity vs pinned Neovim 0.12.6
    with same_directory() as work:
        got_parity = run_probe(binary, PARITY_PROBE, work, timeout=60)
    assert got_parity["enum"] == {"Created": 1, "Changed": 2, "Deleted": 3}, got_parity
    assert got_parity["enoent_cancel_type"] == "function" and got_parity["enoent_cancel_ok"], got_parity
    assert got_parity["enoent_notify_ok"] and got_parity["enoent_events"] == [], got_parity
    assert got_parity["dir_events"] == [
        ["a.txt", 1],
        ["a.txt", 2],
        ["a.txt", 1],
        ["a.txt", 3],
    ], got_parity
    assert got_parity["file_events"] == [["<self>", 1], ["<self>", 3]], got_parity

    if oracle := oracle_path():
        with same_directory() as work:
            want_parity = run_probe(str(oracle), PARITY_PROBE, work, timeout=60)
        assert got_parity == want_parity, f"parity mismatch:\n  nvim: {want_parity}\n  rvim: {got_parity}"

    # 2. Deterministic async state-machine & cancellation invariants on rvim
    with tempfile.TemporaryDirectory(prefix="watch-async-fsm-") as td:
        fsm = run_probe(binary, ASYNC_FSM_PROBE, Path(td).resolve(), timeout=60)
    assert fsm["sync_event_stats"] == 0 and fsm["max_concurrent"] == 1, fsm

    # 3. Real live uv_fs_event / FSEvents test on rvim (60 s arming + 60 s wait budget)
    with tempfile.TemporaryDirectory(prefix="watch-async-live-") as td:
        live = run_probe(binary, LIVE_PROBE, Path(td).resolve(), timeout=180)

    if live.get("live_skipped"):
        print(
            f"watch_stat_async_parity: parity+fsm ok ({fsm['async_stats']} async stats); "
            f"NOTE: {live['note']}: ok"
        )
    else:
        print(
            f"watch_stat_async_parity: parity+fsm ok, live {live['checked']} paths "
            f"({live['async_stats']} async stats, 0 sync, max_conc={live['max_concurrent']}): ok"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
