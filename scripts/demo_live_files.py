#!/usr/bin/env python3
"""Record docs/assets/live-files.gif: another program edits a file that is open in Neovim and in rust-neovim.

    uv run --with pyte --with pillow scripts/demo_live_files.py NVIM RVIM docs/assets/live-files.gif

NVIM and RVIM are the two programs. Both really run, each in its own terminal of
the same size, with an empty configuration and its own copy of app.py. Each edit
is written to both copies at the same moment, and both get the same keys. The
frames are what the terminals showed, in real time; the captions are worked out
from these screens and files. What was seen and measured is printed.
Needs macOS (font Menlo). `--frames DIR` also saves some frames as PNG, and
`--work DIR` says where the temporary files go. They are not deleted.
"""
import argparse, codecs, difflib, os, re, select, sys, tempfile, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
from _pty_process import PtyProcess  # noqa: E402

import pyte
from PIL import Image, ImageDraw, ImageFont

COLS, ROWS = 54, 19  # the question of Neovim at :w just fits into 54 columns
FILE = '''import db

TIMEOUT = 5

def load(user):
    rows = db.find(user, TIMEOUT)
    return [r.name for r in rows]

def main():
    print(load("kim"))
'''
CURSOR_LINE = "    rows = db.find(user, TIMEOUT)"
EDITS = [  # (text, what the other program puts in its place)
    ("import db\n", 'import db\nimport logging\nlog = logging.getLogger("app")\n'),
    ("TIMEOUT = 5\n", "TIMEOUT = 30\n"),
    ("def load(user):\n", 'def health():\n    return "ok"\n\ndef load(user):\n'),
    ("def load(user):\n", 'def load(user):\n    log.info("load %s", user)\n'),
]
FIRST_EDIT, EDIT_GAP = 1.4, 1.4
NEW_LINE = "rows.sort()"
KEYS = [("o", "o ")] + [(c, c) for c in NEW_LINE] + [("\x1b", " Esc "), (":", ":"), ("w", "w"), ("\r", " Enter")]
KEY_GAP, WATCH_AFTER, HOLD = 0.12, 1.0, 2.5
TICK = 0.07  # one GIF frame, 14 per second

ANSWERS = [  # what a terminal says when an editor asks
    (rb"\x1b\]11;\?(?:\x07|\x1b\\)", b"\x1b]11;rgb:1414/1616/1b1b\x1b\\"),
    (rb"\x1b\[5n", b"\x1b[0n"),
    (rb"\x1b\[6n", b"\x1b[1;1R"),
    (rb"\x1b\[c", b"\x1b[?62;22c"),
]


class Editor:
    def __init__(self, program, folder):
        self.file = folder / "app.py"
        folder.mkdir(parents=True)
        self.file.write_text(FILE)
        env = {"PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8", "TERM": "xterm-256color", "COLORTERM": "truecolor"}
        for name in ("HOME", "TMPDIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                     "XDG_RUNTIME_DIR", "__RVIM_TEST_CLIPBOARD"):
            env[name] = str(folder / name.strip("_").lower())
            os.mkdir(env[name], 0o700)
        line = FILE.splitlines().index(CURSOR_LINE) + 1
        argv = [program, "-i", "NONE", "--cmd", "set number cursorline noswapfile", "-c", f"call cursor({line}, 5)", "app.py"]
        self.process = PtyProcess(argv, env, cwd=folder, size=(ROWS, COLS))
        self.fd = self.process.fd
        self.output = []  # (time, bytes)

    def read(self):
        data = os.read(self.fd, 65536)
        self.output.append((time.monotonic(), data))
        for question, answer in ANSWERS:
            for _ in re.findall(question, data):
                os.write(self.fd, answer)


def run(editors, until):
    while (left := until - time.monotonic()) > 0:
        for fd in select.select([e.fd for e in editors], [], [], left)[0]:
            next(e for e in editors if e.fd == fd).read()


def record(editors):
    """Edits the files, then types. Returns the start, the end and [(time, kind, value)]."""
    run(editors, time.monotonic() + 2.0)
    start = time.monotonic()
    steps = [(FIRST_EDIT + i * EDIT_GAP, "edit", i) for i in range(len(EDITS))]
    at = steps[-1][0] + EDIT_GAP + 0.4
    for i, (key, _) in enumerate(KEYS):
        at += 0.5 if key in ":\r" else KEY_GAP
        steps.append((at, "key", i))
    text, events = FILE, []
    for at, kind, i in steps:
        run(editors, start + at)
        if kind == "edit":
            text = text.replace(*EDITS[i], 1)
        events.append((time.monotonic(), kind, i))
        for e in editors:
            if kind == "edit":
                e.file.write_text(text)
            else:
                os.write(e.fd, KEYS[i][0].encode())
    end = start + at + WATCH_AFTER
    run(editors, end)
    return start, end, events


def buffer_text(e):
    """What the buffer really holds, written by the editor itself after the recording."""
    copy = e.file.with_name("buffer.txt")
    for keys in ("n", "\x1b", f":w! {copy}\r"):  # "n" answers the question of :w, if there is one
        os.write(e.fd, keys.encode())
        run([e], time.monotonic() + 0.4)
    return copy.read_text()


class Terminal:
    """Plays the recorded output of an editor into a screen."""
    UNKNOWN = re.compile(r"\x1b[P_^X\]].*?(?:\x07|\x1b\\)|\x1b\[[<>=][0-9;:]*[a-zA-Z]|\x1b\[\?[0-9;]*(?:\$p|u|n)|\x1b\[[0-9;]*t", re.S)
    UNFINISHED = re.compile(r"\x1b(?:\[[0-?]*[ -/]*|[P_^X\]](?:(?!\x07|\x1b\\).)*)?$", re.S)

    def __init__(self, output):
        self.screen = pyte.Screen(COLS, ROWS)
        self.stream = pyte.Stream(self.screen)
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.output, self.at, self.rest, self.bar = output, 0, "", False

    def step(self):
        text = self.rest + self.decoder.decode(self.output[self.at][1])
        self.at += 1
        cut = self.UNFINISHED.search(text)
        self.rest = text[cut.start():] if cut else ""
        text = self.UNKNOWN.sub("", text[:cut.start()] if cut else text)
        for shape in re.findall(r"\x1b\[(\d) q", text):
            self.bar = shape in "56"
        text = re.sub(r"\x1b\[\d* q", "", text)
        text = re.sub(r"([^\x1b])\x1b\[(\d+)b", lambda m: m[1] * (int(m[2]) + 1), text)
        self.stream.feed(re.sub(r"\x1b\[[0-9;:]*m", lambda m: re.sub(r"4:\d", "4", m[0]).replace(":", ";"), text))

    def play(self, until):
        while self.at < len(self.output) and self.output[self.at][0] <= until:
            self.step()

    def lines(self):
        """The lines of the file that are on the screen, without their numbers."""
        rows = (re.match(r" *\d+ (.*)", row) for row in self.screen.display[:ROWS - 2])
        return [m[1].rstrip() for m in rows if m]

    def cursor_line(self):
        return re.sub(r"^ *\d+ ", "", self.screen.display[self.screen.cursor.y]).rstrip()

    def message(self):
        return " ".join(row.strip() for row in self.screen.display if not re.match(r" *\d+ |~", row))


def edit_diff(i):
    old, new = (s.splitlines() for s in EDITS[i])
    return [d for d in difflib.ndiff(old, new) if d[0] in "+-"]


def edits_shown(lines):
    return sum(all(d[2:] in lines for d in edit_diff(i) if d[0] == "+") for i in range(len(EDITS)))


# ---- pictures

BACK, PANE, WHITE, GREY = "#0b0d11", "#14161b", "#e6e8ee", "#9aa0ad"
GREEN, RED, BLUE, AMBER = "#8fdc9a", "#ff9a9a", "#8ccff5", "#f5cf7a"
NAMES = {"black": "#07080d", "red": "#ffc0b9", "green": "#b3f6c0", "brown": "#fce094", "blue": "#a6dbff",
         "magenta": "#ffcaff", "cyan": "#8cf8f7", "white": "#eef1f8"}
CW, CH, GAP = 17, 34, 20
WIDTH = 2 * COLS * CW + 3 * GAP
STRIP = GAP + 5 * CH + GAP // 2
HEIGHT = STRIP + CH + 10 + ROWS * CH + 10 + CH + GAP // 2
FONT, BOLD = (ImageFont.truetype("/System/Library/Fonts/Menlo.ttc", 28, index=i) for i in (0, 1))


def write(draw, x, y, text, color, font=FONT):
    for i, c in enumerate(text):
        if c != " ":
            draw.text((x + i * CW, y), c, fill=color, font=font)


def rgb(color, default):
    return default if color == "default" else NAMES.get(color) or "#" + color


def draw_terminal(draw, x, y, term):
    screen = term.screen
    for row in range(ROWS):
        for col in range(COLS):
            cell = screen.buffer[row][col]
            fg, bg = rgb(cell.fg, WHITE), rgb(cell.bg, PANE)
            if cell.reverse:
                fg, bg = bg, fg
            cx, cy = x + col * CW, y + row * CH
            cursor = (row, col) == (screen.cursor.y, screen.cursor.x) and not screen.cursor.hidden
            if cursor and not term.bar:
                fg, bg = PANE, WHITE
            draw.rectangle((cx, cy, cx + CW - 1, cy + CH - 1), fill=bg)
            if cursor and term.bar:
                draw.rectangle((cx, cy, cx + 3, cy + CH - 1), fill=WHITE)
            write(draw, cx, cy, cell.data, fg, BOLD if cell.bold else FONT)


def picture(terms, captions, edits, keys):
    image = Image.new("RGB", (WIDTH, HEIGHT), BACK)
    draw = ImageDraw.Draw(image)
    if keys:
        write(draw, GAP, GAP, "The same keys in both editors: add a line, then :w", WHITE, BOLD)
        write(draw, GAP, GAP + CH, "".join(name for _, name in KEYS[:keys]), BLUE)
    elif edits:
        write(draw, GAP, GAP, f"Another program edits app.py: {edits} of {len(EDITS)}", WHITE, BOLD)
        for n, d in enumerate(edit_diff(edits - 1)):
            write(draw, GAP, GAP + CH * (n + 1), d, GREEN if d[0] == "+" else RED)
    else:
        write(draw, GAP, GAP, "app.py is open in both editors", WHITE, BOLD)
    for i, (term, name) in enumerate(zip(terms, ("Neovim 0.12.6", "rust-neovim v0.5.1"))):
        x = GAP + i * (COLS * CW + GAP)
        write(draw, x, STRIP, name, WHITE, BOLD)
        draw_terminal(draw, x, STRIP + CH + 10, term)
        text, color = captions[i]
        write(draw, x, HEIGHT - CH - GAP // 2, text, color)
    return image


def caption(term, edits, saved_file):
    message, shown = term.message(), edits_shown(term.lines())
    if "Do you really want to write to it" in message:
        return f"asks before saving; its text has {shown} of {edits} edits", AMBER
    if "written" in message and NEW_LINE in saved_file:
        return f"saved without a question, with {edits_shown(saved_file.splitlines())} of {edits} edits", GREEN
    return (f"{shown} of {edits} edits on the screen", GREEN if shown == edits else AMBER) if edits else ("", GREY)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("nvim")
    parser.add_argument("rvim")
    parser.add_argument("gif", type=Path)
    parser.add_argument("--frames", type=Path)
    parser.add_argument("--work", type=Path)
    args = parser.parse_args()
    work = Path(tempfile.mkdtemp(prefix="live-", dir=args.work))
    editors = [Editor(os.path.abspath(p), work / n) for p, n in ((args.nvim, "nvim"), (args.rvim, "rvim"))]
    try:
        start, end, events = record(editors)
        files = [e.file.read_text() for e in editors]
        outputs = [list(e.output) for e in editors]
        buffers = [buffer_text(e) for e in editors]
    finally:
        for e in editors:
            e.process.close()

    # What each screen showed, and how long after the write
    for name, output, file, buffer in zip(("nvim", "rvim"), outputs, files, buffers):
        term, text = Terminal(output), FILE
        for n, (at, kind, i) in enumerate(events):
            if kind != "edit":
                continue
            text = text.replace(*EDITS[i], 1)
            term.play(at)
            until, delay = events[n + 1][0], None
            while term.at < len(output) and output[term.at][0] <= until:
                term.step()
                if delay is None and term.lines() == text.splitlines():
                    delay = output[term.at - 1][0] - at
            print(f"{name} edit {i + 1}: screen", f"= file after {delay * 1000:.1f} ms" if delay is not None else "differs from the file",
                  f"| cursor on {term.cursor_line().strip()!r}")
        term.play(end)
        print(f"{name} after :w: {term.message()!r}")
        print(f"{name}: edits in the file {edits_shown(file.splitlines())}, in the buffer {edits_shown(buffer.splitlines())};",
              f"new line in the file: {NEW_LINE in file}, in the buffer: {NEW_LINE in buffer}; screen = buffer: {term.lines() == buffer.splitlines()}")

    terms = [Terminal(o) for o in outputs]
    frames, last = [], None
    for tick in range(int((end - start) / TICK) + 1):
        now = start + tick * TICK
        for term in terms:
            term.play(now)
        edits = sum(kind == "edit" and at <= now for at, kind, _ in events)
        keys = sum(kind == "key" and at <= now for at, kind, _ in events)
        captions = [caption(t, edits, f) for t, f in zip(terms, files)]
        image = picture(terms, captions, edits, keys)
        if image.tobytes() == last:
            frames[-1][1] += TICK
        else:
            frames.append([image, TICK])
            last = image.tobytes()
    frames[-1][1] += HOLD

    sheet = Image.new("RGB", (WIDTH, HEIGHT * 3))
    for i, n in enumerate((len(EDITS), len(frames) // 2, len(frames) - 1)):
        sheet.paste(frames[n][0], (0, i * HEIGHT))
    palette = sheet.quantize(64, method=Image.Quantize.MEDIANCUT)
    small = [f.quantize(palette=palette, dither=Image.Dither.NONE) for f, _ in frames]
    args.gif.parent.mkdir(parents=True, exist_ok=True)
    small[0].save(args.gif, save_all=True, append_images=small[1:], duration=[round(d * 100) * 10 for _, d in frames],
                  loop=0, optimize=False, disposal=1)
    print(f"{args.gif}: {len(frames)} frames, {sum(d for _, d in frames):.1f} s, {args.gif.stat().st_size / 1024:.0f} KiB, {WIDTH}x{HEIGHT}")
    print(f"temporary files: {work}")
    if args.frames:
        args.frames.mkdir(parents=True, exist_ok=True)
        gif, at = Image.open(args.gif), 0
        for n in range(gif.n_frames):
            gif.seek(n)
            gif.convert("RGB").save(args.frames / f"{n:03}-{at / 1000:05.2f}s.png")
            at += gif.info["duration"]


if __name__ == "__main__":
    sys.exit(main())
