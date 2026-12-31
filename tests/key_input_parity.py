#!/usr/bin/env python3
"""The keys that wait to be read behave as in nvim 0.12.6: mappings that replace the keys at the
front of the typeahead, partial mappings and their timeout, `<Cmd>` mappings and their errors, redo
with a count, a register and from an autocommand or a function, recording while keys are replayed,
every mode of `feedkeys()`, nested `:normal`, `inputsave()` and `inputrestore()`, keys that wait
while a script is sourced, and `getchar()`.

A case is a list of steps: a string is a command, a tuple holds keys that are typed. After each step
the text, the cursor, the mode, the registers, `g:log` and the messages are compared.

    key_input_parity.py <editor binary>
"""
from __future__ import annotations

import queue
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

SETUP = """
set nomore noshowmode notimeout ttimeout ttimeoutlen=50 shortmess+=I undolevels=1000
let g:log = []
function! Log(...)
  call add(g:log, a:000)
  return ''
endfunction
function! Redo()
  normal! ix
  normal! .
endfunction
call setline(1, ['one two three', 'four five six', 'seven eight nine', 'ten 10 eleven'])
"""
STATE = (
    "[getline(1, '$'), getcurpos()[1:], mode(1), state(), getreg('a'), getreg('b'), getreg('.'),"
    "reg_recording(), reg_executing(), g:log, v:errmsg, execute('messages')]"
)

LONG = "x" * 300
CASES: list[list] = [
    # Mappings.
    ["nnoremap a ix<Esc>", ("aaa",)],
    ["nmap a bix<Esc>", "nnoremap b w", ("aa",), "normal aa", "normal! aa"],
    ["nmap a ab", ("a",), "normal a"],
    ["nmap x y", "nmap y x", ("x",)],
    ["set maxmapdepth=20 | nmap a b | nmap b a", "call feedkeys('ax', 'mx')"],
    ["inoremap ab [short] | inoremap abc [long]", ("iab",), ("c ab",), (" <Esc>",)],
    ["set timeout timeoutlen=30 | inoremap ab [short] | inoremap abc [long]", ("iab",), "sleep 100m", ("c<Esc>",)],
    ["inoremap <expr> a Log('expr') .. 'A'", ("iaaa<Esc>",)],
    ["inoremap <expr> a repeat('b', 400)", ("ia<Esc>",)],
    ["inoremap <nowait> a N | inoremap ab M", ("iab<Esc>",)],
    ["inoremap <buffer> a B | inoremap a G", ("ia<Esc>",)],
    ["map <Plug>(x) ix<Esc> | nmap a <Plug>(x)", ("a",), "normal a"],
    ["noremap <C-A> ix<Esc> | nnoremap <M-a> iy<Esc>", ("<C-A><M-a>",), 'call feedkeys("\\<C-A>", "tx")'],
    ["set langmap=qw,wq | nnoremap w ix<Esc>", ("qw",)],
    ["nnoremap 한 ix<Esc> | inoremap 글 k", ("한i글한<Esc>",)],
    ["nnoremap <silent> a :echo 1<CR>", ("a",)],
    ["snoremap a x | vnoremap b y", ("vea",), ("gheab<Esc>",)],
    ["set pastetoggle= | set paste | inoremap a b", ("iaa<Esc>",)],
    # <Cmd> mappings.
    ["inoremap a <Cmd>call Log(mode())<CR>", ("ixax<Esc>",)],
    ["nnoremap a <Cmd>call Log(1)", ("a",), "normal a"],
    ["nnoremap a <Cmd>call Log(1)<Cmd>call Log(2)<CR>", ("a",)],
    ["nnoremap a <Cmd>normal! ix<CR>", ("aa",), ("3.",)],
    ["lua vim.keymap.set('i', 'a', function() vim.fn.Log(vim.fn.mode()) end)", ("ixax<Esc>",), ("2.",)],
    # Abbreviations.
    ["iabbrev ab abbreviated", ("iab ab<Esc>",), "normal oab ", ("oxab ab<C-]><Esc>",)],
    ["iabbrev <expr> ab Log('ab') .. 'ab ab'", ("iab ab <Esc>",)],
    ["inoremap x ab | iabbrev ab cd", ("ix x <Esc>",)],
    ["iabbrev ab 0ab^", ("iab <Esc>.",)],
    # Redo.
    [("ihello<Esc>",), ("3.",), ("j.",), ("u.",)],
    [("cwx0<Esc>",), ("w.",), ("3.",)],
    [("i^<C-V>065<C-V>u1234\t0<Esc>",), (".",)],
    ["call setreg('1', 'r1') | call setreg('2', 'r2') | call setreg('3', 'r3')", ('"1p...',)],
    ['let g:n = 0', ('"=Log("e")..42<CR>p',), ("..",)],
    [("ved",), ("j.",), ("viwrz",), ("w.",)],
    [("2dd",), ("u3.",), ("p.",)],
    [("oab<Esc>",), ("2.",), ("A<C-O>x!<Esc>",), (".",)],
    [("3ix<Esc>",), (".",), ("5.",)],
    [("Rab<Esc>",), ("w2.",)],
    [("gUiw",), ("w.",), (":s/e/E/<CR>",), ("j&.",)],
    ["autocmd CursorMoved * normal! \"_yl", ("ix<Esc>",), ("j.",), ("k.",)],
    ["autocmd InsertLeave * normal! Ay", ("ix<Esc>",), ("j.",)],
    ["autocmd TextChanged * call Log(getline(1))", ("x",), ("..",)],
    [("cwabc<Esc>",), "call Redo()", ("w.",)],
    [("iab<Esc>",), ("ox<C-A><Esc>",), ("i<C-@>",), ("j.",)],
    [("ix<C-R>=Redo()<CR>y<Esc>",), (".",)],
    ["set cpoptions+=y", ("yiw",), ("w.",)],
    [("ia<C-C>",), ("j.",)],
    [("d<Esc>",), (".",)],
    # Recording.
    [("qaixy<Esc>jq",), ("@a",), ("2@a",), ("@@",)],
    ["nnoremap Q ix<Esc>", ("qaQjQq",), ("@a",)],
    [("qaixy<Esc>q",), ("qb@ajq",), ("@b",)],
    [("qaix<Esc>",), ("qAjiy<Esc>q",), ("q",)],
    [("qai<C-V><Esc>한<Left>x<F5><Esc>q",), ("j@a",)],
    [("qaq",), ("qaoz<Esc>@aq",), "let @a = 'iq' .. \"\\<Esc>\"", ("3@a",)],
    [("qacwx<C-O>q",), ("<Esc>",)],
    ["call feedkeys('qaix' .. \"\\<Esc>\" .. 'q', 'x')", ("@a",)],
    ["let @a = 'jjjjjjjjjjix'", ("@a",)],
    ["let @a = \"ix\\<Esc>\"", ("200@a",)],
    ["let @a = ':call Log(1)' | let @b = \"\\\\ continued\\nnormal! ix\"", (":@a<CR>",), (":@b<CR>",)],
    [("ix<Esc>",), ("0@.",), ("@:",), ("@z",)],
    # feedkeys().
    *[[f"nnoremap a ix<Esc>", f"call feedkeys('aa', '{mode}')", ("j",)] for mode in ("", "n", "m", "t", "i", "L", "x", "nx", "mx", "tx", "xt!", "x!", "ix", "ti")],
    ["call feedkeys('ix' .. \"\\<Esc>\", 'x!') | call Log(mode())", (".",)],
    ["call feedkeys('l') | call feedkeys('x', 'i') | call feedkeys('ihe') | call Log(getline(1))", ("<Esc>",)],
    [f"call feedkeys('i{LONG}', 'n') | call feedkeys('oy' .. \"\\<Esc>\", 'n')", (".",)],
    ["call feedkeys(':call Log(1)' .. \"\\r\" .. 'x', 'n') | call feedkeys('j', 'x')"],
    ["call feedkeys(\"\\<Cmd>call Log(1)\\<CR>\", 'x') | call feedkeys(\"\\<Plug>\", 'x')"],
    # :normal.
    ["nnoremap a :normal! ix<CR>", "normal aaj", "normal! :normal ix\rj"],
    ["normal! i" + LONG, ".normal! 3x", "2,3normal! Ay", "normal! ."],
    ["normal! 2", "normal ix", "normal! :", "normal! d", "normal! \"a"],
    ["function! F(n)\nif a:n > 0\nexe 'normal! i' .. a:n\nexe 'normal! :call F(' .. (a:n - 1) .. \")\\r\"\nendif\nendfunction", "call F(5)", ("j.",)],
    ["set maxfuncdepth=30 | nnoremap a :normal a<CR>", "silent! normal a"],
    ["call feedkeys('ix') | normal! ly", ("<Esc>",)],
    # inputsave() and inputrestore(), input().
    ["call feedkeys('ab' .. \"\\r\", 'n') | call inputsave() | call Log(getchar(1)) | call inputrestore() | call Log(input(''))"],
    ["call inputsave() | call feedkeys('dd') | call inputsave() | call feedkeys('x') | call inputrestore() | call inputrestore()", ("j",)],
    ["set verbose=2 | call Log(inputrestore()) | set verbose=0"],
    ["let g:in = 1", "call feedkeys('two' .. \"\\r\", 't') | call Log(input('? ', 'one '))"],
    ["call feedkeys(\"y\", 't') | call Log(confirm('?', \"&Yes\\n&No\"))"],
    # getchar() and what is given back.
    ["call feedkeys(\"a\\<F2>한\\<C-Left>\", 't') | for i in range(5) | call Log(getchar(0)) | call Log(getcharmod()) | endfor"],
    ["call feedkeys(\"a\\<F2>한\", 't') | call Log(getchar(1)) | call Log(getcharstr()) | call Log(getcharstr(-1, #{simplify: 0})) | call Log(getchar(0, #{number: 0}))"],
    ["call Log(getchar(0)) | call Log(getcharstr(0)) | call Log(getchar(1))"],
    ["call getcharstr(0, #{number: 1})", "call getchar(0, #{cursor: 'x'})", "call getchar(0, 1)", "call getchar('a')"],
    ["nnoremap <expr> a Log(getcharstr()) .. 'l'", ("axay",)],
    [("i<C-V>x41<C-V>o101<C-V>u한<C-K>a:<Esc>",), (".",)],
    [("2d2w",), ("<C-V>jlrx",), ("gvy",), ('"bP',)],
    # Typeahead of a script and of events.
    ["call writefile(['call feedkeys(\"ix\")', 'call feedkeys(\"y\", \"i\")', 'normal! l', 'call Log(getline(1))'], g:dir .. '/a.vim') | exe 'source' g:dir .. '/a.vim'", ("<Esc>",)],
    ["call writefile(['jix' .. nr2char(27), 'j.'], g:dir .. '/keys') | exe 'source!' g:dir .. '/keys'", (".",)],
    ["call writefile(['ix' .. nr2char(27) .. ':normal! jiy', 'k.'], g:dir .. '/keys') | exe 'source!' g:dir .. '/keys'"],
    ["autocmd InsertEnter * call feedkeys('z', 'n')", ("ix",), ("<Esc>",)],
    ["exe 'source!' g:dir .. '/missing'"],
    # Paste goes in the redo text and the register.
    ["call nvim_paste('one\\ntwo', v:true, -1)", (".",)],
    [("qa",), "call nvim_paste('0^a', v:true, -1)", ("q",), ("@a",)],
    [("i",), "call nvim_paste('p1', v:true, 1) | call nvim_paste('p2', v:true, 3)", ("<Esc>",), (".",)],
    # Keys that are read without mappings, and the first key after them, which is mapped again.
    ["inoremap a X | inoremap : Y", ("i<C-K>a:a<Esc>",)],
    ["inoremap a X", ("i<C-K><Esc>a<Esc>",)],
    ["inoremap a X", ("i<C-K><F2>a<Esc>",)],
    ["cnoremap a X | cnoremap : Y", (":let g:log += ['<C-K>a:a']<CR>",)],
    ["nnoremap a ix | nnoremap : iy", ("r<C-K>a:a<Esc>",)],
    ["snoremap a x | vnoremap a y | inoremap a z | let @a = 'reg'", ("gh<C-R>aqa<Esc>",)],
    ["snoremap a x | inoremap a z", ("gh<C-R>!qa<Esc>",)],
]


def run(binary: Path, cases: list[list]) -> list:
    result = []
    for case in cases:
        with tempfile.TemporaryDirectory() as home:
            editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), True)
            try:
                editor.attach_ui(80, 20, {"rgb": True, "ext_linegrid": True})
                editor.request("nvim_set_var", ["dir", home])
                editor.request("nvim_exec2", [SETUP, {}])
                steps = []
                for step in case:
                    error = None
                    try:
                        if isinstance(step, tuple):
                            editor.request("nvim_input", step)
                        else:
                            editor.request("nvim_command", [step])
                    except RuntimeError as caught:
                        error = str(caught)
                    except queue.Empty:
                        # The command waits for a key that never comes.
                        steps.append("waits")
                        break
                    # Answered when all keys that can be read are read.
                    blocked = editor.request("nvim_get_mode", [])
                    state = None if blocked["blocking"] else editor.request("nvim_eval", [STATE])
                    steps.append([error, blocked, state])
                result.append(repr(steps).replace(home, "HOME"))
            finally:
                editor.close()
    return result


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binaries = [Path(sys.argv[1]).resolve(), Path(oracle_path())]
    parts = [CASES[start::4] for start in range(4)]
    with ThreadPoolExecutor(8) as pool:
        runs = [[pool.submit(run, binary, part) for part in parts] for binary in binaries]
        (ours, theirs) = [[job.result() for job in jobs] for jobs in runs]
    failed = 0
    for part, mine, expected in zip(parts, ours, theirs):
        for case, got, want in zip(part, mine, expected):
            if got != want:
                failed += 1
                print(f"FAIL {case!r:.300}\n  editor {got:.1500}\n  nvim   {want:.1500}")
    print(f"key_input_parity: {len(CASES) - failed} of {len(CASES)} cases equal")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
