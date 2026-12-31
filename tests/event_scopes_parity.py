#!/usr/bin/env python3
"""v:event of an event inside another one, against nvim 0.12.6.

Each case logs v:event before and after an inner event, keeps it, or changes it in the callback. See
dict_typed_reads_parity.py for how a case runs.
usage: event_scopes_parity.py [binary]
"""

import json

from dict_typed_reads_parity import compare

# `Log()` notes the event and v:event; `Nest()` starts a `:cd` and a yank inside, then looks again.
SETUP = """autocmd!
let g:seen = []
unlet! g:x g:in g:kept g:copy
let g:here = getcwd()
call mkdir('sub', 'p')
call setline(1, ['one two', 'three', 'four'])
func! Log(name)
let g:seen += [[a:name, substitute(string(v:event), g:here, 'HERE', 'g')]]
endfunc
func! Nest(name)
call Log(a:name)
noautocmd let g:in = get(g:, 'in', 0) + 1
if g:in == 1
execute 'cd' g:here .. '/sub'
execute 'cd' g:here
silent normal! gg"ayw
endif
let g:in -= 1
call garbagecollect()
call Log(a:name . ' again')
endfunc
autocmd DirChangedPre * ++nested call Log('pre')
autocmd DirChanged * ++nested call Log('dir')
"""
YANK = "autocmd TextYankPost * ++nested call Nest('yank')\n"
KEYS = "try\ncall feedkeys({}, 'tx')\ncatch\nlet g:seen += [v:exception]\nendtry"


def script(setup: str) -> str:
    """The lines of a case. A command that takes all that follows, also a next line, gets its own."""
    lines = (SETUP + setup).split("\n")
    return "\n".join("execute " + json.dumps(line) if line.startswith(("autocmd", "silent", "lua")) else line for line in lines)


CASES = [(call, "{}", script(setup)) for call, setup in [
    ("[g:seen, v:event]", YANK + "silent normal! ggyy"),
    ("[g:seen, v:event]", YANK + "silent normal! gg\"bdw"),
    ("[g:seen, v:event]", "autocmd DirChanged * ++nested call Nest('dir')\ncd sub\ncd .."),
    ("[g:seen, v:event]", "autocmd ModeChanged * ++nested call Nest('mode')\n" + KEYS.format('"v\\<Esc>"')),
    ("[g:seen, v:event]", "autocmd RecordingLeave * ++nested call Nest('rec')\n" + KEYS.format('"qaxq"')),
    ("[g:seen, v:event]", "autocmd CmdlineEnter,CmdlineChanged,CmdlineLeave * ++nested call Nest('cmd')\n" + KEYS.format('":let g:x = 1\\<CR>"')),
    # 'abort' may be changed, the other keys may not.
    ("[g:seen, get(g:, 'x')]", "autocmd CmdlineLeave * let v:event.abort = v:true\n" + KEYS.format('":let g:x = 1\\<CR>"')),
    ("[g:seen, get(g:, 'x')]", "autocmd CmdlineLeave * let v:event.abort = 0\n" + KEYS.format('":let g:x = 1\\<Esc>"')),
    ("[g:seen, get(g:, 'x')]", "autocmd CmdlineLeave * let v:event.abort = 'a'\n" + KEYS.format('":let g:x = 1\\<CR>"')),
    ("[g:seen, get(g:, 'x')]", "autocmd CmdlineLeave * let v:event.abort = [1]\n" + KEYS.format('":let g:x = 1\\<CR>"')),
    ("[g:seen, get(g:, 'x')]", "autocmd CmdlineLeave * unlet v:event.abort\n" + KEYS.format('":let g:x = 1\\<CR>"')),
    ("[g:seen, get(g:, 'x')]", "autocmd CmdlineLeave * throw 'no'\n" + KEYS.format('":let g:x = 1\\<CR>"')),
    ("g:seen", "autocmd TextYankPost * try | let v:event.regname = 'x' | catch | let g:seen += [v:exception] | endtry\nsilent! normal! yy"),
    ("g:seen", "autocmd TextYankPost * try | let v:event = {} | catch | let g:seen += [v:exception] | endtry\nsilent! normal! yy"),
    ("g:seen", "autocmd TextYankPost * let v:event.more = 1 | call Log('more')\nsilent! normal! yy"),
    # The script keeps the dictionary, which is empty after the event.
    ("[g:kept, g:copy, g:kept is v:event]", "autocmd TextYankPost * let g:kept = v:event | let g:copy = deepcopy(v:event)\nsilent normal! yy\ncall garbagecollect()"),
    ("[g:seen, v:event]", "autocmd TextYankPost * throw 'no'\ntry\nsilent normal! yy\ncatch\nlet g:seen += [v:exception]\nendtry"),
    # Completion, terminals and channels.
    ("[g:seen, v:event]", "autocmd CompleteChanged,CompleteDone * ++nested call Nest('compl')\nset completeopt=menuone\n" + KEYS.format('"othr\\<C-N>\\<C-Y>\\<Esc>"')),
    ("[len(g:seen) > 1, v:event]", "autocmd TermClose * ++nested call Nest('term')\nenew!\ncall jobwait([termopen('exit 3')])\nlua vim.wait(1000, function() return #vim.g.seen > 1 end)"),
    ("[len(g:seen) > 1, v:event]", "autocmd ChanInfo,ChanOpen * ++nested call Nest('chan')\nlet g:j = jobstart(['cat'])\nlua vim.wait(1000, function() return #vim.g.seen > 1 end)\ncall jobstop(g:j)"),
    ("[g:seen, v:event]", "autocmd DiagnosticChanged,User * ++nested call Nest('user')\ndoautocmd User X"),
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
