"""Verify command Host structs P4d: removed command Host structs/statics stay removed."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
CMD = ROOT / 'crates/command/src'
REMOVED = {
    'FileEditHost': 'reovim_file_edit_host',
    'DispatchHost': 'reovim_dispatch_host',
    'NormalCommandHost': 'reovim_normal_command_host',
    'CommandlineHost': 'reovim_commandline_host',
}
# Ceiling on no_mangle/export_name counts (may only decrease in later Pass C PRs).
NO_MANGLE = {
    'command/ex_docmd_retired.rs': 15,
    'command/ex_cmds_retired.rs': 34,
    'command/normal.rs': 3,
    'command/dispatch.rs': 0,
    'command/file_edit.rs': 0,
    'command/commandline.rs': 0,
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
        raise SystemExit('command host structs p4d regression: ' + ', '.join(bad))
    print(f'command host structs p4d verify: {len(REMOVED)} structs/statics stay removed')


if __name__ == '__main__':
    main()
