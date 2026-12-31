#!/usr/bin/env python3
"""A plugin that writes `ffi.C.curwin` and `ffi.C.curbuf` is in that window and buffer, as in nvim 0.12.6.

The two names are exported data. A plugin that wants to look at another window without autocommands
sets them, works, and sets them back. Everything that asks for the current window or buffer has to see
the write at once: functions, the API, Normal mode, the screen, a window that is entered for a time, and
a command that is in the middle of its work. Fields of a window and a buffer are written too.
Usage: ffi_current_window_write_parity.py [rvi-binary]
"""
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]

SETUP = r"""
local ffi = require('ffi')
ffi.cdef[[
  typedef struct window_S win_T;
  typedef struct file_buffer buf_T;
  extern win_T *curwin;
  extern buf_T *curbuf;
  typedef struct { char type[32]; } Error;
  win_T *find_window_by_handle(int window, Error *err);
  buf_T *find_buffer_by_handle(int buffer, Error *err);
]]
local C, err = ffi.C, ffi.new('Error')
local api, fn = vim.api, vim.fn
vim.o.swapfile, vim.o.hidden, vim.o.more, vim.o.laststatus = false, true, false, 2

--- The window of buffer a, then the one of buffer b, which is the current one.
local function fresh()
  vim.cmd('silent! tabonly! | silent! only! | silent! %bwipeout! | set all& noswapfile hidden nomore laststatus=2')
  vim.cmd('edit a | call setline(1, ["one two  three", "\tin a (x)", "last a"]) | call cursor(1, 5)')
  A, WA = fn.bufnr(), api.nvim_get_current_win()
  vim.cmd('new b | call setline(1, ["other words here", "in b", "more", "last b"]) | call cursor(2, 2) | redraw')
  B, WB = fn.bufnr(), api.nvim_get_current_win()
end
local function win(w) C.curwin = C.find_window_by_handle(w, err) end
local function buf(b) C.curbuf = C.find_buffer_by_handle(b, err) end
local function to(w, b) win(w) buf(b) end
local function where()
  return { api.nvim_get_current_win() == WA and 'a' or api.nvim_get_current_win() == WB and 'b' or 'other',
    api.nvim_get_current_buf() == A and 'a' or api.nvim_get_current_buf() == B and 'b' or 'other',
    fn.winnr(), fn.bufnr('%') == A, fn.getline(1), fn.getcurpos(), fn.line('$'), vim.bo.modified, vim.b.changedtick > 2 }
end
local function texts() return { fn.getbufline(A, 1, '$'), fn.getbufline(B, 1, '$') } end
local function cursors() return { api.nvim_win_get_cursor(WA), api.nvim_win_get_cursor(WB) } end

CASES = {
  both = function() to(WA, A) return where() end,
  ['window only'] = function() win(WA) return { api.nvim_get_current_win() == WA, fn.winnr(), fn.getcurpos() } end,
  ['buffer only'] = function() buf(A) return { api.nvim_get_current_buf() == A, fn.getline(1), fn.line('$') } end,
  ['there and back'] = function() local w, b = C.curwin, C.curbuf to(WA, A) local there = where() C.curwin, C.curbuf = w, b return { there, where() } end,
  ['read after write'] = function() to(WA, A) return { C.curwin == C.find_window_by_handle(WA, err), C.curbuf == C.find_buffer_by_handle(0, err) } end,
  options = function() to(WA, A) vim.wo.number = true vim.bo.shiftwidth = 3 vim.cmd('setlocal list')
    return { vim.wo[WA].number, vim.wo[WB].number, vim.bo[A].shiftwidth, vim.bo[B].shiftwidth, vim.wo[WA].list, vim.wo[WB].list } end,
  win_execute = function() local seen = fn.win_execute(WA, 'echo getline(1) winnr() bufnr() == ' .. A)
    to(WA, A) return { seen, fn.win_execute(WB, 'echo getline(1) winnr() bufnr() == ' .. A), where() } end,
  nvim_win_call = function() to(WA, A) local inside = api.nvim_win_call(WB, where) return { inside, where() } end,
  ['write in nvim_win_call'] = function() local inside = api.nvim_win_call(WB, function() to(WA, A) return where() end) return { inside, where() } end,
  ['write in win_execute'] = function() _G.go = function() to(WA, A) end local seen = fn.win_execute(WB, 'lua go()\necho getline(1)') return { seen, where() } end,
  nvim_buf_call = function() to(WA, A) local inside = api.nvim_buf_call(B, function() return fn.getline(1) end) return { inside, where() } end,
  redraw = function() to(WA, A) vim.cmd('normal! 2G') vim.cmd('redraw') return { fn.screenrow(), fn.screencol(), fn.winline(), cursors() } end,
  wincmd = function() to(WA, A) vim.cmd('wincmd w') local one = where() vim.cmd('wincmd p') return { one, where() } end,
  split = function() to(WA, A) vim.cmd('split') return { #api.nvim_list_wins(), where(), fn.win_getid(fn.winnr('#')) == WA } end,
  undo = function() to(WA, A) vim.cmd('normal! x') vim.cmd('undo') return { texts(), where() } end,
  substitute = function() to(WA, A) vim.cmd([[s/o/0/g]]) return { texts(), where() } end,
  ['in an expression'] = function() _G.go = function() to(WA, A) return 'N' end
    vim.cmd([[silent! s/o/\=v:lua.go()/]]) return { texts(), where() } end,
  setline = function() to(WA, A) fn.setline(2, 'new') api.nvim_buf_set_lines(0, 0, 1, false, { 'api' }) return texts() end,
  search = function() to(WA, A) return { fn.search('last'), where() } end,
  marks = function() to(WA, A) vim.cmd('mark q') return { api.nvim_buf_get_mark(A, 'q'), api.nvim_buf_get_mark(B, 'q') } end,
}
for _, keys in ipairs { 'x', 'dw', 'yyp', 'yiwP', 'ihi\27', 'A x\27', 'w', 'j', 'llx', '>>', 'vjd', 'ddp', 'J', 'ciwz\27', '~', 'rZ', 'G' } do
  CASES['normal! ' .. keys] = function() to(WA, A) vim.cmd('normal! ' .. keys) return { texts(), cursors(), where(), fn.getreg('"') } end
  -- The window changes between two commands of one :normal.
  CASES['between: ' .. keys] = function()
    vim.cmd('nnoremap Q <Cmd>lua go()<CR>')
    _G.go = function() to(WA, A) end
    vim.cmd('normal xQ' .. keys)
    return { texts(), cursors(), where() }
  end
end
for _, hook in ipairs { 'on_bytes', 'on_lines' } do
  for _, keys in ipairs { 'x', 'p', 'dd', 'ihi\27', '2>>' } do
    -- The text lock keeps a listener from other windows, but not from these names.
    CASES[hook .. ': ' .. keys] = function()
      fn.setreg('"', 'reg')
      local once = false
      api.nvim_buf_attach(B, false, { [hook] = function() if not once then once = true to(WA, A) end end })
      vim.cmd('normal! ' .. keys)
      return { texts(), where() }
    end
  end
end
for _, keys in ipairs { 'w', '2w', 'b', 'e', 'dw', 'j', 'yiw' } do
  CASES['foldexpr: ' .. keys] = function()
    local once = false
    _G.go = function() if not once then once = true to(WA, A) end return 0 end
    vim.cmd('setlocal foldexpr=v:lua.go() foldmethod=expr | normal! ' .. keys)
    return { texts(), where() }
  end
end
-- Fields: the place in the struct, its C type, a value, and what tells it.
for _, field in ipairs {
  { 'curwin', FIELD.cursor, 'int32_t', 3, function() return { fn.line('.'), fn.getline('.') } end },
  { 'curwin', FIELD.cursor + 4, 'int32_t', 1, function() return fn.col('.') end },
  { 'curwin', FIELD.topline, 'int32_t', 2, function() return fn.winsaveview().topline end },
  { 'curwin', FIELD.number, 'int32_t', 1, function() return vim.wo.number end },
  { 'curbuf', FIELD.changedtick, 'int64_t', 77, function() return api.nvim_buf_get_changedtick(0) end },
  { 'curbuf', FIELD.shiftwidth, 'int64_t', 5, function() return { vim.bo.shiftwidth, fn.shiftwidth() } end },
} do
  CASES[('field %s %d'):format(field[1], field[2])] = function()
    local place = ffi.cast(field[3] .. '*', ffi.cast('uint8_t*', C[field[1]]) + field[2])
    local before = field[5]()
    place[0] = field[4]
    local after = field[5]()
    return { before, after }
  end
end

function Run(name)
  fresh()
  _G.go = nil
  local ok, result = pcall(CASES[name])
  vim.cmd('stopinsert')
  return vim.inspect({ ok, result, texts(), cursors() })
end
return vim.fn.sort(vim.tbl_keys(CASES))
"""


def field_places() -> str:
    """Where the fields lie, from the records of the editor. nvim has them at the same places."""
    source = (ROOT / "crates/base/src/records.rs").read_text()

    def place(record: str, field: str) -> int:
        body = source.split(f"struct {record}:")[1].split("\n}\n")[0]
        for line in body.splitlines():
            at, _, rest = line.strip().partition(" => ")
            if rest.startswith(f"{field}: "):
                return int(at)
        raise AssertionError(f"{record} has no {field}")

    options = place("WindowRecord", "options")
    return (
        f"FIELD = {{ cursor = {place('WindowRecord', 'cursor')}, topline = {place('WindowRecord', 'topline')},"
        f" number = {options + place('WindowOptionRecord', 'number')},"
        f" changedtick = {place('BufferRecord', 'changedtick')}, shiftwidth = {place('BufferRecord', 'shiftwidth')} }}\n"
    )


def answers(binary: Path) -> dict[str, str]:
    found: dict[str, str] = {}
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        home = Path(directory).resolve()

        def start() -> tuple[EmbedSession, list[str]]:
            session = EmbedSession([str(binary), "--headless", "-u", "NONE", "-i", "NONE", "-n", "--embed"], editor_env(binary, home))
            session.attach_ui(60, 20, {"rgb": True, "ext_linegrid": True})
            session.request("nvim_command", [f"cd {home}"])
            return session, session.request("nvim_exec_lua", [field_places() + SETUP, []])

        session, names = start()
        for name in names:
            try:
                found[name] = session.request("nvim_exec_lua", ["return Run(...)", [name]], 20)
            except Exception as error:  # noqa: BLE001 - what ended the editor is the answer
                found[name] = f"ENDED: {session.proc.poll()} {type(error).__name__}"
                session.close()
                session, _ = start()
        session.close()
    return found


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    want, got = answers(pinned_nvim()), answers(binary)
    failed = [name for name in want if want[name] != got.get(name)]
    for name in failed:
        print(f"FAIL {name}\n  nvim {want[name]}\n  rvim {got.get(name)}")
    print(f"ffi_current_window_write_parity: {len(want) - len(failed)}/{len(want)} pass")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
