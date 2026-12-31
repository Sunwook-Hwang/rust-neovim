"""List commands draw every column in the highlight group nvim 0.12.6 uses (#170).

`:marks`, `:jumps` and `:changes` drew the line text dim (NonText) instead of Directory: a
crate-local copy of a builtin highlight id had the wrong number. This runs each list command with
`ext_messages` attached and compares the (group, text) chunks with nvim, and checks every `HLF_*`
constant in the Rust sources against the ids of nvim's highlight_defs.h.

Usage: list_command_highlight_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import without_time
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

# `hlf_T` of nvim 0.12.6, in order, from id 0.
HLF = """NONE 8 EOB TERM AT D E I L LC M CM N LNA LNB CLN CLS CLF R S SNC C VSP T V VNC W WM FL FC ADD
CHD DED TXD TXA SC CONCEAL SPB SPC SPR SPL PNI PSI PMNI PMSI PNK PSK PNX PSX PSB PST PBR TP TPS TPF
CUC CUL MC QFL 0 INACTIVE MSGSEP NFLOAT MSG BORDER WBR WBRNC CU BTITLE BFOOTER TS TSNC SE SO OK PRE
COUNT""".split()

SETUP = r"""
set nomore noswapfile
call writefile(['one hello', 'two', 'three foo', 'four'], 'a.txt')
call writefile(['b one', 'foo b', '#define foo 1', 'foo bar foo'], 'b.txt')
call writefile(["foo\ta.txt\t/three/;\"\tf\tline:3\tclass:Bar", "foo\tb.txt\t1;\"\tv"], 'tags')
edit a.txt
normal! ma
normal! 3GmB
call setline(2, 'two changed')
normal! G
silent edit! b.txt
normal! GmCgg
call setline(1, 'b changed')
normal! G
normal! x
normal! ggyyj"ayw
let @q = "ctrl\x01x\<Esc>y\nz"
nnoremap <silent> <buffer> zx :echo<CR>
nnoremap <expr> zy 1
nmap <Space>q <Nop>
iabbrev teh the
command! -nargs=* -bang -range=% Zfoo echo <CR>
augroup Zg | autocmd BufRead,BufNewFile *.zz echo 1 | augroup END
call sign_define('sg', {'text': '>>', 'texthl': 'Error', 'linehl': 'Search'})
sign place 3 line=1 name=sg buffer=1
menu Zmenu.One.Sub :echo 1<CR>
nnoremenu <silent> Zmenu.Two<Tab>acc <Nop>
hi Zhi ctermfg=red guifg=#010203 gui=bold,italic
hi link Zlnk Zhi
hi Zclr NONE
syntax keyword Zkw abc contained nextgroup=Zkw skipwhite
syntax region Zr matchgroup=Error start=/{/ skip=/x/ end=/}/ contains=ALLBUT,Zkw oneline
syntax cluster Zc contains=Zkw
call setqflist([{'filename': 'a.txt', 'lnum': 1, 'col': 2, 'text': 'qf one', 'type': 'E', 'nr': 3}, {'text': 'plain'}])
call setloclist(0, [{'filename': 'b.txt', 'lnum': 2, 'text': 'loc'}])
let g:Zd = {'a': [1, 'x'], 'b': 1.5}
function! Zfn(a, ...) range abort dict
  return 1
endfunction
breakadd func 1 Zfn
call histadd('cmd', 'hist one')
"""

COMMANDS = [
    "marks", "marks aB", "jumps", "changes", "registers", "registers aq", "ls", "ls!", "undolist", "tags",
    "tselect foo", "digraphs", "digraphs!", "highlight Zhi", "highlight Zlnk", "highlight Zclr", "nmap z",
    "nmap <Space>", "nmap <buffer>", "abbreviate", "command Zf", "autocmd Zg", "sign list", "sign place",
    "menu Zmenu", "syntax list", "syntax list Zr", "clist", "clist!", "llist", "chistory", "args", "let g:Zd",
    "function Zfn", "breaklist", "history cmd", "set ts? list?", "tabs", "print", "number", "list", "1,2#",
    "ilist foo", "dlist foo", "filter /one/ clist", "filter /four/ marks",
]

# `"*` and `"+` are listed only when there is a clipboard provider. The real one shows whatever the
# machine's clipboard holds, so the test brings its own; the second run has none.
FAKE_CLIPBOARD = r"""
let g:clipboard = {'name': 'fake', 'cache_enabled': 0,
  \ 'copy': {'+': {lines, type -> 0}, '*': {lines, type -> 0}},
  \ 'paste': {'+': {-> [['clip plus'], 'v']}, '*': {-> [["clip\x01star", 'second', ''], 'V']}}}
"""
NO_CLIPBOARD = "let g:loaded_clipboard_provider = 0\n"
REGISTER_COMMANDS = ["registers", "registers *", "registers +a", "display *+"]

PROBE = r"""
vim.o.columns = 200
vim.cmd.source('setup.vim')
local chunks = {}
vim.ui_attach(vim.api.nvim_create_namespace('probe'), { ext_messages = true }, function(event, kind, content)
  if event == 'msg_show' then
    chunks[#chunks + 1] = { 0, 'kind ' .. kind }
    for _, chunk in ipairs(content) do
      chunks[#chunks + 1] = { chunk[3], chunk[2] }
    end
  end
end)
-- A message may be delivered after the next command starts, so the echoes mark the order.
for _, command in ipairs(vim.json.decode(io.open('commands.json'):read('a'))) do
  vim.cmd.echo(vim.fn.string('== ' .. command))
  if command:match('^tselect') then
    vim.api.nvim_input('<CR>') -- answers the prompt
  end
  local ok, err = pcall(vim.cmd, command)
  if not ok then
    vim.cmd.echo(vim.fn.string(err))
  end
  vim.cmd.redraw()
end
vim.cmd.echo("'== end'")
vim.cmd.redraw()
vim.wait(20)
for _, chunk in ipairs(chunks) do
  chunk[1] = chunk[1] == 0 and '' or vim.fn.synIDattr(chunk[1], 'name')
end
io.open('out.json', 'w'):write(vim.json.encode(chunks))
vim.cmd('qa!')
"""


def probe(binary: Path, clipboard: str, commands: list[str], runtime: Path | None = None) -> dict[str, list]:
    with tempfile.TemporaryDirectory(prefix="list-hl-") as raw:
        directory = Path(raw).resolve()
        (directory / "setup.vim").write_text(clipboard + SETUP)
        (directory / "commands.json").write_text(json.dumps(commands))
        (directory / "probe.lua").write_text(PROBE)
        env = {k: v for k, v in os.environ.items() if k not in ("VIM", "VIMRUNTIME")}
        env |= {f"XDG_{name}_HOME": str(directory / name) for name in ("STATE", "DATA", "CACHE", "CONFIG")}
        if runtime:  # a build tree holds only part of it, without the clipboard provider
            env["VIMRUNTIME"] = str(runtime)
        run = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-S", "probe.lua"],
            cwd=directory, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
        )
        out = directory / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: no result, exit {run.returncode}: {run.stderr.decode(errors='replace')[-800:]}")
        text = out.read_text(errors="surrogateescape").replace("\\/", "/").replace(str(directory), "TMP")
        text = without_time(text)
        return by_command(json.loads(text))


def wrong_ids() -> list[str]:
    wrong = []
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        for name, value in re.findall(r"\bconst HLF_(\w+): \w+ = (\d+);", path.read_text()):
            if name in HLF and HLF.index(name) != int(value):
                wrong.append(f"{path.relative_to(ROOT)}: HLF_{name} is {HLF.index(name)}, not {value}")
    return wrong


def by_command(chunks: list) -> dict[str, list]:
    listed, command = {}, ""
    for group, text in chunks:
        if text.startswith("== "):
            command = text[3:]
        listed.setdefault(command, []).append([group, text])
    return listed


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    failures = wrong_ids()
    for name, clipboard, commands in (
        ("fake clipboard", FAKE_CLIPBOARD, COMMANDS + REGISTER_COMMANDS[1:]),
        ("no clipboard", NO_CLIPBOARD, REGISTER_COMMANDS),
    ):
        actual = probe(binary, clipboard, commands, ROOT / "runtime")
        listed = "".join(text for _, text in actual.get("registers", []))
        for row in ('"*   clip', '"+   clip plus'):
            if (row in listed) != (clipboard == FAKE_CLIPBOARD):
                failures.append(f"{name}: :registers: {row!r} is {'' if row in listed else 'not '}listed: {listed!r:.300}")
        for command in {"marks", "jumps", "changes"} & set(commands):
            if ["Directory", "oo bar foo"] not in actual.get(command, []):
                failures.append(f":{command}: the line text is not in Directory: {actual.get(command)!r:.300}")
        if not ORACLE.is_file():
            continue
        expected = probe(ORACLE, clipboard, commands)
        if list(actual) != list(expected) or len(expected) < len(commands):
            failures.append(f"{name}: commands seen: {list(actual)}, nvim {list(expected)}")
        for command, want in expected.items():
            got = actual.get(command, [])
            if got != want:
                at = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
                failures.append(f"{name}: :{command}: chunk {at}: got {got[at:at + 1]!r:.300}, nvim {want[at:at + 1]!r:.300}")
    for failure in failures:
        print(f"FAIL {failure}")
    if not failures:
        print(f"list_command_highlight_parity: {len(COMMANDS)} commands, the clipboard rows and the HLF ids match nvim 0.12.6")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
