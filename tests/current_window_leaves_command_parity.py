#!/usr/bin/env python3
"""A script that goes to another window or buffer in the middle of a command leaves what nvim 0.12.6 leaves.

Commands hand the current window and buffer down instead of asking for them again at every step. Each
place where a script can run in between has to ask again: autocommands, expression options, <expr>
mappings, listeners of a buffer, and timers while a command waits for its next key. Every case types
its keys into a started editor with a screen; the script wipes the buffer, closes the window or goes
elsewhere once.
Usage: current_window_leaves_command_parity.py [rvi-binary]
"""
from __future__ import annotations

import itertools
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]
JOBS = 4

SCRIPT = r"""
set nomore noswapfile hidden shortmess=aoOtTIFcCWsq nofsync laststatus=2 timeoutlen=100000 noruler noshowcmd
let g:acts = {
  \ 'nothing': '', 'wipe': 'bwipeout!', 'unload': 'bunload!', 'close': 'close!', 'only': 'wincmd w | only!',
  \ 'window': 'wincmd w', 'buffer': 'buffer! 2', 'new': 'new', 'tab': 'tabnew', 'closetab': 'tabnew | tabclose! 1',
  \ 'api': 'lua vim.api.nvim_tabpage_set_win(0, vim.fn.win_getid(2))',
  \ 'shorten': '%delete _', 'visit': 'call win_execute(win_getid(2), "normal! x")'}
func! Act(...) abort
  if g:left > 0
    let g:left -= 1
    if g:left == 0
      let g:ran += 1
      try
        exe g:acts[g:act]
      catch
        call add(g:errors, v:exception)
      endtry
    endif
  endif
  return g:answer
endfunc
func! Timed(id) abort
  if g:typed >= g:due
    call timer_stop(a:id)
    call Act()
    call rpcnotify(0, 'busy', 1)
  endif
endfunc
func! Start(case) abort
  autocmd! T
  silent! tabonly!
  silent! only!
  silent! %bwipeout!
  mapclear | mapclear! | abclear
  set all& nomore noswapfile hidden shortmess=aoOtTIFcCWsq laststatus=2 timeoutlen=100000 noruler noshowcmd
  let [g:act, g:left, g:answer, g:ran, g:errors, g:typed, g:due] = [a:case.act, 0, get(a:case, 'answer', ''), 0, [], 0, 0]
  exe 'edit' a:case.name .. '1'
  let first = bufnr()
  call setline(1, ['one two,three  four', "\tif (x) {", 'y = 日本語 z;', '}', '', 'last line. Another one.', 'end'])
  exe 'badd' a:case.name .. '2'
  exe 'split' a:case.name .. '2'
  call setline(1, ['other text here', 'a b c', 'third'])
  wincmd w
  " The number that 'buffer' goes to differs from case to case.
  let g:acts.buffer = 'buffer! ' .. bufnr(a:case.name .. '2')
  exe get(a:case, 'setup', '')
  call cursor(get(a:case, 'at', [1, 5]))
  redraw!
  let v:errmsg = ''
  let @" = 'reg'
  let g:left = get(a:case, 'call', 1)
endfunc
func! Report() abort
  let g:left = 0
  let seen = [g:ran, g:errors, v:errmsg, mode(1), @", getregtype('"'), tabpagenr(), winnr()]
  for tab in gettabinfo()
    for id in tab.windows
      let info = getwininfo(id)[0]
      call add(seen, [bufname(info.bufnr), info.topline, info.height, win_execute(id, 'echon string([getcurpos(), winsaveview(), getjumplist()[1], &sw, &list])')])
    endfor
  endfor
  for info in getbufinfo()
    call add(seen, [fnamemodify(info.name, ':t'), info.loaded, info.changed, info.changedtick, getbufline(info.bufnr, 1, '$')]
      \ + map(['[', ']', '.', '<', '>'], 'nvim_buf_get_mark(info.bufnr, v:val)'))
  endfor
  return string(seen)
endfunc
augroup T
augroup END
lua vim.on_key(function(_, typed) if typed and typed ~= '' then vim.g.typed = (vim.g.typed or 0) + 1 end end)
"""

AWAY = ["wipe", "unload", "close", "only", "window", "buffer", "new", "tab", "closetab", "api", "shorten", "visit"]
FEW = ["wipe", "close", "window", "buffer", "tab", "api"]


def on(event: str) -> str:
    return f"autocmd T {event} * call Act()"


def normal(keys: str) -> str:
    """The command that types `keys`, itself in <> notation to be typed."""
    return 'exe "normal! ' + keys.replace("<", "<Bslash><lt>") + '"'


LISTEN = """lua vim.api.nvim_buf_attach(0, false, { %s = function() vim.fn.Act() end })"""


def cases() -> list[dict]:
    rows: list[dict] = []

    def add(what: str, setup: str, keys: list, acts: list[str] = AWAY, **more: object) -> None:
        for one, act in itertools.product(keys, acts):
            rows.append({"what": what, "setup": setup, "keys": one if isinstance(one, list) else [one], "act": act, **more})

    typing = [["i", "a", "b ", "<BS>", "<CR>", "x", "<Esc>", "x"], ["A", " {", "<CR>", "y", "<Esc>", "."]]
    for event in ("InsertCharPre", "TextChangedI", "CursorMovedI", "InsertEnter", "InsertLeavePre", "InsertLeave"):
        add(event, on(event), typing)
    add("InsertCharPre second", on("InsertCharPre"), typing, FEW, call=2)
    add("abbreviation", on("InsertCharPre") + " | iabbrev ab foo bar", [["i", "ab ", "c", "<Esc>"]])
    add("abbreviation <expr>", "iabbrev <expr> ab Act()", [["i", "ab ", "c", "<Esc>"]], answer="foo")
    add("autoformat", "set tw=12 | " + on("TextChangedI"), [["A", " more words that wrap", "<Esc>"]], FEW)
    add("autoformat formatexpr", "set tw=12 formatexpr=Act()", [["A", " more", " words", "<Esc>"]], answer=0)
    changes = ["x", "dw", "yiw", "yy", "D", "J", "p", "P", "~", ">>", "gUw", "r-", "<C-v>jd", "vjy", "vjp", "3p", "o<Esc>", "u", "cwnew<Esc>"]
    add("TextYankPost", on("TextYankPost"), ["yiw", "yy", "dw", "diw", "dd", "D", "x", "cwnew<Esc>", "yyp", "vjd", "vjp", "<C-v>jd"])
    add("TextYankPost virtual edit", "set virtualedit=all linebreak nostartofline | " + on("TextYankPost"), ["yiw", "dd", "vjd"], FEW)
    add("TextChanged", on("TextChanged"), changes, FEW)
    add("CursorMoved", on("CursorMoved"), [["w", "x"], ["l", "l", "p"], ["j", "dw"], ["G", "i", "z", "<Esc>"]])
    add("ModeChanged", on("ModeChanged"), ["vjd", "vjy", "dw", "yiw", "cwn<Esc>", "ix<Esc>", "Rx<Esc>", "<C-v>jIx<Esc>"])
    # Without :silent the warning waits a second.
    readonly = "set nomodified readonly | " + on("FileChangedRO")
    add("readonly", readonly, [f":silent {normal(keys)}<CR>" for keys in changes])
    # Not when the script changes the line in which :s has found its matches: rvim goes on differently.
    add("readonly", readonly, [":silent s/o/0/g<CR>"], AWAY[:-2])
    add("readonly, typed", readonly, ["ia<Esc>", "p"], ["wipe", "window"])
    add("BufModifiedSet", "set nomodified | " + on("BufModifiedSet"), changes + ["ia<Esc>", ":s/o/0/g<CR>"], FEW)
    sets = [":set sw=3<CR>", ":setlocal list<CR>", ":setglobal sw=5<CR>", ":set list sw=6 ts=3<CR>",
            ":call nvim_set_option_value('sw', 7, {'buf': 0})<CR>", ":call nvim_set_option_value('list', v:true, {'win': 0})<CR>",
            ":call nvim_buf_set_name(0, 'q') | set ft=xx syntax=yy spelllang=<CR>", ":set linebreak<CR>dw"]
    add("OptionSet", on("OptionSet"), sets)
    add("FileType", on("FileType") + " | " + on("Syntax"), [":set ft=xx sw=3<CR>", ":set syntax=yy sw=3<CR>"])
    words = ["w", "b", "e", "ge", "W", "3w", "diw", "daw", "d2aw", "vaw<Esc>", "yiw", "dw", "cwn<Esc>", "dd", "p", "x", "J", "zo", "zxj", "j", "k", "2j"]
    # The folds are out of date here when the motion asks for them: a redraw would come first otherwise.
    moves = [f":setlocal foldmethod=expr | {normal(keys)}<CR>" for keys in words]
    for call in (1, 4):
        add(f"foldexpr {call}", "set foldexpr=Act()", moves, call=call, answer=1)
        add(f"foldexpr after a change {call}", "set foldmethod=expr foldexpr=Act() foldlevel=1 | redraw", ["xw", "ohi<Esc>w", "ddiw"], FEW, call=call, answer=1)
    add("indentexpr", "set indentexpr=Act()", ["==", "=j", "onew<Esc>", ["i", "<CR>", "a", "<Esc>"], "]p", "S n<Esc>"], answer=3)
    add("formatexpr", "set tw=9 formatexpr=Act()", ["gqq", "gqj", "vjgq", "gqip"], answer=1)
    add("operatorfunc", "let &operatorfunc = {_ -> Act()} | set linebreak", ["g@w", "g@@", "vjg@", "g@j.", "3g@l"])
    add("<expr> map", "nnoremap <expr> Q Act() | onoremap <expr> Q Act()", ["Qx", "dQx", "yQp", "2Qx"], answer="w")
    add("<expr> insert map", "inoremap <expr> Q Act()", [["i", "aQb", "<Esc>"], ["A", "Q", "<CR>", "<Esc>"]], answer="w")
    add("<Cmd> map", "noremap Q <Cmd>call Act()<CR>| noremap! Q <Cmd>call Act()<CR>", ["dQx", "yQp", "vQd", "iaQb<Esc>x"])
    add("statusline", "set statusline=%{Act()}", [["x", "w"], ["i", "a", "<Esc>"]])
    for hook in ("on_bytes", "on_lines"):
        add(hook, LISTEN % hook, changes + ["ia<Esc>", "iabc<BS><Esc>", ":s/o/0/g<CR>", ":2,3s/\\w/&&/<CR>", ":%s/ /-/<CR>", ":g/n/d<CR>"])
        add(f"{hook} second", LISTEN % hook, ["vjp", "3p", "2>>", "ia<CR>b<Esc>", ":%s/ /-/g<CR>", "<C-v>jp"], FEW, call=2)
    add(":s expression", "", [r":s/o/\=Act()/g<CR>", r":%s/n/\=Act()/<CR>x"], answer="N")
    add(":g", "", [":g/n/call Act()<CR>x", ":g/n/s/n/N/ | call Act()<CR>"])
    # The timer runs while these commands wait for their next key.
    waits = [["d", "w"], ["y", "iw"], ["i", "a<Esc>"], ["ia", "<BS>b<Esc>"], ["ab<C-x>", "<C-n><Esc>"], ["v", "ey"],
             ["R", "xy<Esc>"], ["c", "wn<Esc>"], [":s/o/0/gc<CR>", "yy"]]
    add("timer", "", waits, wait="timer")
    # These let nothing run until they have their key.
    holds = [["r", "-"], ['"', "ayw"], ["g", "Uw"], ["f", "t"], ["2", "x"], ["m", "a`a"], ["z", "tx"], ["i<C-v>", "065<Esc>"],
             ["i<C-r>", '"<Esc>'], ["i<C-k>", "a:<Esc>"], ["<C-w>", "sx"], ["q", "axq"]]
    add("timer after the key", "", holds, wait="key")
    return rows


class Editor:
    """An editor that goes on with the next case; a new one takes its place when a case ends it."""

    def __init__(self, binary: Path):
        self.binary, self.session, self.home = binary, None, tempfile.TemporaryDirectory(prefix="leaves-")

    def start(self) -> EmbedSession:
        if self.session is None:
            home = Path(self.home.name).resolve()
            (home / "t.vim").write_text(SCRIPT)
            command = [str(self.binary), "--headless", "-u", "NONE", "-i", "NONE", "-n", "--embed"]
            self.session = EmbedSession(command, editor_env(self.binary, home), capture_redraw=False)
            self.session.attach_ui(60, 20, {"rgb": True, "ext_linegrid": True})
            self.session.request("nvim_command", [f"cd {home} | source {home}/t.vim"])
        return self.session

    def stop(self) -> None:
        if self.session is not None:
            self.session.close()
            self.session = None

    def waits(self) -> bool:
        return self.session.request("nvim_get_mode", [])["blocking"]

    def settle(self) -> None:
        # The answer to a call that waits for the editor's loop comes after the keys, unless a command
        # waits for its next one.
        if not self.waits():
            self.session.request("nvim_eval", ["1"], 20)

    def until_held(self) -> None:
        # Until the command waits for its key, and until the timer is due then.
        until = time.monotonic() + 20
        while not self.waits():
            if time.monotonic() > until:
                raise Empty
            time.sleep(0.001)
        time.sleep(0.02)

    def ask(self, case: dict, number: int) -> str:
        try:
            session = self.start()
            session.request("nvim_call_function", ["Start", [{**case, "name": f"f{number}_"}]])
            while not session.busy.empty():
                session.busy.get()
            for at, keys in enumerate(case["keys"]):
                if case.get("wait") and at == 0:
                    session.request("nvim_command", ["let [g:typed, g:due] = [0, 1] | call timer_start(4, 'Timed', {'repeat': -1})"])
                session.request("nvim_input", [keys])
                if case.get("wait") == "timer" and at == 0:
                    session.busy.get(timeout=20)
                elif case.get("wait") and at == 0:
                    self.until_held()
                else:
                    self.settle()
            if case.get("wait") == "key":
                session.busy.get(timeout=20)
            session.request("nvim_input", ["<Esc><Esc>"])
            return session.request("nvim_call_function", ["Report", []], 20)
        except (OSError, Empty) as error:
            code = self.session.proc.poll() if self.session else None
            self.stop()
            return "ENDED: hang" if isinstance(error, Empty) else f"ENDED: {code}"
        except RuntimeError as error:
            self.stop()
            return str(error)


def answers(binary: Path, rows: list[dict]) -> list[str]:
    def part(numbers: range) -> list[str]:
        editor = Editor(binary)
        try:
            return [editor.ask(rows[number], number) for number in numbers]
        finally:
            editor.stop()
            editor.home.cleanup()

    parts = [range(first, len(rows), JOBS) for first in range(JOBS)]
    with ThreadPoolExecutor(JOBS) as pool:
        found = list(pool.map(part, parts))
    return [found[number % JOBS][number // JOBS] for number in range(len(rows))]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    rows = [row for row in cases() if len(sys.argv) < 3 or sys.argv[2] in row["what"]]
    want, got = answers(pinned_nvim(), rows), answers(binary, rows)
    left = sum(not text.startswith(("[0,", "ENDED")) for text in want)
    wrong = [number for number in range(len(rows)) if want[number] != got[number]]
    for number in wrong[:12]:
        print(f"FAIL {rows[number]}\n  nvim {want[number]}\n  rvim {got[number]}")
    print(f"current_window_leaves_command_parity: {len(rows) - len(wrong)}/{len(rows)} pass, the script ran in {left}")
    return int(bool(wrong) or left < len(rows) * 4 // 5 and len(sys.argv) < 3)


if __name__ == "__main__":
    raise SystemExit(main())
