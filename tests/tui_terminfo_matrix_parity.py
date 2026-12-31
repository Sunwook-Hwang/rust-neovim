#!/usr/bin/env python3
"""The TUI knows a terminal exactly as nvim 0.12.6 does (#533, #540).

For every TERM x COLORTERM below both editors run in a pty; compared are
- where the terminal's description comes from (`term_name` of the UI: the database or a builtin one),
- the escape sequences that style each highlighted word (colours, underline kinds, italic, reverse, ...),
- which other control sequences are sent at all (modes, cursor shapes, queries),
- the key every function/cursor/modifier key sequence is read as, and that a mapping on it runs.
A second table checks the search order of the terminfo directories, the built-in descriptions, and what `-V3`
reports on the description in use: every capability and key string.
usage: tui_terminfo_matrix_parity.py <editor>; the oracle comes from tests/_editor_env.py
"""
import json
import os
import re
import select
import shutil
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _pty_process import PtyProcess

ROOT = Path(__file__).resolve().parents[1]
VT100 = ROOT / 'tests/fixtures/terminfo/vt100'
TERMS = ['xterm-256color', 'xterm', 'tmux-256color', 'tmux', 'screen-256color', 'screen', 'alacritty', 'foot',
         'xterm-kitty', 'xterm-ghostty', 'wezterm', 'st-256color', 'rxvt-unicode-256color', 'konsole-256color',
         'iterm2', 'vte-256color', 'linux', 'putty-256color', 'ansi', 'dumb', 'no-such-terminal']
COLOR = [{}, {'COLORTERM': 'truecolor'}]
STYLES = ['bold', 'italic', 'reverse', 'standout', 'underline', 'undercurl', 'underdouble', 'underdotted',
          'underdashed', 'strikethrough', 'altfont', 'nocombine', 'dim', 'blink', 'conceal', 'overline']
SCRIPT = r'''
local styles = vim.json.decode([==[%s]==])
local words, specs = {}, {}
for _, s in ipairs(styles) do
  specs[#specs + 1] = { [s] = true }
  specs[#specs + 1] = { [s] = true, fg = 0x123456, bg = 0xabcdef, sp = 0xff8800, ctermfg = 3, ctermbg = 200 }
end
local groups = { 'ErrorMsg', 'WarningMsg', 'Visual', 'Search', 'SpellBad', 'DiagnosticUnderlineError', 'Comment', 'Todo' }
for i = 1, #specs + #groups do words[i] = ('W%%02dW'):format(i) end
local lines = {}
for i = 1, #words, 8 do lines[#lines + 1] = table.concat(words, ' ', i, math.min(i + 7, #words)) end
vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
local ns = vim.api.nvim_create_namespace('t')
for i = 1, #words do
  local group = groups[i - #specs]
  if not group then
    group = 'T' .. i
    pcall(vim.api.nvim_set_hl, 0, group, specs[i])
  end
  local col = (i - 1) %% 8 * 5
  vim.api.nvim_buf_set_extmark(0, ns, math.floor((i - 1) / 8), col, { end_col = col + 4, hl_group = group })
end
local dir, keys = vim.env.HOME, {}
vim.o.timeout = false
-- Every cell of this word changes with the mode, so it tells when a mode has reached the screen.
vim.o.laststatus = 2
vim.o.statusline = "%%{repeat(mode(), 20)}"
vim.api.nvim_create_autocmd('UIEnter', { once = true, callback = function() vim.schedule(function()
  local ui = vim.api.nvim_list_uis()[1]
  vim.fn.writefile({ vim.json.encode({ name = ui.term_name, colors = ui.term_colors, tgc = vim.o.termguicolors }) }, dir .. '/ui.tmp')
  vim.uv.fs_rename(dir .. '/ui.tmp', dir .. '/ui')
end) end })
for _, k in ipairs({ '<S-F3>', '<C-F5>', '<M-F1>', '<S-Up>', '<C-Left>', '<S-Tab>', '<Home>', '<Del>' }) do
  vim.keymap.set('n', k, function() keys[#keys + 1] = 'ran ' .. k end)
end
-- <F1> with any modifier opens the help window; the debug layout has no help tags.
for _, m in ipairs({ '', 'S-', 'M-', 'C-', 'S-M-', 'S-C-', 'M-C-', 'S-M-C-', 'D-', 'T-' }) do
  if m ~= 'M-' then vim.keymap.set({ 'n', 'i', 'x', 's', 'o', 'c' }, '<' .. m .. 'F1>', '<Nop>') end
end
vim.on_key(function(_, typed)
  if typed == '' then return end
  if typed == 'Z' then
    vim.fn.writefile({ vim.json.encode(keys) }, dir .. '/keys.tmp')
    vim.uv.fs_rename(dir .. '/keys.tmp', dir .. '/keys')
    return ''
  end
  keys[#keys + 1] = vim.api.nvim_get_mode().mode .. ' ' .. vim.fn.keytrans(typed)
end)
'''


def key_sequences():
    out = [b'\x1bO' + bytes([c]) for c in b'PQRSABCDHFM'] + [b'\x1b[' + bytes([c]) for c in b'ABCDHFZ']
    out += [b'\x1b[%d~' % n for n in range(1, 35)]
    for m in (2, 3, 4, 5, 6, 7, 8, 9):
        out += [b'\x1b[1;%d%c' % (m, c) for c in b'PQRSABCDHF']
        out += [b'\x1b[%d;%d~' % (n, m) for n in (2, 3, 5, 6, 15, 17, 18, 19, 20, 21, 23, 24)]
    out += [b'\x1b[[' + bytes([c]) for c in b'ABCDE'] + [b'\x1b[2$', b'\x1b[7^', b'\x1b[a', b'\x1bOa', b'\x7f', b'\x08']
    return out


# What a terminal answers: primary attributes, the background colour, "device ready". An editor
# that waits in vain for the last one prints E1568, and its hit-enter prompt can hide the screen.
ANSWERS = {b'\x1b[c': b'\x1b[?62;22c', b'\x1b]11;?\x07': b'\x1b]11;rgb:0000/0000/0000\x07', b'\x1b[5n': b'\x1b[0n'}
QUERY = re.compile(b'|'.join(map(re.escape, ANSWERS)))


REPORT = re.compile(rb'--- Terminal info ---.*?\n}}}', re.S)


def run(binary, term, extra, keys=True):
    home = Path(tempfile.mkdtemp(prefix='tui-matrix-')).resolve()
    (home / 's.lua').write_text(SCRIPT % json.dumps(STYLES))
    env = editor_env(binary, home, LANG='en_US.UTF-8', TERM=term,
                     **{k: v.replace('$HOME', str(home)) for k, v in extra.items()})
    for bucket in ('one/v', 'two/v', '.terminfo/v'):
        (home / bucket).mkdir(parents=True)
    (home / 'one/v/vtest').write_bytes(VT100.read_bytes())
    (home / 'two/v/vbad').write_bytes(b'not terminfo')
    (home / 'one/v/vbad').write_bytes(VT100.read_bytes())
    editor = PtyProcess([binary, '--clean', '-n', '-i', 'NONE', '-S', 's.lua'] + ([] if keys else ['-V3verbose.txt']),
                        env, cwd=home, size=(24, 80))
    fd = editor.fd
    os.set_blocking(fd, False)
    out, asked = bytearray(), 0

    def pump(until, limit=60.0):
        nonlocal asked
        end = time.monotonic() + limit
        while not until():
            if time.monotonic() > end:
                raise AssertionError(f'{binary} TERM={term} {extra}: timed out; output {bytes(out[-300:])!r}')
            if select.select([fd], [], [], 0.02)[0]:
                try:
                    data = os.read(fd, 65536)
                except OSError:
                    data = b''
                if not data:
                    raise AssertionError(f'{binary} TERM={term} {extra}: the editor ended; output {bytes(out[-300:])!r}')
                out.extend(data)
                for query in list(QUERY.finditer(out, asked)):
                    asked = query.end()
                    os.write(fd, ANSWERS[query[0]])

    def write(data):
        # Never block here: the editor may itself be waiting for its output to be read.
        while data:
            pump(lambda: select.select([], [fd], [], 0)[1])
            try:
                data = data[os.write(fd, data[:64]):]
            except BlockingIOError:
                pass
            pump(lambda: not select.select([fd], [], [], 0)[0])
    try:
        last = b'W%02dW' % (2 * len(STYLES) + 8)
        pump(lambda: (home / 'ui').exists() and last in out)
        ui = json.loads((home / 'ui').read_text())
        # The cursor shape goes out right after the screen text of its mode, before that of the next.
        for key, mode in (b'i', b'i'), (b'\x1b', b'n'), (b'R', b'R'), (b'\x1b', b'n'), (b'v', b'v'), (b'\x1b', b'n'):
            seen = len(out)
            write(key)
            pump(lambda: mode * 20 in out[seen:])
        screen = bytes(out[:out.rindex(b'n' * 20)])
        got = None
        if not keys:
            report = home / 'verbose.txt'
            pump(lambda: report.exists() and REPORT.search(report.read_bytes()))
            got = REPORT.search(report.read_bytes())[0].decode('latin-1').splitlines()
        else:
            # A space after each sequence shows where it ended.
            write(b' '.join(key_sequences()) + b' Z')
            pump(lambda: (home / 'keys').exists())
            got = json.loads((home / 'keys').read_text())
        return ui, screen, got
    finally:
        editor.close()
        shutil.rmtree(home, ignore_errors=True)


SEQ = re.compile(rb'\x1b\[[0-?]*[ -/]*[@-~]|\x1b[\]P].*?(?:\x07|\x1b\\)|\x1b[()][0-9A-Z]|\x1b[ -/]*[0-~]|\x0e|\x0f', re.S)


def styles(screen):
    """word -> the style sequences in force when it was first drawn (a redraw may start anywhere)."""
    found, active, at = {}, [], 0
    for m in list(SEQ.finditer(screen)) + [None]:
        text = screen[at:m.start() if m else len(screen)]
        for w in re.findall(rb'W\d\dW', text):
            found.setdefault(w.decode(), b''.join(active).decode('latin-1'))
        if m:
            at = m.end()
            seq = m[0]
            if re.fullmatch(rb'\x1b\[(0*|0;[\d;:]*)m', seq):
                active = [seq]
            elif seq.endswith(b'm') and seq.startswith(b'\x1b['):
                # A later colour replaces an earlier one, also where the terminal has no reset.
                for colour in (rb'\x1b\[(38[;:].*|3[0-79]|9\d)m', rb'\x1b\[(48[;:].*|4[0-79]|10\d)m'):
                    if re.fullmatch(colour, seq):
                        active = [old for old in active if not re.fullmatch(colour, old)]
                active.append(seq)
    return found


def modes(screen):
    """Control sequences other than cursor motion, erasing, scrolling and styles."""
    skip = re.compile(rb'\x1b\[[\d;:]*[HABCDGdJKXLMPSTr@m]|\x1b[MD]')
    found = {m[0].decode('latin-1') for m in SEQ.finditer(screen)
             if not skip.fullmatch(m[0]) and m[0] not in (b'\x1b[', b'\x1b]', b'\x1bP')}
    return sorted(found)


def main():
    binary, oracle = Path(sys.argv[1]).resolve(), Path(oracle_path()).resolve()
    cases = [(t, c, True) for t in TERMS for c in COLOR]
    cases += [('screen-256color', {'TMUX': '/tmp/x,1,0', 'COLORTERM': 'truecolor'}, True),
              ('xterm-256color', {'TERM_PROGRAM': 'iTerm.app', 'TERM_PROGRAM_VERSION': '3.5.0'}, True),
              ('xterm-256color', {'TERM_PROGRAM': 'Apple_Terminal'}, True),
              ('xterm-256color', {'VTE_VERSION': '7600'}, True)]
    nowhere = {'TERMINFO': '/nonexistent'}
    cases += [(t, e, False) for t in ('vtest', 'vbad', 'xterm-256color', 'tmux-256color', 'alacritty') for e in (
        {'TERMINFO': '$HOME/one'}, {'TERMINFO': '$HOME/two'}, nowhere, {'TERMINFO': ''},
        {'TERMINFO': '$HOME/two', 'TERMINFO_DIRS': '$HOME/one'}, {'TERMINFO_DIRS': '$HOME/one'},
        {'TERMINFO_DIRS': '/nonexistent'}, {'TERMINFO_DIRS': ''}, {'TERMINFO_DIRS': ':'},
        {'TERMINFO_DIRS': '::$HOME/one'}, {'TERMINFO_DIRS': '/nonexistent::$HOME/one:'},
        {'TERMINFO_DIRS': '$HOME/two:$HOME/one'}, {'TERMINFO_DIRS': '/nonexistent:/usr/share/terminfo'})]
    cases += [(t, nowhere, False) for t in TERMS if t not in ('xterm-256color', 'tmux-256color', 'alacritty')]
    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(lambda c: [run(b, *c) for b in (oracle, binary)], cases))
    bad = 0

    def differ(case, what, want, got):
        nonlocal bad
        bad += 1
        if bad <= 40:
            print(f'{case[0]} {case[1]}: {what}\n  nvim {want!r}\n  rvim {got!r}')
    for case, ((ui0, s0, k0), (ui1, s1, k1)) in zip(cases, results):
        if ui0 != ui1:
            differ(case, 'terminal', ui0, ui1)
        want, got = styles(s0), styles(s1)
        assert len(want) == 2 * len(STYLES) + 8, (case, sorted(want))
        diff = [w for w in want if want[w] != got.get(w)]
        if diff:
            differ(case, f'style of {len(diff)} words, first {diff[0]}', want[diff[0]], got.get(diff[0]))
        if modes(s0) != modes(s1):
            m0, m1 = set(modes(s0)), set(modes(s1))
            differ(case, 'control sequences', sorted(m0 - m1), sorted(m1 - m0))
        if k0 != k1:
            at = next((i for i, (a, b) in enumerate(zip(k0, k1)) if a != b), min(len(k0), len(k1)))
            differ(case, f'{"keys" if case[2] else "report"}, from number {at}', k0[max(at - 2, 0):at + 6], k1[max(at - 2, 0):at + 6])
    print(f'tui_terminfo_matrix_parity: {len(cases)} terminals, {bad} differences')
    sys.exit(bad != 0)


if __name__ == '__main__':
    main()
