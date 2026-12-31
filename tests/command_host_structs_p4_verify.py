"""Verify command Host structs P4: removed command Host structs/statics stay removed."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
CMD = ROOT / 'crates/command/src'
REMOVED = {
    'RedirectionHost': 'reovim_redirection_host',
    'RestartHost': 'reovim_command_restart_host',
    'ExecutionHost': 'reovim_command_execution_host',
    'FilenameHost': 'reovim_filename_host',
    'ShellControllerHost': 'reovim_shell_controller_host',
}
# no_mangle/export_name counts per file must not exceed ceiling.
NO_MANGLE = {
    'command/redirection.rs': 0,
    'command/restart.rs': 0,
    'command/execution.rs': 0,
    'command/filename.rs': 0,
    'command/shell_controller.rs': 0,
}
NM = re.compile(r'#\[unsafe\((?:no_mangle|export_name\s*=\s*"[^"]+")\)\]')


def main():
    command = CMD / 'command'
    bad = []
    for path in command.rglob('*.rs'):
        text = path.read_text()
        for struct, static in REMOVED.items():
            if re.search(r'\bstruct\s+' + struct + r'\b', text):
                bad.append(f'{path.name}: struct {struct}')
    for path in [*SRC.rglob('*.rs'), *CMD.rglob('*.rs')]:
        text = path.read_text()
        for static in REMOVED.values():
            if re.search(r'\b' + static + r'\b', text):
                bad.append(f'{path.relative_to(ROOT)}: {static}')
    for rel, count in NO_MANGLE.items():
        got = len(NM.findall((CMD / rel).read_text()))
        if got != count:
            bad.append(f'{rel}: no_mangle {got} != {count}')
    if bad:
        raise SystemExit('command host structs p4 regression: ' + ', '.join(bad))
    print(f'command host structs p4 verify: {len(REMOVED)} structs/statics stay removed')


if __name__ == '__main__':
    main()
