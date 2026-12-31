"""Regression test: update_screen popupmenu redraw must pass a WinConfig scratch buffer.

Previously `screen.rs` called `reovim_pum_redraw(ptr::null_mut(), h.popup)`, which
dereferenced NULL inside `reovim_option_init_window_config` whenever `update_screen`
redrew a visible popupmenu (for example with `nvim_win_set_hl_ns`, `pumborder`, or
`:redraw` while completion popup is open).
"""
from pathlib import Path
import argparse, os, select, struct, subprocess, tempfile, time

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root / 'build/baseline/bin/nvim')
args = parser.parse_args()


def pack(value):
    if value is None: return b'\xc0'
    if isinstance(value, bool): return b'\xc3' if value else b'\xc2'
    if isinstance(value, int): return bytes([value]) if 0 <= value < 128 else b'\xd3' + struct.pack('>q', value)
    if isinstance(value, str):
        data = value.encode()
        return b'\xdb' + struct.pack('>I', len(data)) + data
    if isinstance(value, list): return b'\xdd' + struct.pack('>I', len(value)) + b''.join(map(pack, value))
    return b'\xdf' + struct.pack('>I', len(value)) + b''.join(pack(k) + pack(v) for k, v in value.items())


def unpack(data, at):
    tag = data[at]
    def take(width):
        if at + 1 + width > len(data): raise IndexError
        return int.from_bytes(data[at + 1:at + 1 + width], 'big')
    def text(start, size):
        if start + size > len(data): raise IndexError
        return data[start:start + size].decode('utf-8', 'backslashreplace'), start + size
    def sequence(start, count, pairs):
        items = []
        for _ in range(count * (2 if pairs else 1)):
            item, start = unpack(data, start)
            items.append(item)
        return (dict(zip(map(str, items[::2]), items[1::2])) if pairs else items), start
    if tag < 0x80: return tag, at + 1
    if tag >= 0xe0: return tag - 256, at + 1
    if tag < 0x90: return sequence(at + 1, tag & 15, True)
    if tag < 0xa0: return sequence(at + 1, tag & 15, False)
    if tag < 0xc0: return text(at + 1, tag & 31)
    if tag in (0xc0, 0xc2, 0xc3): return {0xc0: None, 0xc2: False, 0xc3: True}[tag], at + 1
    if tag in (0xc4, 0xc5, 0xc6, 0xd9, 0xda, 0xdb):
        width = {0xc4: 1, 0xc5: 2, 0xc6: 4, 0xd9: 1, 0xda: 2, 0xdb: 4}[tag]
        return text(at + 1 + width, take(width))
    if tag in (0xc7, 0xc8, 0xc9):
        width = 1 << (tag - 0xc7)
        return text(at + 2 + width, take(width))
    if tag in (0xca, 0xcb):
        width = 4 << (tag - 0xca)
        return struct.unpack('>f' if width == 4 else '>d', data[at + 1:at + 1 + width])[0], at + 1 + width
    if 0xcc <= tag <= 0xcf: return take(1 << (tag - 0xcc)), at + 1 + (1 << (tag - 0xcc))
    if 0xd0 <= tag <= 0xd3:
        width = 1 << (tag - 0xd0)
        unsigned = take(width)
        return unsigned - (1 << 8 * width if unsigned >> (8 * width - 1) else 0), at + 1 + width
    if 0xd4 <= tag <= 0xd8: return text(at + 2, 1 << (tag - 0xd4))
    if tag in (0xdc, 0xdd): return sequence(at + 1 + 2 * (tag - 0xdb), take(2 * (tag - 0xdb)), False)
    if tag in (0xde, 0xdf): return sequence(at + 1 + 2 * (tag - 0xdd), take(2 * (tag - 0xdd)), True)
    raise ValueError(hex(tag))


class Editor:
    def __init__(self, binary, directory):
        env = {
            'PATH': '/usr/bin:/bin', 'HOME': directory, 'TMPDIR': directory, 'LANG': 'en_US.UTF-8',
            'VIMRUNTIME': str(root / 'runtime'), 'NVIM_LOG_FILE': directory + '/log',
            **{f'XDG_{name}_HOME': f'{directory}/{name.lower()}' for name in ('CONFIG', 'DATA', 'STATE', 'CACHE')},
        }
        self.process = subprocess.Popen(
            [str(binary), '--embed', '--headless', '-u', 'NONE', '-i', 'NONE', '-n'],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, cwd=directory,
        )
        self.pending, self.requests = b'', 0

    def read(self, timeout):
        replies = {}
        if select.select([self.process.stdout], [], [], timeout)[0]:
            chunk = os.read(self.process.stdout.fileno(), 1 << 20)
            if not chunk: raise RuntimeError('editor closed the connection (likely crashed)')
            self.pending += chunk
        at = 0
        while at < len(self.pending):
            try: message, at = unpack(self.pending, at)
            except (IndexError, struct.error): break
            self.pending = self.pending[at:]; at = 0
            if message[0] == 1: replies[message[1]] = [message[2], message[3]]
        return replies

    def request(self, method, *arguments):
        self.requests += 1
        self.process.stdin.write(pack([0, self.requests, method, list(arguments)]))
        self.process.stdin.flush()
        deadline = time.time() + 10
        while time.time() < deadline:
            replies = self.read(0.05)
            if self.requests in replies: return replies[self.requests]
        raise RuntimeError(f'no reply to {method}')


CASES = [
    ('win_set_hl_ns + insert completion + redraw', """
        local ns = vim.api.nvim_create_namespace('pum_hl_ns')
        vim.api.nvim_set_hl(ns, 'Pmenu', { fg = '#ffffff', bg = '#111111' })
        vim.api.nvim_set_hl(ns, 'PmenuSel', { fg = '#000000', bg = '#ffffff' })
        vim.api.nvim_set_hl(ns, 'PmenuKind', { fg = '#ff0000' })
        vim.api.nvim_set_hl(ns, 'PmenuExtra', { fg = '#00ff00' })
        vim.api.nvim_win_set_hl_ns(0, ns)
        vim.o.completeopt = 'menu,menuone'
        vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'foobar', 'foobaz', 'foo' })
        vim.cmd('normal! G$')
    """, 'a<C-N>'),
    ('pumborder=shadow + omnifunc popup + redraw', """
        vim.o.completeopt = 'menu,menuone,popup'
        vim.o.pumborder = 'shadow'
        _G.test_omni = function(findstart, _)
            if findstart == 1 then return 0 end
            return {
                { word = 'one', info = '1info' },
                { word = 'two', info = '2info' },
                { word = 'three', info = '3info' },
            }
        end
        vim.bo.omnifunc = 'v:lua.test_omni'
    """, 'i<C-X><C-O>'),
    ('pumborder=rounded + win_set_hl_ns + redraw', """
        local ns = vim.api.nvim_create_namespace('pum_hl_ns_border')
        vim.api.nvim_set_hl(ns, 'PmenuBorder', { fg = '#888888' })
        vim.api.nvim_win_set_hl_ns(0, ns)
        vim.o.completeopt = 'menu,menuone,popup'
        vim.o.pumborder = 'rounded'
        _G.test_omni = function(findstart, _)
            if findstart == 1 then return 0 end
            return {
                { word = 'alpha', info = 'a-info' },
                { word = 'beta', info = 'b-info' },
            }
        end
        vim.bo.omnifunc = 'v:lua.test_omni'
    """, 'i<C-X><C-O>'),
]


def run(binary):
    results = []
    for label, lua_setup, keys in CASES:
        with tempfile.TemporaryDirectory(dir=root / 'build') as directory:
            editor = Editor(binary, directory)
            try:
                editor.request('nvim_ui_attach', 40, 12, {'ext_linegrid': True})
                err, _ = editor.request('nvim_exec_lua', lua_setup, [])
                assert err is None, (label, err)
                editor.request('nvim_input', keys)
                editor.request('nvim_command', 'redraw!')
                err, state = editor.request('nvim_eval', '[mode(1), pumvisible(), complete_info(["selected"]).selected]')
                assert err is None, (label, err)
                results.append((label, state))
            finally:
                editor.process.kill(); editor.process.wait()
                editor.process.stdin.close(); editor.process.stdout.close()
    return results


baseline = run(args.baseline_binary.resolve())
reovim = run(root / 'build/reovim/bin/nvim')
for (b_label, b_state), (r_label, r_state) in zip(baseline, reovim):
    assert b_state == r_state, f'{b_label}: baseline={b_state} != reovim={r_state}'
    assert r_state[1] == 1, f'{r_label}: popupmenu was not visible: {r_state}'
print(f'{len(reovim)} popupmenu redraw hl_ns/pumborder regression cases matched.')
