"""Remote UIs are told about 'mousemoveevent' while a right-click popup menu is open.

While the popup menu of :popup / 'mousemodel' popup is shown the editor asks its
UIs to behave as if 'mousemoveevent' were set (so hovering selects an item) and
resets it when the menu closes. A UI receives this as "option_set" events. This
test attaches to the pinned C editor and to the Rust editor as a UI over
msgpack-RPC (--embed), replays the same input and compares the mouse-related
"option_set" events and the editor state after each case.
"""
from pathlib import Path
import argparse, os, select, struct, subprocess, tempfile, time
root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--baseline-binary', type=Path, default=root/'build/baseline/bin/nvim')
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
    """Decode one value; IndexError/struct.error mean the message is incomplete."""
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
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'TMPDIR': directory, 'LANG': 'en_US.UTF-8',
               'VIMRUNTIME': str(root/'runtime'), 'NVIM_LOG_FILE': directory + '/log',
               **{f'XDG_{name}_HOME': f'{directory}/{name.lower()}' for name in ('CONFIG', 'DATA', 'STATE', 'CACHE')}}
        self.process = subprocess.Popen([str(binary), '--embed', '--headless', '-u', 'NONE', '-i', 'NONE', '-n'],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, cwd=directory)
        self.pending, self.requests, self.options = b'', 0, []
    def read(self, timeout):
        """Collect mouse "option_set" events; return the replies that arrived."""
        replies = {}
        if select.select([self.process.stdout], [], [], timeout)[0]:
            chunk = os.read(self.process.stdout.fileno(), 1 << 20)
            if not chunk: raise RuntimeError('editor closed the connection')
            self.pending += chunk
        at = 0
        while at < len(self.pending):
            try: message, at = unpack(self.pending, at)
            except (IndexError, struct.error): break
            self.pending = self.pending[at:]; at = 0
            if message[0] == 1: replies[message[1]] = [message[2], message[3]]
            elif message[0] == 2 and message[1] == 'redraw':
                for batch in message[2]:
                    if batch[0] == 'option_set':
                        self.options += [event for event in batch[1:] if event[0].startswith('mouse')]
        return replies
    def request(self, method, *arguments):
        self.requests += 1
        self.process.stdin.write(pack([0, self.requests, method, list(arguments)])); self.process.stdin.flush()
        deadline = time.time() + 10
        while time.time() < deadline:
            replies = self.read(0.05)
            if self.requests in replies: return replies[self.requests]
        raise RuntimeError(f'no reply to {method}')
    def settle(self):
        """Round trips until three in a row bring no new event: the input was handled and flushed."""
        quiet = 0
        while quiet < 3:
            seen = len(self.options)
            self.request('nvim_eval', '1'); self.read(0.02)
            quiet = quiet + 1 if len(self.options) == seen else 0

menu = ['aunmenu *', 'amenu PopUp.First <Cmd>let g:probe_picked = "first"<CR>', 'amenu PopUp.Second <Cmd>let g:probe_picked = "second"<CR>']
# Deferred requests are not answered while the menu waits for a key, so each case
# sends keys that also close the menu and is checked once the editor is idle again.
cases = [
    ('right click, escape', ['set mouse=a'], '<RightMouse><2,3><Esc>'),
    ('right click, choose', ['set mouse=a'], '<RightMouse><2,3>j<CR>'),
    ('right click, move, click', ['set mouse=a'], '<RightMouse><2,3><MouseMove><4,5><LeftMouse><4,5><Esc>'),
    ('right click twice', ['set mouse=a'], '<RightMouse><2,3><RightMouse><10,6><Esc>'),
    (':popup', [], ':popup PopUp<CR><Esc>'),
    (':popup!', ['set mouse=a'], ':popup! PopUp<CR>jj<CR>'),
    ('mousemoveevent already set', ['set mouse=a mousemoveevent'], '<RightMouse><2,3><Esc>'),
    ('mousemodel extend', ['set mouse=a mousemodel=extend'], '<RightMouse><2,3><Esc>'),
    ('setting the options', [], ':set mousemoveevent<CR>:set nomousemoveevent<CR>:set mouse=a mousefocus mousehide<CR>'),
]
def run(binary):
    rows = []
    for label, setup, keys in cases:
        with tempfile.TemporaryDirectory(dir=root/'build') as directory:
            editor = Editor(binary, directory)
            try:
                editor.request('nvim_ui_attach', 80, 24, {'ext_linegrid': True})
                for command in menu + setup: editor.request('nvim_command', command)
                editor.settle()
                editor.options = []
                editor.request('nvim_input', keys); editor.settle()
                state = editor.request('nvim_eval', '[mode(1), pumvisible(), &mousemoveevent, get(g:, "probe_picked", "")]')
                rows.append([label, keys, editor.options, state])
            finally:
                editor.process.kill(); editor.process.wait()
                editor.process.stdin.close(); editor.process.stdout.close()
    return rows
baseline, reovim = run(args.baseline_binary.resolve()), run(root/'build/reovim/bin/nvim')
differences = [(c, r) for c, r in zip(baseline, reovim) if c != r]
for c, r in differences[:12]:
    print('baseline:', c); print('reovim:  ', r)
if differences or len(baseline) != len(reovim):
    raise SystemExit(f'popup mousemoveevent mismatch: {len(differences)} of {len(baseline)} cases')
assert any(event == ['mousemoveevent', True] for row in baseline for event in row[2]), 'the popup menu never opened'
print(f'{len(baseline)} popup menu cases matched.')
