"""Verify command Host structs P4c: removed command Host structs/statics stay removed."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
CMD = ROOT / 'crates/command/src'
REMOVED = {
    'UiCommandHost': 'reovim_ui_command_host',
    'FeatureHost': 'reovim_ex_feature_host',
    'LineHost': 'reovim_ex_line_host',
    'ParserHost': 'reovim_command_parser_host',
    'DirectoryHost': 'reovim_directory_host',
    'EditingHost': 'reovim_editing_host',
}
# Three no_mangle Host statics (line, parser, editing) were deleted with their structs
# (Host static no_mangle 동반 삭제 — 2면 승인); no function exports changed.
NO_MANGLE = {
    'command/ex_docmd_retired.rs': 16,
    'command/lines.rs': 0,
    'command/parser.rs': 0,
}
NM = re.compile(r'#\[unsafe\((?:no_mangle|export_name\s*=\s*"[^"]+")\)\]')


def main():
    bad = []
    for path in (CMD / 'command').rglob('*.rs'):
        text = path.read_text()
        for struct in REMOVED:
            if re.search(r'\bstruct\s+' + struct + r'\b', text):
                bad.append(f'{path.name}: struct {struct}')
    for path in [*SRC.rglob('*.rs'), *CMD.rglob('*.rs')]:
        text = path.read_text()
        for static in REMOVED.values():
            if re.search(r'\b' + static + r'\b', text):
                bad.append(f'{path.relative_to(ROOT)}: {static}')
    for rel, count in NO_MANGLE.items():
        got = len(NM.findall((CMD / rel).read_text()))
        if got > count:
            bad.append(f'{rel}: no_mangle {got} > {count}')
    if bad:
        raise SystemExit('command host structs p4c regression: ' + ', '.join(bad))
    print(f'command host structs p4c verify: {len(REMOVED)} structs/statics stay removed')


if __name__ == '__main__':
    main()
