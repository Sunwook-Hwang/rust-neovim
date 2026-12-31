"""Verify Pass B-2: removed command Host fn-pointer fields stay removed."""
from pathlib import Path
import re

SRC = Path(__file__).resolve().parents[1] / 'crates/command/src/command'
REMOVED = {
    "CommandlineHost": [
        "func_level",
        "func_name",
        "func_breakpoint"
    ],
    "DispatchHost": [
        "set_eventignore",
        "free_regexp",
        "redirecting",
        "modifiable",
        "locked_message",
        "folding",
        "buffer_pattern",
        "user_command",
        "preview_namespace"
    ],
    "DisplayHost": [
        "append",
        "title"
    ],
    "EditingHost": [
        "write",
        "enter_cleanup",
        "leave_cleanup",
        "check_argument"
    ],
    "FeatureHost": [
        "autocmd"
    ],
    "FileHost": [
        "bang"
    ],
    "LifecycleHost": [
        "cursor_valid",
        "cursor",
        "peek"
    ],
    "LookupHost": [
        "fatal"
    ],
    "NavigationHost": [
        "goto_buffer",
        "command",
        "prepare",
        "valid_window",
        "validate",
        "enter",
        "delete",
        "close",
        "text_locked",
        "buffer_locked",
        "layout_locked",
        "goto_window",
        "close_others",
        "width",
        "height",
        "resize",
        "valid_tab",
        "move_tab",
        "find_tab",
        "closed_pre",
        "beep"
    ],
    "NormalCommandHost": [
        "stuff_empty",
        "normal",
        "mouse"
    ],
    "OperationHost": [
        "mark",
        "begin",
        "breakcheck",
        "delete",
        "join",
        "beep",
        "preview",
        "undo"
    ],
    "RangeHost": [
        "quickfix_index",
        "quickfix_size",
        "error"
    ],
    "RestartHost": [
        "string",
        "server_stop"
    ],
    "ServiceHost": [
        "start",
        "goto_byte",
        "redo",
        "float_remove",
        "popup"
    ],
    "SettingHost": [
        "source",
        "autocmd",
        "message",
        "load_colors",
        "highlight"
    ],
    "UiCommandHost": [
        "active"
    ]
}


def main():
    bodies = {}
    for path in SRC.rglob('*.rs'):
        for m in re.finditer(r'pub(?:\([^)]*\))?\s+struct\s+(\w+Host)\s*\{([^}]*)\}', path.read_text(), re.S):
            bodies[m.group(1)] = m.group(2)
    bad = [f'{h}.{f}' for h, fs in REMOVED.items() for f in fs
           if re.search(r'^\s*pub\s+' + f + r'\s*:', bodies.get(h, ''), re.M)]
    if bad:
        raise SystemExit('fn-pointer field reintroduced: ' + ', '.join(bad))
    print(f'passb2 command host verify: {sum(map(len, REMOVED.values()))} fields stay removed')


if __name__ == '__main__':
    main()
