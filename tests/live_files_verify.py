#!/usr/bin/env python3
"""A file that another program changes is in its buffer at once, line by line; own edits are never lost.

Each case has an editor and a folder of its own. Without a configuration and with 'noautoread' the editor does
what nvim 0.12.6 does; that is compared with it.

  live_files_verify.py <rvim> [case ...]
"""

from __future__ import annotations

import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _live_files import CONFIG, PROBLEMS, Editor, Folder, replace
from embed_input_flush_parity import EmbedSession

BINARY = Path()
CASES = {}
SAME = "table.concat(vim.api.nvim_buf_get_lines(({...})[1], 0, -1, true), '\\n') == ({...})[2]"
HIDDEN = "vim.b.rvim_file == nil"
SHOWN = "vim.b[({...})[1]].rvim_file == ({...})[2]"


def case(function):
    CASES[function.__name__] = function
    return function


def same(what: str, got, want) -> None:
    if got != want:
        raise AssertionError(f"{what}: {got!r}, expected {want!r}")


def true(what: str, got) -> None:
    if not got:
        raise AssertionError(what)


def numbered(count: int) -> list[str]:
    return [f"line {n}" for n in range(1, count + 1)]


def joined(lines: list[str], end: str = "\n") -> bytes:
    return "".join(line + end for line in lines).encode()


def shows(editor: Editor, lines: list[str], buf: int = 0, timeout: float = 5.0) -> None:
    if editor.wait(SAME, buf, "\n".join(lines), timeout=timeout) is None:
        got = editor.text(buf)
        raise AssertionError(
            f"the text of the file does not come: {len(got)} lines {got[:6]}, expected {len(lines)} {lines[:6]}; "
            f"{status(editor, buf)}"
        )


def status(editor: Editor, buf: int = 0) -> dict:
    return editor.lua("return vim.rvim.live.status(...) or vim.empty_dict()", buf)


def modified(editor: Editor, buf: int = 0) -> bool:
    return editor.lua("return vim.bo[...].modified", buf)


@case
def every_way_to_write(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(50)))
    editor = Editor(BINARY, home, file)
    try:
        lines = numbered(50)
        for turn in range(3):
            lines.insert(10, f"written over {turn}")
            file.write_bytes(joined(lines))
            shows(editor, lines)
            lines[20] = f"renamed {turn}"
            replace(file, joined(lines))
            shows(editor, lines)
            lines.append(f"appended {turn}")
            with file.open("ab") as out:
                out.write(joined(lines[-1:]))
            shows(editor, lines)
            del lines[5:8]
            file.unlink()
            time.sleep(0.05)
            file.write_bytes(joined(lines))
            shows(editor, lines)
            lines[0] = f"in pieces {turn}"
            content = joined(lines)
            with file.open("wb", buffering=0) as out:
                for at in range(0, len(content), 200):
                    out.write(content[at : at + 200])
                    time.sleep(0.03)
                    true("a half written file is shown", len(editor.text()) >= len(lines))
            shows(editor, lines)
        got = status(editor)
        same("full reads", (got["reloaded"], got["repaired"], got["conflicts"]), (0, 0, 0))
        same("modified", modified(editor), False)
    finally:
        editor.close()


@case
def in_a_tenth_of_a_second(home: Path) -> None:
    file = home / "a.txt"
    lines = numbered(10000)
    file.write_bytes(joined(lines))
    editor = Editor(BINARY, home, file)
    try:
        time.sleep(0.2)
        walls, events = [], []
        for turn in range(40):
            lines[3] = f"agent {turn:05}, longer than before"
            (replace if turn % 2 else Path.write_bytes)(file, joined(lines))
            walls.append(editor.wait("vim.fn.getline(4) == ...", lines[3]) or 5000)
            events.append(status(editor)["last_us"] / 1000)
            time.sleep(0.02)
        # How late the system tells of a change is not in our hands, the rest is.
        print(f"    p50 {sorted(walls)[20]:.1f} ms from the write, {sorted(events)[20]:.1f} ms from the event")
        true(f"100 ms from the event: {sorted(events)}", sorted(events)[36] < 100)
    finally:
        editor.close()


@case
def an_edit_that_changes_nothing(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(["same", "same", "other"]))
    seen = []
    for binary in (Path(oracle_path()), BINARY):
        editor = Editor(binary, home, file)
        try:
            time.sleep(0.2)
            editor.input("ddp")
            time.sleep(0.6)
            seen.append((editor.text(), modified(editor), editor.lua("return vim.b.rvim_file")))
        finally:
            editor.close()
    same("as nvim", seen[1], seen[0])
    same("modified", seen[0][1], True)


@case
def written_while_its_watch_is_renewed(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(["one", "two"]))
    editor = Editor(BINARY, home, file)
    try:
        time.sleep(0.2)
        editor.lua("vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'own' })")
        file.write_bytes(joined(["one", "other"]))
        true("a conflict", editor.wait(SHOWN, 0, "conflict") is not None)
        # Then another file with the text of before is there, which ends the conflict. The display learns of that when
        # the new file has its watch already, but the system does not know of the watch yet. That is when it is written.
        editor.lua(
            """local display = require('vim.rvim.conflict')
            local update = display.update
            function display.update(buf, kind)
              display.update = update
              written = kind
              local file = assert(io.open(vim.api.nvim_buf_get_name(buf), 'w'))
              file:write('one\\nlast\\n')
              file:close()
              update(buf, kind)
            end"""
        )
        replace(file, joined(["one", "two"]))
        true("the conflict ends", editor.wait("written == ''") is not None)
        time.sleep(1)
        same("the next one is shown", editor.lua("return vim.b.rvim_file"), "conflict")
    finally:
        editor.close()


@case
def no_byte_and_one_empty_line(home: Path) -> None:
    """The buffer has one empty line for both, but `:w` writes another file."""
    file = home / "a.txt"
    file.write_bytes(b"\n")
    editor = Editor(BINARY, home, file)
    try:
        time.sleep(0.2)
        for content in (b"", b"\n", b"", b"x\n", b"\n"):
            file.write_bytes(content)
            true(f"bytes of {content!r}", editor.wait("vim.fn.wordcount().bytes == ...", len(content)) is not None)
            time.sleep(0.2)
            now = status(editor)
            same("repaired and reloaded", (now["repaired"], now["reloaded"], editor.text()), (0, 0, [content.decode().strip()]))
            same("modified", modified(editor), False)
        editor.lua("vim.cmd('silent write!')")
        same("the file", file.read_bytes(), b"\n")
    finally:
        editor.close()


@case
def cut_in_a_letter_and_whole_again(home: Path) -> None:
    file = home / "a.txt"
    whole = joined(["첫 줄", "둘째 줄", "셋째 줄"])
    file.write_bytes(whole)
    editor = Editor(BINARY, home, file)
    try:
        time.sleep(0.2)
        file.write_bytes(whole[:-6])
        time.sleep(3)
        same("read as damaged, once", (editor.lua("return vim.bo.readonly"), status(editor)["reloaded"]), (True, 1))
        file.write_bytes(whole)
        shows(editor, ["첫 줄", "둘째 줄", "셋째 줄"])
        same("may be written again", editor.lua("return vim.bo.readonly"), False)
        editor.lua("vim.bo.readonly = true")
        file.write_bytes(whole + b"x\n")
        shows(editor, ["첫 줄", "둘째 줄", "셋째 줄", "x"])
        same("what the user set stays", editor.lua("return vim.bo.readonly"), True)
    finally:
        editor.close()


@case
def a_file_that_gets_shorter_all_the_time(home: Path) -> None:
    file = home / "a.txt"
    lines = numbered(500)
    file.write_bytes(joined(lines))
    editor = Editor(BINARY, home, file)
    try:
        time.sleep(0.2)
        for _ in range(40):
            lines.pop()
            file.write_bytes(joined(lines))
            time.sleep(0.1)
            true("at most a second behind", len(editor.text()) - len(lines) <= 13)
        shows(editor, lines)
        same("undo steps", editor.lua("return #vim.fn.undotree().entries"), 1)
    finally:
        editor.close()


@case
def places_stay_on_their_lines(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(200)))
    editor = Editor(BINARY, home, file)
    try:
        editor.lua(
            """vim.o.foldenable = true
            vim.cmd('60,70fold | 120,130fold | normal! zR')
            vim.cmd('120foldclose')
            vim.api.nvim_win_set_cursor(0, { 50, 3 })
            vim.cmd('normal! zt')
            vim.cmd('normal! mz')
            ns = vim.api.nvim_create_namespace('test')
            mark = vim.api.nvim_buf_set_extmark(0, ns, 49, 2, { end_row = 51, end_col = 1 })
            on_line = vim.api.nvim_buf_set_extmark(0, ns, 89, 6, {})
            first = vim.api.nvim_get_current_win()
            vim.cmd('botright split')
            second = vim.api.nvim_get_current_win()
            vim.api.nvim_win_set_cursor(0, { 150, 1 })
            vim.cmd('normal! zz')
            tops = { vim.fn.line('w0', first), vim.fn.line('w0', second) }
            top_texts = { vim.fn.getline(tops[1]), vim.fn.getline(tops[2]) }"""
        )
        lines = numbered(200)
        lines[89] = "line 90 has more now"
        lines[160:165] = []
        lines[10:10] = [f"new {n}" for n in range(5)]
        file.write_bytes(joined(lines))
        shows(editor, lines)
        got = editor.lua(
            """local function text(win, row) return vim.fn.getbufline(vim.api.nvim_win_get_buf(win), row)[1] end
            local place = vim.api.nvim_buf_get_extmark_by_id(0, ns, mark, { details = true })
            local other = vim.api.nvim_buf_get_extmark_by_id(0, ns, on_line, {})
            local closed = vim.api.nvim_win_call(first, function() return vim.fn.foldclosed(125) end)
            return {
              cursors = { text(first, vim.api.nvim_win_get_cursor(first)[1]), vim.api.nvim_win_get_cursor(first)[2],
                text(second, vim.api.nvim_win_get_cursor(second)[1]) },
              tops = { text(first, vim.fn.line('w0', first)) == top_texts[1],
                text(second, vim.fn.line('w0', second)) == top_texts[2] },
              mark = vim.fn.getline("'z"),
              extmark = { vim.fn.getline(place[1] + 1), place[2], vim.fn.getline(place[3].end_row + 1) },
              on_line = { vim.fn.getline(other[1] + 1), other[2] },
              fold = vim.fn.getline(closed),
            }"""
        )
        want = {
            "cursors": ["line 50", 3, "line 150"],
            "tops": [True, True],
            "mark": "line 50",
            "extmark": ["line 50", 2, "line 52"],
            "on_line": ["line 90 has more now", 6],
            "fold": "line 120",
        }
        same("places", got, want)
    finally:
        editor.close()


@case
def undo_is_one_step(home: Path) -> None:
    file = home / "a.txt"
    old = numbered(12000)
    file.write_bytes(joined(old))
    editor = Editor(BINARY, home, file)
    try:
        editor.lua("vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'mine' }) vim.cmd('silent write')")
        mine = ["mine", *old[1:]]
        lines = mine[:]
        for n in range(4):
            lines[100 * n + 50] = f"agent {n}"
            lines.insert(3000, f"agent adds {n}")
            replace(file, joined(lines))
            shows(editor, lines)
        same("undo steps", editor.lua("return #vim.fn.undotree().entries"), 2)
        editor.input("u")
        true("undo gives the text before", editor.wait(SAME, 0, "\n".join(mine)) is not None)
        same("modified after undo", modified(editor), True)
        time.sleep(0.6)
        same("shown after undo", editor.lua("return vim.b.rvim_file"), None)
        editor.input("<C-r>")
        shows(editor, lines)
        same("modified after redo", modified(editor), False)
        editor.input("uu")
        true("two steps back", editor.wait(SAME, 0, "\n".join(old)) is not None)
        editor.input("<C-r><C-r>")
        shows(editor, lines)
        # An own edit between two changes parts them.
        editor.lua("vim.api.nvim_buf_set_lines(0, 1, 2, false, { 'mine too' }) vim.cmd('silent write')")
        lines[1] = "mine too"
        before = lines[:]
        lines[9000] = "agent again"
        replace(file, joined(lines))
        shows(editor, lines)
        same("undo steps", editor.lua("return #vim.fn.undotree().entries"), 4)
        editor.input("u")
        true("undo gives the text before", editor.wait(SAME, 0, "\n".join(before)) is not None)
    finally:
        editor.close()


@case
def undo_is_there_after_a_restart(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(5)))
    config = CONFIG + f"vim.o.undofile = true vim.o.undodir = '{home}'\n"
    for wait in (1.4, 0):
        editor = Editor(BINARY, home, file, config=config)
        lines = [f"agent {wait}", *numbered(5)[1:]]
        before = editor.text()
        try:
            file.write_bytes(joined(lines))
            shows(editor, lines)
            time.sleep(wait)
        finally:
            editor.close()
        editor = Editor(BINARY, home, file, config=config)
        try:
            editor.input("u")
            true(f"undo after a restart, {wait} s", editor.wait(SAME, 0, "\n".join(before)) is not None)
        finally:
            editor.close()


def in_conflict(home: Path, config: str = CONFIG) -> tuple[Editor, Path, list[str], list[str]]:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(40)))
    editor = Editor(BINARY, home, file, config=config)
    editor.lua("vim.api.nvim_buf_set_lines(0, 4, 5, false, { 'mine' })")
    mine, theirs = numbered(40), numbered(40)
    mine[4], theirs[29] = "mine", "agent"
    file.write_bytes(joined(theirs))
    true("the conflict is shown", editor.wait(SHOWN, 0, "conflict") is not None)
    same("the own text", editor.text(), mine)
    return editor, file, mine, theirs


@case
def a_conflict_is_shown_and_ends(home: Path) -> None:
    editor, file, mine, theirs = in_conflict(home)
    try:
        true("the text on the screen", "the file changed too :RvimConflict" in editor.screen())
        told = "vim.fn.execute('messages'):find('\"a.txt\" was changed by another program', 1, true)"
        true("the message", editor.wait(told) is not None)
        same("nothing to press", editor.session.request("nvim_get_mode", []), {"mode": "n", "blocking": False})
        # Scrolled, it is still in the first line, and a screen that is no terminal gets it there.
        editor.session.capture_redraw = True
        editor.input("G")
        time.sleep(0.05)
        editor.lua("vim.cmd('redraw')")
        sent = [
            line[1]
            for batch in editor.session.redraw_events
            for event in batch
            if event[0] == "grid_line"
            for line in event[1:]
            if "the file changed too" in "".join(cell[0] * (cell[2] if len(cell) > 2 else 1) for cell in line[3])
        ]
        same("the row that a screen gets", sent[-1:], [0])
        editor.session.capture_redraw = False
        rows = [number for number, row in enumerate(editor.screen().split("\n")) if "the file changed too" in row]
        same("the rows that say it", rows, [0])
        editor.input(":w<CR>")
        time.sleep(0.2)
        editor.input("n")
        time.sleep(0.2)
        editor.input("<CR>")
        same("the file after :w and no", file.read_bytes(), joined(theirs))
        same("the buffer after :w and no", (editor.text(), modified(editor)), (mine, True))
        # Undo ends the conflict: there are no own edits any more.
        editor.input("u")
        shows(editor, theirs)
        true("nothing is shown", editor.wait(HIDDEN) is not None)
        true("nothing is on the screen", "the file changed too" not in editor.screen())
        # So does a file that is as before.
        editor.lua("vim.api.nvim_buf_set_lines(0, 4, 5, false, { 'mine' })")
        file.write_bytes(joined([*theirs, "more"]))
        true("the conflict is shown", editor.wait(SHOWN, 0, "conflict") is not None)
        replace(file, joined(theirs))
        true("nothing is shown", editor.wait(HIDDEN) is not None)
        same("modified", modified(editor), True)
        # So does one that has the text of the buffer.
        file.write_bytes(joined(editor.text()))
        true("in step", editor.wait("not vim.bo.modified and not vim.b.rvim_file") is not None)
    finally:
        editor.close()


@case
def the_choices(home: Path) -> None:
    for number, choice in enumerate(("mine", "file", "merge", "same lines", "compare")):
        folder = home / str(number)
        folder.mkdir()
        editor, file, mine, theirs = in_conflict(folder)
        both = mine[:]
        both[29] = "agent"
        try:
            if choice == "same lines":
                theirs[4] = "agent too"
                file.write_bytes(joined(theirs))
                editor.lua("vim.cmd('RvimConflict merge')")
                both[4:5] = ["<<<<<<< buffer", "mine", "=======", "agent too", ">>>>>>> file"]
                same("marks", editor.text(), both)
                same("modified", modified(editor), True)
                same("nothing to press", editor.session.request("nvim_get_mode", []), {"mode": "n", "blocking": False})
                continue
            editor.lua("vim.cmd('RvimConflict ' .. ...)", choice)
            if choice == "compare":
                texts = editor.lua(
                    """local texts = {}
                    for _, win in ipairs(vim.api.nvim_list_wins()) do
                      texts[#texts + 1] = { vim.wo[win].diff,
                        vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, true) }
                    end
                    return texts"""
                )
                same("compared", texts, [[True, theirs], [True, mine]])
                continue
            same("shown", editor.lua("return vim.b.rvim_file"), None)
            same(choice, editor.text(), {"mine": mine, "file": theirs, "merge": both}[choice])
            same(f"modified after {choice}", modified(editor), choice != "file")
            if choice != "mine":
                editor.input("u")
                true(f"undo gives the own text, {choice}", editor.wait(SAME, 0, "\n".join(mine)) is not None)
                same("modified", modified(editor), True)
                editor.input("<C-r>")
                time.sleep(0.1)
            text = editor.text()
            # No question any more.
            editor.lua("vim.cmd('silent write')")
            same("written", file.read_bytes(), joined(text))
        finally:
            editor.close()


@case
def a_file_that_goes_and_comes(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(9)))
    editor = Editor(BINARY, home, file)
    try:
        for back in (numbered(9), numbered(5), numbered(30)):
            file.unlink()
            true("gone is shown", editor.wait(SHOWN, 0, "gone") is not None)
            true("the text stays", len(editor.text()) >= 5)
            file.write_bytes(joined(back))
            shows(editor, back)
            true("nothing is shown", editor.wait(HIDDEN) is not None)
        file.unlink()
        true("gone is shown", editor.wait(SHOWN, 0, "gone") is not None)
        editor.lua("vim.cmd('silent write')")
        same("written again", file.read_bytes(), joined(numbered(30)))
        same("shown", editor.lua("return vim.b.rvim_file"), None)
        # A file that did not exist when it was opened.
        new = home / "new.txt"
        editor.lua("vim.cmd.edit(...)", str(new))
        new.write_bytes(joined(numbered(3)))
        shows(editor, numbered(3))
        same("modified", modified(editor), False)
    finally:
        editor.close()


@case
def encodings_and_line_endings(home: Path) -> None:
    text = ["erste Zeile", "zweite: äöü", "dritte", "vierte"]
    changed = ["erste Zeile", "neu", "zweite: äöü und mehr", "dritte", "vierte"]
    shapes = {
        "dos": ("utf-8", "\r\n", True, b""),
        "utf-16le": ("utf-16-le", "\n", True, b"\xff\xfe"),
        "latin1": ("latin-1", "\n", True, b""),
        "bom": ("utf-8", "\n", True, b"\xef\xbb\xbf"),
        "no final newline": ("utf-8", "\n", False, b""),
        "dos without final newline": ("utf-8", "\r\n", False, b""),
    }

    def content(lines: list[str], shape) -> bytes:
        encoding, end, is_ended, bom = shape
        return bom + (end.join(lines) + (end if is_ended else "")).encode(encoding)

    for number, (name, shape) in enumerate(shapes.items()):
        file = home / f"{number}.txt"
        file.write_bytes(content(text, shape))
        editor = Editor(BINARY, home, file)
        try:
            same(f"{name}, read", editor.text(), text)
            editor.lua("vim.api.nvim_win_set_cursor(0, { 3, 1 })")
            file.write_bytes(content(changed, shape))
            shows(editor, changed)
            same(f"{name}, cursor", editor.lua("return vim.fn.getline('.')"), "dritte")
            got = status(editor)
            same(f"{name}, full reads", (got["reloaded"], got["repaired"]), (0, 0))
            # What it writes is what the other program would have written.
            editor.lua("vim.o.fixendofline = false vim.cmd('silent write!')")
            same(f"{name}, written", file.read_bytes(), content(changed, shape))
            # Another final newline alone is a change as well.
            if name == "no final newline":
                file.write_bytes(content(changed, shapes["dos"]).replace(b"\r", b""))
                true("the newline comes", editor.wait("vim.bo.endofline") is not None)
        finally:
            editor.close()
    file = home / "other.txt"
    file.write_bytes(joined(numbered(9)))
    editor = Editor(BINARY, home, file)
    try:
        file.write_bytes(joined(numbered(9), "\r\n"))
        true("dos is found", editor.wait("vim.bo.fileformat == 'dos'") is not None)
        same("text", editor.text(), numbered(9))
        editor.input("u")
        time.sleep(0.2)
        file.write_bytes(b"")
        true("conflict or empty", editor.wait("vim.b.rvim_file or vim.fn.line('$') == 1") is not None)
        editor.lua("vim.cmd('edit!')")
        same("empty", editor.text(), [""])
        file.write_bytes(joined(numbered(4)))
        shows(editor, numbered(4))
        file.write_bytes(b"")
        shows(editor, [""])
        editor.lua("vim.cmd('silent write!')")
        same("an empty file stays empty", file.read_bytes(), b"")
    finally:
        editor.close()


@case
def a_hundred_files_at_once(home: Path) -> None:
    files = [home / f"{n}.txt" for n in range(100)]
    for file in files:
        file.write_bytes(joined(numbered(100)))
    editor = Editor(BINARY, home, files[0])
    try:
        editor.lua("for _, name in ipairs(...) do vim.cmd.edit(name) end", [str(file) for file in files])
        time.sleep(0.3)
        lines = numbered(100)
        lines[50:52] = ["agent"]
        for file in files:
            file.write_bytes(joined(lines))
        took = editor.wait(
            """(function(want)
              for _, buf in ipairs(vim.api.nvim_list_bufs()) do
                if vim.api.nvim_buf_is_loaded(buf) and table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, true), '\\n')
                  ~= want then return false end
              end
              return true
            end)(...)""",
            "\n".join(lines),
        )
        true("all buffers have the new text", took is not None)
        print(f"    100 files: {took:.0f} ms")
        same("loaded", editor.lua("return #vim.fn.getbufinfo({ bufloaded = 1 })"), 100)
    finally:
        editor.close()


@case
def a_long_file(home: Path) -> None:
    file = home / "long.txt"
    lines = [f"{n} " + "x" * 90 for n in range(200000)]
    file.write_bytes(joined(lines))
    true("16 MiB", file.stat().st_size > 16 << 20)
    editor = Editor(BINARY, home, file)
    try:
        editor.lua("vim.api.nvim_win_set_cursor(0, { 100000, 0 })")
        lines[5:5] = ["agent"]
        lines[150000] = "agent too"
        replace(file, joined(lines))
        took = editor.wait("vim.fn.getline(6) == 'agent' and vim.fn.getline(150001) == 'agent too'", timeout=20)
        true("the change comes", took is not None)
        print(f"    {file.stat().st_size >> 20} MiB: {took:.0f} ms, {status(editor)['last_us'] / 1000:.0f} ms after the event")
        same("cursor", editor.lua("return vim.api.nvim_win_get_cursor(0)[1]"), 100001)
        same("count", editor.lua("return vim.api.nvim_buf_line_count(0)"), len(lines))
        editor.lua("vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'mine' })")
        lines[9] = "agent again"
        replace(file, joined(lines))
        true("the conflict is shown", editor.wait(SHOWN, 0, "conflict", timeout=20) is not None)
        same("the own text", editor.lua("return vim.fn.getline(1)"), "mine")
    finally:
        editor.close()


@case
def a_formatter_after_the_write(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined([f"  line {n}" for n in range(1, 31)]))
    config = CONFIG + (
        "vim.api.nvim_create_autocmd('BufWritePost', { callback = function(ev)\n"
        "  vim.system({ '/usr/bin/sed', '-i', vim.g.suffix, 's/^ *//', ev.match })\n"
        "end })\nvim.g.suffix = '.bak'\n"
    )
    editor = Editor(BINARY, home, file, config=config)
    try:
        editor.input("20Gohere<Esc>:w<CR>")
        lines = [f"line {n}" for n in range(1, 21)] + ["here"] + [f"line {n}" for n in range(21, 31)]
        shows(editor, lines)
        same("cursor", editor.lua("return vim.fn.getline('.')"), "here")
        same("modified", modified(editor), False)
        # The one that the editor waits for.
        editor.lua("vim.cmd('silent !/usr/bin/sed -i.bak s/line/LINE/ %')")
        shows(editor, [line.replace("line", "LINE") for line in lines])
        same("file", file.read_bytes(), joined(editor.text()))
    finally:
        editor.close()


@case
def a_code_action_in_several_files(home: Path) -> None:
    files = [home / f"{name}.txt" for name in "abc"]
    for file in files:
        file.write_bytes(joined(numbered(9)))
    editor = Editor(BINARY, home, files[0])
    try:
        editor.lua("vim.cmd('badd ' .. ...)", str(files[1]))
        editor.lua(
            """local changes = {}
            for _, name in ipairs(...) do
              local place = { line = 2, character = 0 }
              changes[vim.uri_from_fname(name)] = { { range = { start = place, ['end'] = place }, newText = 'action\\n' } }
            end
            vim.lsp.util.apply_workspace_edit({ changes = changes }, 'utf-8')""",
            [str(file) for file in files],
        )
        lines = numbered(9)
        mine = [*lines[:2], "action", *lines[2:]]
        lines[7] = "agent"
        for file in files:
            replace(file, joined(lines))
        for buf in editor.lua("return vim.tbl_filter(vim.api.nvim_buf_is_loaded, vim.api.nvim_list_bufs())"):
            true("the conflict is shown", editor.wait(SHOWN, buf, "conflict") is not None)
            same("the edits of the action", editor.text(buf), mine)
        editor.lua("vim.cmd('silent write!')")
        same("written", files[0].read_bytes(), joined(mine))
        same("shown", editor.lua("return vim.b.rvim_file"), None)
    finally:
        editor.close()


@case
def recovery_from_a_swap_file(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(9)))
    config = CONFIG + "vim.o.updatetime = 100\n"
    editor = Editor(BINARY, home, file, config=config)
    editor.input("ggOmine<Esc>")
    editor.wait("vim.bo.modified")
    editor.lua("vim.cmd('preserve')")
    editor.session.proc.send_signal(signal.SIGKILL)
    editor.session.proc.wait()
    lines = numbered(9)
    lines[4] = "agent"
    file.write_bytes(joined(lines))
    config += "vim.api.nvim_create_autocmd('SwapExists', { callback = function() vim.v.swapchoice = 'r' end })\n"
    editor = Editor(BINARY, home, config=config)
    try:
        editor.lua("vim.cmd('silent edit ' .. ...)", str(file))
        mine = ["mine", *numbered(9)]
        true("the recovered text", editor.wait(SAME, 0, "\n".join(mine)) is not None)
        same("modified", modified(editor), True)
        lines[5] = "agent again"
        file.write_bytes(joined(lines))
        time.sleep(1.5)
        same("the recovered text stays", editor.text(), mine)
    finally:
        editor.close()


@case
def a_configuration_that_watches_too(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(30)))
    config = CONFIG + (
        "posts, calls = 0, 0\n"
        "vim.api.nvim_create_autocmd('FileChangedShellPost', { callback = function() posts = posts + 1 end })\n"
        "vim.api.nvim_create_autocmd('BufReadPost', { callback = function(ev)\n"
        "  watch = vim.uv.new_fs_event()\n"
        "  watch:start(ev.match, {}, vim.schedule_wrap(function() calls = calls + 1 vim.cmd('silent! checktime') end))\n"
        "  every = vim.uv.new_timer()\n"
        "  every:start(1, 3, vim.schedule_wrap(function() vim.cmd('silent! checktime') end))\n"
        "end })\n"
    )
    editor = Editor(BINARY, home, file, config=config)
    try:
        lines = numbered(30)
        for turn in range(20):
            lines[turn] = f"agent {turn}"
            file.write_bytes(joined([*lines, "end"] if turn % 2 else lines))
            shows(editor, [*lines, "end"] if turn % 2 else lines)
            time.sleep(0.05)
            same("events", editor.lua("return posts"), turn + 1)
        got = status(editor)
        same("changes", (got["applied"], got["reloaded"], got["repaired"]), (20, 0, 0))
        same("undo steps", editor.lua("return #vim.fn.undotree().entries"), 1)
    finally:
        editor.close()


@case
def not_in_the_middle_of_a_command(home: Path) -> None:
    file = home / "a.txt"
    file.write_bytes(joined(numbered(30)))
    editor = Editor(BINARY, home, file)
    try:
        lines = numbered(30)

        def change(text: str) -> None:
            lines.insert(0, text)
            file.write_bytes(joined(lines))

        editor.input("10G")
        for keys, end in ((":echo 1", "<CR>"), ("d", "<Esc>"), ('"a', "<Esc>"), ("/line 2", "<Esc>"), ("i", "<Esc>")):
            before = editor.text()
            editor.input(keys)
            time.sleep(0.05)
            change(f"during {keys}")
            time.sleep(0.3)
            if keys in (":echo 1", "d", "/line 2"):
                same(f"the text during {keys}", editor.text(), before)
            editor.input(end)
            shows(editor, lines)
            same("modified", modified(editor), False)
        # Typing goes on where the cursor was, and is an undo step of its own.
        editor.input("<Esc>:call cursor(12, 1)<CR>")
        line = editor.lua("return vim.fn.getline('.')")
        editor.input("i")
        change("during insert")
        shows(editor, lines)
        editor.input("typed <Esc>")
        true("the text is typed", editor.wait("vim.fn.getline('.') == ...", f"typed {line}") is not None)
        editor.input("u")
        shows(editor, lines)
        same("modified after undo", modified(editor), False)
        # A visual selection stays on its lines.
        editor.input("<Esc>15GVjj")
        editor.wait("vim.fn.mode() == 'V'")
        picked = editor.lua("return vim.fn.getregion(vim.fn.getpos('v'), vim.fn.getpos('.'), { type = 'V' })")
        change("during visual")
        shows(editor, lines)
        got = editor.lua("return vim.fn.getregion(vim.fn.getpos('v'), vim.fn.getpos('.'), { type = 'V' })")
        same("selected", got, picked)
    finally:
        editor.close()


@case
def what_an_autocommand_chooses(home: Path) -> None:
    file = home / "a.txt"
    for number, choice in enumerate(("reload", "edit", "", "ask")):
        file.write_bytes(joined(numbered(9)))
        config = CONFIG + (
            "seen = {}\nvim.api.nvim_create_autocmd('FileChangedShell', { callback = function()\n"
            f"  seen[#seen + 1] = vim.v.fcs_reason vim.v.fcs_choice = '{choice}'\nend }})\n"
        )
        editor = Editor(BINARY, home, file, config=config)
        try:
            editor.lua("vim.api.nvim_buf_set_lines(0, 0, 1, false, { 'mine' })")
            mine = editor.text()
            lines = [*numbered(9), "agent"]
            file.write_bytes(joined(lines))
            if choice in ("reload", "edit"):
                shows(editor, lines)
                same("modified", modified(editor), False)
            else:
                true("the conflict is known", editor.wait(SHOWN, 0, "conflict") is not None)
                same("the own text", editor.text(), mine)
                time.sleep(0.1)
                told = "was changed by another" in editor.lua("return vim.fn.execute('messages')")
                same("the message", told, choice == "ask")
            same("asked", editor.lua("return seen"), ["conflict"])
        finally:
            editor.close()


@case
def changed_by_an_autocommand_of_the_read(home: Path) -> None:
    """The lines are not those of the file, as with a compressed one: nvim's way reads it again."""
    file = home / "a.txt"
    file.write_bytes(joined(numbered(9)))
    config = CONFIG + (
        "vim.api.nvim_create_autocmd('BufReadPost', { callback = function()\n"
        "  vim.cmd('silent %s/line/LINE/') vim.bo.modified = false\nend })\n"
    )
    editor = Editor(BINARY, home, file, config=config)
    try:
        time.sleep(0.2)
        file.write_bytes(joined(numbered(12)))
        shows(editor, [line.upper() for line in numbered(12)])
        same("modified", modified(editor), False)
    finally:
        editor.close()


@case
def unload_rename_and_noautoread(home: Path) -> None:
    file, other = home / "a.txt", home / "b.txt"
    file.write_bytes(joined(numbered(9)))
    editor = Editor(BINARY, home, file)
    try:
        time.sleep(0.1)
        editor.lua("vim.cmd('keepalt file ' .. ...)", str(other))
        file.write_bytes(joined(numbered(3)))
        time.sleep(1.2)
        same("another name", editor.text(), numbered(9))
        editor.lua("vim.cmd('silent write')")
        other.write_bytes(joined(numbered(12)))
        shows(editor, numbered(12))
        editor.lua("vim.bo.autoread = false")
        other.write_bytes(joined(numbered(14)))
        time.sleep(0.8)
        same("noautoread", editor.text(), numbered(12))
        editor.lua("vim.cmd('enew | bunload 1')")
        other.write_bytes(joined(numbered(15)))
        time.sleep(0.3)
        editor.lua("vim.bo[1].autoread = true vim.cmd('buffer 1')")
        same("loaded again", editor.text(), numbered(15))
        other.write_bytes(joined(numbered(16)))
        shows(editor, numbered(16))
        editor.lua("vim.cmd('enew | bwipeout 1')")
        other.write_bytes(joined(numbered(17)))
        time.sleep(0.3)
        same("alive", editor.lua("return 1"), 1)
    finally:
        editor.close()


@case
def links(home: Path) -> None:
    real, link = home / "real" / "a.txt", home / "link.txt"
    real.parent.mkdir()
    real.write_bytes(joined(numbered(9)))
    link.symlink_to(real)
    editor = Editor(BINARY, home, link)
    try:
        real.write_bytes(joined(numbered(12)))
        shows(editor, numbered(12))
        replace(real, joined(numbered(14)))
        shows(editor, numbered(14))
        (home / "c.txt").write_bytes(joined(numbered(20)))
        link.unlink()
        link.symlink_to(home / "c.txt")
        shows(editor, numbered(20))
    finally:
        editor.close()


@case
def the_script_of_the_plan(home: Path) -> None:
    script = Path(__file__).with_name("live_files_repro.lua")
    env = editor_env(BINARY, home, DIR=str(home), XDG_STATE_HOME=str(home), XDG_DATA_HOME=str(home))
    command = [str(BINARY), "--headless", "-i", "NONE", "-u", str(script)]
    out = subprocess.run(command, env=env, capture_output=True, text=True, timeout=60).stdout
    lines = [line for line in out.splitlines() if line.startswith(("ok", "FAIL"))]
    true(f"all eight lines are ok:\n{out}", len(lines) == 8 and all(line.startswith("ok") for line in lines))


TRACE = """
events = {}
for _, name in ipairs({ 'FileChangedShell', 'FileChangedShellPost', 'BufReadPost', 'BufReadPre' }) do
  vim.api.nvim_create_autocmd(name, { callback = function(ev)
    events[#events + 1] = name .. ' ' .. vim.v.fcs_reason
  end })
end
"""
SEEN = """
local tree = vim.fn.undotree()
local seen = { vim.api.nvim_buf_get_lines(0, 0, -1, true), vim.bo.modified, events, #tree.entries, tree.seq_cur,
  vim.fn.getcurpos(), vim.b.rvim_file or '', vim.fn.exists(':RvimConflict') }
events = {}
return vim.json.encode(seen)
"""


@case
def as_nvim_without_a_configuration(home: Path) -> None:
    file = home / "a.txt"
    ways = {
        "--clean": ("--clean",),
        "-u NONE": ("-u", "NONE"),
        "noautoread": ("-u", str(home / "off.lua")),
    }
    (home / "off.lua").write_text("vim.o.autoread = false")
    for way, options in ways.items():
        seen = []
        for binary in (Path(oracle_path()), BINARY):
            file.write_bytes(joined(numbered(30)))
            os.utime(file, (1e9, 1e9))
            editor = Editor(binary, home, file, options=(*options, "-n"))
            got = []
            try:
                editor.lua(TRACE)
                editor.lua("vim.api.nvim_win_set_cursor(0, { 20, 0 })")
                for number, edit in enumerate(("", "x", "")):
                    if edit:
                        editor.input(edit)
                    file.write_bytes(joined(["agent", *numbered(20 + number)]))
                    os.utime(file, (2e9 + number, 2e9))
                    time.sleep(0.9)
                    got.append(json.loads(editor.lua(SEEN)))
                    editor.session.request_later("nvim_command", ["silent! checktime"])
                    time.sleep(0.2)
                    editor.input("<CR>")
                    got.append(json.loads(editor.lua(SEEN)))
            finally:
                editor.close()
            seen.append(got)
        for step, (want, got) in enumerate(zip(*seen)):
            same(f"{way}, step {step}", got, want)


def main() -> int:
    global BINARY
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    BINARY = Path(sys.argv[1]).resolve()
    failures = 0
    for name in sys.argv[2:] or CASES:
        start = time.monotonic()
        with Folder() as home:
            try:
                CASES[name](home)
                result = "ok"
            except PROBLEMS as problem:
                failures += 1
                result = f"FAIL {type(problem).__name__}: {problem}"
            finally:
                Editor.close_all()
        print(f"{name} ({time.monotonic() - start:.1f} s): {result}", flush=True)
    print(f"{failures} of {len(sys.argv[2:] or CASES)} cases failed")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
