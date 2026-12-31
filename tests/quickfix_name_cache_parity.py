#!/usr/bin/env python3
"""Quickfix entry name resolution parity and 20,000-entry timing against Neovim 0.12.6.

Verifies that caching `fix_name_text` / `try_shorten_fname` in `reovim_qf_add_entry` preserves
exact Neovim 0.12.6 parity across:
  - Same-file and interleaved multi-file batching (`setqflist`, `:cfile`, `:cexpr`, `:caddexpr`)
  - Explicit `bufnr` combined with matching and mismatching `filename`
  - `:cd`, `:lcd`, `:tcd`, and `vim.uv.chdir` between quickfix calls
  - `BufAdd` autocommand running `:lcd`, retargeting a symlink, renaming/deleting files, or
    renaming a buffer mid-batch within a single `setqflist` / `:cexpr` call
  - Symlink retargeting and file rename/delete between two separate `setqflist` calls (no autocmd)
  - Non-existent files/directories, relative (`./`, `../`), absolute, empty, and `%D`/`%X` paths
  - `'fileignorecase'` toggles
  - 20,000-entry `setqflist` + `:copen` parity and wall-time measurement.

Usage: quickfix_name_cache_parity.py <rvim>
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, runtime_for, same_directory

PROBE = r"""
local fn, cmd, api, uv = vim.fn, vim.cmd, vim.api, vim.uv
local root = fn.getcwd()
local out = {}

local function norm(s)
  if type(s) ~= 'string' then return s end
  return (s:gsub(vim.pesc(root), 'ROOT'))
end

local function snapshot(tag)
  local list = fn.getqflist({ all = 1 })
  local items = {}
  for _, e in ipairs(list.items) do
    items[#items + 1] = {
      buf = e.bufnr > 0 and norm(fn.bufname(e.bufnr)) or '',
      full = e.bufnr > 0 and norm(api.nvim_buf_get_name(e.bufnr)) or '',
      lnum = e.lnum,
      col = e.col,
      text = e.text,
      valid = e.valid,
    }
  end
  local clist = {}
  for _, line in ipairs(vim.split(fn.execute('silent! clist!'), '\n', { plain = true })) do
    if line ~= '' then
      clist[#clist + 1] = norm(line)
    end
  end
  cmd('silent copen')
  local win_lines = {}
  for _, line in ipairs(api.nvim_buf_get_lines(0, 0, -1, false)) do
    win_lines[#win_lines + 1] = norm(line)
  end
  cmd('silent cclose')
  out[#out + 1] = { tag = tag, items = items, clist = clist, win = win_lines }
end

local function reset_state()
  cmd('silent! %bwipeout!')
  cmd('silent! only!')
  fn.setqflist({}, 'f')
  cmd('cd ' .. fn.fnameescape(root))
end

local function run()
  vim.o.swapfile = false
  vim.o.hidden = true
  vim.o.shortmess = vim.o.shortmess .. 'I'

  -- Setup directory tree and files.
  for _, d in ipairs({ 'dir1', 'dir2', 'dir3', 'crates/c1/src/m0', 'sub/deep', 'real_a', 'real_b' }) do
    fn.mkdir(d, 'p')
  end
  for _, f in ipairs({
    'crates/c1/src/m0/file_1.rs',
    'crates/c1/src/m0/file_2.rs',
    'dir1/same.txt',
    'dir2/same.txt',
    'dir3/same.txt',
    'sub/a.c',
    'sub/deep/b.c',
    'real_a/item.rs',
    'real_b/item.rs',
    'target_a.rs',
    'target_b.rs',
    'trigger.rs',
    'rename_src.rs',
  }) do
    fn.writefile({ 'line 1 of ' .. f, 'line 2' }, f)
  end
  assert(uv.fs_symlink(root .. '/real_a', root .. '/linkdir'))
  assert(uv.fs_symlink(root .. '/target_a.rs', root .. '/linkfile.rs'))

  -- 1. Same-file batching + interleaved files + relative/absolute/non-existent/empty names.
  reset_state()
  fn.setqflist({
    { filename = 'crates/c1/src/m0/file_1.rs', lnum = 1, col = 1, text = 'r1' },
    { filename = 'crates/c1/src/m0/file_1.rs', lnum = 2, col = 3, text = 'r2' },
    { filename = './crates/c1/src/m0/file_1.rs', lnum = 3, text = 'rel' },
    { filename = root .. '/crates/c1/src/m0/file_1.rs', lnum = 4, text = 'abs' },
    { filename = 'crates/c1/src/m0/file_2.rs', lnum = 1, text = 'f2a' },
    { filename = 'crates/c1/src/m0/file_1.rs', lnum = 5, text = 'interleaved' },
    { filename = 'crates/c1/src/m0/file_2.rs', lnum = 2, text = 'f2b' },
    { filename = 'no/such/dir/missing.rs', lnum = 7, text = 'missing1' },
    { filename = 'no/such/dir/missing.rs', lnum = 8, text = 'missing2' },
    { filename = '', lnum = 9, text = 'emptyname' },
  })
  snapshot('batch_and_interleaved')

  -- 2. Explicit bufnr paired with matching and mismatching filename (same name, different known buffers).
  reset_state()
  cmd('edit crates/c1/src/m0/file_1.rs')
  local b1 = fn.bufnr()
  cmd('badd crates/c1/src/m0/file_2.rs')
  local b2 = fn.bufnr('crates/c1/src/m0/file_2.rs')
  fn.setqflist({
    { bufnr = b1, filename = 'crates/c1/src/m0/file_1.rs', lnum = 1, text = 'match' },
    { bufnr = b2, filename = 'crates/c1/src/m0/file_1.rs', lnum = 2, text = 'mismatch1' },
    { bufnr = b2, filename = 'crates/c1/src/m0/file_1.rs', lnum = 3, text = 'mismatch2' },
    { bufnr = b1, filename = 'crates/c1/src/m0/file_1.rs', lnum = 4, text = 'match_again' },
  })
  snapshot('explicit_bufnr_mismatch')

  -- 3. :cd, :lcd, :tcd, and vim.uv.chdir between quickfix calls (`setqflist` & `:caddexpr`).
  reset_state()
  cmd('cd ' .. fn.fnameescape(root .. '/dir1'))
  fn.setqflist({ { filename = 'same.txt', lnum = 1, text = 'in_dir1' } })
  cmd('lcd ' .. fn.fnameescape(root .. '/dir2'))
  fn.setqflist({ { filename = 'same.txt', lnum = 2, text = 'in_dir2_lcd' } }, 'a')
  cmd('tcd ' .. fn.fnameescape(root .. '/dir3'))
  fn.setqflist({ { filename = 'same.txt', lnum = 3, text = 'in_dir3_tcd' } }, 'a')
  assert(uv.chdir(root .. '/dir1'))
  cmd('set efm=%f:%l:%m')
  cmd([=[caddexpr ['same.txt:4:after_uv_chdir', 'same.txt:5:after_uv_chdir_2']]=])
  snapshot('cd_lcd_tcd_uv_chdir')

  -- 4. :cfile and %D/%X directory stack entries.
  reset_state()
  local errfile = root .. '/errors.out'
  fn.writefile({
    'Enter sub',
    'a.c:1:first_a',
    'a.c:2:second_a',
    'Enter deep',
    'b.c:1:first_b',
    'b.c:2:second_b',
    'Leave deep',
    'a.c:3:third_a',
    'Leave sub',
  }, errfile)
  vim.o.efm = '%DEnter %f,%XLeave %f,%f:%l:%m'
  cmd('cgetfile ' .. fn.fnameescape(errfile))
  snapshot('cfile_dir_stack')

  -- 5. BufAdd autocmd running :lcd mid-batch inside a SINGLE setqflist() call.
  reset_state()
  cmd('cd ' .. fn.fnameescape(root .. '/dir1'))
  local aug = api.nvim_create_augroup('QfNameCacheTest', { clear = true })
  api.nvim_create_autocmd('BufAdd', {
    group = aug,
    pattern = '*trigger.rs',
    once = true,
    callback = function()
      cmd('lcd ' .. fn.fnameescape(root .. '/dir2'))
    end,
  })
  fn.setqflist({
    { filename = 'same.txt', lnum = 1, text = 'before_au' },
    { filename = 'same.txt', lnum = 2, text = 'before_au_2' },
    { filename = root .. '/trigger.rs', lnum = 1, text = 'fires_lcd' },
    { filename = 'same.txt', lnum = 3, text = 'after_au_lcd' },
    { filename = 'same.txt', lnum = 4, text = 'after_au_lcd_2' },
  })
  api.nvim_del_augroup_by_id(aug)
  snapshot('bufadd_lcd_mid_batch')

  -- 6. BufAdd autocmd retargeting a directory symlink mid-batch inside a SINGLE :cexpr call
  --    AND inside a SINGLE setqflist() call with explicit bufnr (directly testing NameCache invalidation).
  reset_state()
  local aug2 = api.nvim_create_augroup('QfLinkTest', { clear = true })
  api.nvim_create_autocmd('BufAdd', {
    group = aug2,
    pattern = '*trigger.rs',
    once = true,
    callback = function()
      assert(uv.fs_unlink(root .. '/linkdir'))
      assert(uv.fs_symlink(root .. '/real_b', root .. '/linkdir'))
    end,
  })
  vim.o.efm = '%f:%l:%m'
  cmd([=[cgetexpr ['linkdir/item.rs:1:via_a', 'linkdir/item.rs:2:via_a_2', 'trigger.rs:1:retarget', 'linkdir/item.rs:3:via_b', 'linkdir/item.rs:4:via_b_2']]=])
  api.nvim_del_augroup_by_id(aug2)
  snapshot('bufadd_symlink_retarget_mid_batch')

  reset_state()
  cmd('edit real_b/item.rs')
  local rb = fn.bufnr()
  local aug2b = api.nvim_create_augroup('QfLinkExplicitBufTest', { clear = true })
  api.nvim_create_autocmd('BufAdd', {
    group = aug2b,
    pattern = '*trigger.rs',
    once = true,
    callback = function()
      assert(uv.fs_unlink(root .. '/linkdir'))
      assert(uv.fs_symlink(root .. '/real_a', root .. '/linkdir'))
    end,
  })
  -- linkdir currently points to real_b, so first two match rb (filename=nil); after trigger.rs
  -- retargets linkdir -> real_a, entries 4-5 mismatch rb and must display real_a/item.rs.
  fn.setqflist({
    { bufnr = rb, filename = 'linkdir/item.rs', lnum = 1, text = 'match_b_1' },
    { bufnr = rb, filename = 'linkdir/item.rs', lnum = 2, text = 'match_b_2' },
    { filename = 'trigger.rs', lnum = 1, text = 'retarget_to_a' },
    { bufnr = rb, filename = 'linkdir/item.rs', lnum = 3, text = 'mismatch_a_1' },
    { bufnr = rb, filename = 'linkdir/item.rs', lnum = 4, text = 'mismatch_a_2' },
  })
  api.nvim_del_augroup_by_id(aug2b)
  snapshot('bufadd_symlink_retarget_explicit_bufnr')

  -- 7. Symlink retargeted + file renamed/deleted between two separate setqflist() calls (NO autocmd).
  reset_state()
  cmd('edit target_a.rs')
  local tb = fn.bufnr()
  fn.setqflist({
    { bufnr = tb, filename = 'linkdir/item.rs', lnum = 1, text = 'before_swap' },
    { filename = 'rename_src.rs', lnum = 1, text = 'before_rename' },
  })
  assert(uv.fs_unlink(root .. '/linkdir'))
  assert(uv.fs_symlink(root .. '/real_a', root .. '/linkdir'))
  assert(uv.fs_rename(root .. '/rename_src.rs', root .. '/rename_dst.rs'))
  fn.setqflist({
    { bufnr = tb, filename = 'linkdir/item.rs', lnum = 2, text = 'after_swap' },
    { filename = 'rename_src.rs', lnum = 2, text = 'after_rename_gone' },
    { filename = 'rename_dst.rs', lnum = 1, text = 'after_rename_new' },
  }, 'a')
  snapshot('symlink_and_rename_between_calls')

  -- 8. BufAdd autocmd renaming the current buffer (`:file`) + 'fileignorecase' toggle.
  reset_state()
  cmd('edit crates/c1/src/m0/file_1.rs')
  local b_ren = fn.bufnr()
  local aug3 = api.nvim_create_augroup('QfRenameBufTest', { clear = true })
  api.nvim_create_autocmd('BufAdd', {
    group = aug3,
    pattern = '*trigger.rs',
    once = true,
    callback = function()
      cmd('silent file renamed_mid_batch.rs')
      vim.o.fileignorecase = not vim.o.fileignorecase
    end,
  })
  fn.setqflist({
    { bufnr = b_ren, filename = 'crates/c1/src/m0/file_1.rs', lnum = 1, text = 'before_buf_rename' },
    { filename = 'trigger.rs', lnum = 1, text = 'renames_buf_and_fic' },
    { bufnr = b_ren, filename = 'crates/c1/src/m0/file_1.rs', lnum = 2, text = 'after_buf_rename' },
  })
  api.nvim_del_augroup_by_id(aug3)
  vim.o.fileignorecase = false
  snapshot('bufadd_buf_rename_and_fileignorecase_toggle')

  -- 9. 20,000-entry same-file `setqflist` + `:copen` parity and timing (zedmap workload).
  reset_state()
  local q20k = {}
  for i = 1, 20000 do
    q20k[i] = {
      filename = 'crates/c1/src/m0/file_1.rs',
      lnum = (i % 100) + 1,
      col = 1,
      text = 'text ' .. i,
    }
  end
  local t0 = uv.hrtime()
  fn.setqflist(q20k)
  cmd('silent copen')
  local elapsed_ms = (uv.hrtime() - t0) / 1e6
  local qf_count = fn.getqflist({ size = 0 }).size
  local first_line = norm(api.nvim_buf_get_lines(0, 0, 1, false)[1] or '')
  local last_line = norm(api.nvim_buf_get_lines(0, -2, -1, false)[1] or '')
  cmd('silent cclose')

  -- 10. Quickfix buffer `on_bytes` parity: replace (multibyte + multi-chunk), append in pieces,
  --     `:colder`/`:cnewer`, single-line replace/append, and empty list (`r` and `f`).
  reset_state()
  fn.setqflist({
    { filename = 'crates/c1/src/m0/file_1.rs', lnum = 1, col = 1, text = 'seed 한글 α' },
  }, ' ')
  cmd('silent copen')
  local qfbuf = api.nvim_get_current_buf()
  cmd('wincmd p')

  local byte_events = {}
  local detached = false
  local attached = api.nvim_buf_attach(qfbuf, false, {
    on_bytes = function(_, _buf, _tick, sr, sc, sb, oer, oec, oeb, ner, nec, neb)
      byte_events[#byte_events + 1] = { sr, sc, sb, oer, oec, oeb, ner, nec, neb }
    end,
    on_detach = function()
      detached = true
    end,
  })
  assert(attached, 'failed to attach on_bytes listener to quickfix buffer')

  local function take_events(step)
    local ev = byte_events
    byte_events = {}
    local lines = api.nvim_buf_get_lines(qfbuf, 0, -1, false)
    out[#out + 1] = {
      tag = 'qf_on_bytes_' .. step,
      events = ev,
      line_count = #lines,
      first = norm(lines[1] or ''),
      last = norm(lines[#lines] or ''),
    }
  end

  -- 10a. Replace with 450 multibyte entries (crosses ChunkIndex CHUNK_HALF=400 split).
  local mb_replace = {}
  for i = 1, 450 do
    mb_replace[i] = {
      filename = 'crates/c1/src/m0/file_1.rs',
      lnum = (i % 2) + 1,
      col = 1,
      text = string.format('교체 %03d café 🚀', i),
    }
  end
  fn.setqflist(mb_replace, 'r')
  take_events('replace_450_multibyte')

  -- 10b. Append in pieces (4 x 120 multibyte entries + 1 single-entry append).
  for piece = 1, 4 do
    local chunk = {}
    for j = 1, 120 do
      local idx = (piece - 1) * 120 + j
      chunk[j] = {
        filename = 'crates/c1/src/m0/file_2.rs',
        lnum = (idx % 2) + 1,
        col = 2,
        text = string.format('추가 p%d #%d 日本語', piece, idx),
      }
    end
    fn.setqflist(chunk, 'a')
  end
  fn.setqflist({
    { filename = 'dir1/same.txt', lnum = 1, col = 1, text = '마지막 한 줄 ✨' },
  }, 'a')
  take_events('append_pieces_multibyte')

  -- 10c. Push a new list, then `:colder` and `:cnewer` across multi-chunk / multibyte lists.
  fn.setqflist({
    { filename = 'dir2/same.txt', lnum = 1, col = 3, text = '새 목록 A — naïve' },
    { filename = 'dir2/same.txt', lnum = 2, col = 4, text = '새 목록 B — Ω≈ç√' },
  }, ' ')
  take_events('new_list_2_multibyte')

  cmd('silent colder')
  take_events('colder_to_931_multibyte')

  cmd('silent cnewer')
  take_events('cnewer_to_2_multibyte')

  -- 10d. Empty list replace, append onto empty list, single-entry replace, then free (`'f'`).
  fn.setqflist({}, 'r')
  take_events('replace_empty')

  fn.setqflist({
    { filename = 'dir3/same.txt', lnum = 1, col = 1, text = '빈 뒤 추가 λ' },
  }, 'a')
  take_events('append_after_empty')

  fn.setqflist({
    { filename = 'dir3/same.txt', lnum = 1, col = 1, text = '단일 교체' },
  }, 'r')
  take_events('replace_single')

  fn.setqflist({}, 'f')
  take_events('free_list')

  assert(not detached, 'quickfix buffer listener unexpectedly detached')
  cmd('silent cclose')

  return {
    out = out,
    bench = {
      count = qf_count,
      first_line = first_line,
      last_line = last_line,
      elapsed_ms = elapsed_ms,
    },
  }
end

local ok, res = xpcall(run, debug.traceback)
fn.writefile({ vim.json.encode({ ok = ok, res = ok and res or nil, err = ok and vim.NIL or res }) }, 'result.json')
cmd('qa!')
"""


def run_editor(binary: str) -> dict:
    with same_directory() as work:
        home = work / "home"
        home.mkdir()
        xdg = home / "xdg"
        for sub in ("config", "data", "state", "cache"):
            (xdg / sub).mkdir(parents=True)
        (work / "probe.lua").write_text(PROBE, encoding="utf-8")
        env = editor_env(
            binary,
            home=home,
            XDG_CONFIG_HOME=str(xdg / "config"),
            XDG_DATA_HOME=str(xdg / "data"),
            XDG_STATE_HOME=str(xdg / "state"),
            XDG_CACHE_HOME=str(xdg / "cache"),
            VIMRUNTIME=str(runtime_for(binary)),
        )
        run = subprocess.run(
            [str(Path(binary).resolve()), "--clean", "--headless", "-n", "-i", "NONE", "-S", "probe.lua", "-c", "qa!"],
            cwd=work,
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=120,
            check=False,
        )
        result = work / "result.json"
        assert result.exists(), (binary, run.returncode, run.stderr[-600:])
        data = json.loads(result.read_text(encoding="utf-8"))
        assert data["ok"], (binary, data["err"])
        return data["res"]


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: quickfix_name_cache_parity.py <rvim>", file=sys.stderr)
        return 2
    rvim = sys.argv[1]
    got = run_editor(rvim)
    oracle = oracle_path()
    want = run_editor(str(oracle))

    assert len(got["out"]) == len(want["out"]), (len(got["out"]), len(want["out"]))
    on_bytes_total = 0
    for g, w in zip(got["out"], want["out"], strict=True):
        assert g == w, f"quickfix parity mismatch in {g['tag']}:\n  rvim={g!r}\n  nvim={w!r}"
        if g["tag"].startswith("qf_on_bytes_"):
            on_bytes_total += len(g["events"])
    assert on_bytes_total >= 12, f"expected >=12 qf on_bytes events, got {on_bytes_total}"

    gb, wb = got["bench"], want["bench"]
    assert gb["count"] == 20000 and wb["count"] == 20000
    assert gb["first_line"] == wb["first_line"], (gb["first_line"], wb["first_line"])
    assert gb["last_line"] == wb["last_line"], (gb["last_line"], wb["last_line"])

    print(
        f"quickfix_name_cache_parity: {len(got['out'])} cases match nvim 0.12.6 | "
        f"20k setqflist+copen rvim={gb['elapsed_ms']:.1f} ms nvim={wb['elapsed_ms']:.1f} ms: ok",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
