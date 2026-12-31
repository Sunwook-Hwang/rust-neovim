#!/usr/bin/env python3
"""Text and highlight group of every part of the listing commands (pinned nvim 0.12.6).

Messages are taken with ext_messages, where each part of a message carries its highlight id, and
compared by group name.
"""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from _editor_env import without_time

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SETUP = r"""
let g:loaded_clipboard_provider = 1
set noswapfile hidden shortmess-=I
call writefile(['needle one', "\ttab two", 'needle three'], 'a.txt')
call writefile(['other', 'needle b'], 'b.txt')
call writefile(["first\ta.txt\t1", "first\tb.txt\t2", "kindless\ta.txt\t1;\"\tkind:\tfile:", "kindless\tb.txt\t2;\"\tkind:", "second\ta.txt\t/^needle three$/;\"\tf"], 'tags')
edit a.txt
exe "normal! Ax\<Esc>maggmb"
normal! Gx
edit b.txt
exe "normal! Gix\<Esc>mBgg"
buffer a.txt
normal! gg
normal! G
let @a = "text\<C-A>\n"
nnoremap <silent> <expr> <Space>x 1
inoremap <buffer> <F2> <Cmd>echo 1<CR>
nnoremap <Space>l <Cmd>lua print(1)<CR>
command -nargs=1 -bang Foo echo <args>
command -buffer -range=% -complete=file -nargs=* Bar echo 1
augroup grp
  autocmd BufNew *.x echo 1
  autocmd User <buffer> ++once echo 2
augroup END
abbreviate teh the
function! Func(a, ...) abort
  return 1
endfunc
highlight Mine guifg=#112233 gui=bold ctermfg=3
highlight link Other Mine
sign define sg text=>> texthl=Error linehl=Mine
exe 'sign place 3 line=2 name=sg buffer=' . bufnr()
syntax on
syntax keyword Mine foo contained
syntax region Mine start=/x/ end=/y/ contains=NONE
let g:dict = {'a': [1, 2.5]}
call histadd('/', 'pattern')
call histadd(':', 'echo 1')
menu File.Open :edit<CR>
call setqflist([{'filename': 'a.txt', 'lnum': 2, 'col': 1, 'text': 'msg', 'type': 'E', 'nr': 3}, {'filename': 'b.txt', 'lnum': 1, 'text': 'two', 'type': 'W'}, {'text': 'no file'}])
call setloclist(0, [], ' ', {'title': 'locs', 'items': [{'bufnr': 1, 'lnum': 1, 'text': 'loc'}]})
tag second
"""

COMMANDS = [
    "marks", "marks ab", "jumps", "changes", "registers", "registers a", "display", "ls", "ls!", "buffers",
    "files", "tags", "tselect first", "tselect kindless", "tselect /^$", "history", "history /", "undolist", "map", "nmap <Space>", "imap", "abbreviate",
    "command", "command Foo", "autocmd grp", "autocmd BufNew", "augroup", "function", "function Func", "highlight Mine",
    "highlight Other", "highlight Error", "sign list", "sign place", "syntax list Mine", "syntax", "let g:dict",
    "number", "%number", "%#", "%list", "print", "%print", "z", "=", "clist", "llist", "chistory", "lhistory",
    "set", "set tabstop?", "set list?", "setlocal", "set nolist?", "verbose set tabstop?", "verbose map <Space>x",
    "verbose command Foo", "verbose autocmd grp", "verbose highlight Mine", "args", "pwd", "file", "digraphs",
    "menu File", "ilist needle", "dlist needle", "isearch /needle/", "ilist /needle/", "global/needle/#",
    "echo 'x'", "echomsg 'y'", "echohl Error | echo 'z' | echohl None", "echoerr 'bad'", "nosuch", "messages",
    "mark", "unlet nosuch", "s/nosuch/x/", "%s/needle/x/n", "ascii", "tabs", "language", "sleep 1m", "undo 99",
    "marks Z", "tag nosuch", "help nosuch", "find nosuch", "browse oldfiles", "oldfiles", "compiler", "profile", "spellinfo",
    "delmarks a | marks", "clearjumps | jumps", "filter /a/ marks", "filter /needle/ registers", "2match",
]

SCRIPT = r"""
local events = {}
local ns = vim.api.nvim_create_namespace('listing')
local function name(id) return id == 0 and '' or vim.fn.synIDattr(id, 'name') end
local out = {}
local log
vim.ui_attach(ns, { ext_messages = true }, function(event, ...)
  if not log then return end
  if event == 'msg_show' then
    local kind, content = ...
    local parts = {}
    for _, chunk in ipairs(content) do parts[#parts + 1] = { chunk[2], chunk[3] } end
    log[#log + 1] = { kind, parts }
  end
end)
for _, command in ipairs(vim.json.decode(vim.env.COMMANDS)) do
  log = {}
  vim.v.errmsg = ''
  vim.api.nvim_input('<CR>') -- answers the prompt of :tselect
  pcall(vim.api.nvim_exec2, command, {})
  for _ = 1, 3 do
    vim.cmd.redraw()
    vim.wait(1)
  end
  local seen = log
  log = nil
  for _, message in ipairs(seen) do
    for _, part in ipairs(message[2]) do part[2] = name(part[2]) end
  end
  out[#out + 1] = { command, seen, vim.v.errmsg }
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path, home: Path) -> list:
    home.mkdir()
    (home / "setup.vim").write_text(SETUP)
    (home / "case.lua").write_text(SCRIPT)
    out = home / "out.json"
    env = dict(os.environ, OUT=str(out), HOME=str(home), COMMANDS=json.dumps(COMMANDS), NVIM_LOG_FILE=os.devnull)
    env.pop("VIMRUNTIME", None)
    if binary != ORACLE:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless", "-S", "setup.vim", "-S", "case.lua"],
        cwd=home, env=env, stdin=subprocess.DEVNULL, stderr=open(home / "err.txt", "w"),
        stdout=subprocess.DEVNULL, timeout=60,
    )
    if not out.is_file():
        return [["no result", proc.returncode, (home / "err.txt").read_text()[-600:]]]
    text = without_time(out.read_text())
    for path, mark in ((str(home), "<home>"), (str(ROOT / "runtime"), "<runtime>"),
                       (str(ORACLE.parents[1] / "share/nvim/runtime"), "<runtime>")):
        text = text.replace(json.dumps(path)[1:-1].replace("/", "\\/"), mark).replace(path, mark)
    return json.loads(re.sub(r"(v:starttime +#|<Lua )\d+", r"\1N", text))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    if not ORACLE.is_file():
        print(f"FAIL: nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="listing-") as tmp:
        root = Path(tmp).resolve()
        got = run(binary, root / "rvim")
        want = run(ORACLE, root / "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if bad or len(got) != len(want):
        print(f"[FAIL] {len(bad)} of {len(want)} commands differ")
        for g, w in bad:
            print(f":{w[0]}\n  rvim {str(g[1:])[:500]}\n  nvim {str(w[1:])[:500]}")
        return 1
    print(f"listing_highlight_parity: {len(want)}/{len(want)} commands match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
