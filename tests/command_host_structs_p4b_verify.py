"""Verify command Host structs P4b: removed Host structs/statics/fields stay removed."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
CMD = ROOT / 'crates/command/src'
REMOVED = {
    'SubstitutionHost': 'reovim_substitution_host',
    'WriteControllerHost': 'reovim_write_controller_host',
    'SettingHost': 'reovim_setting_host',
}
# Fields removed from surviving Host structs.
# FileEditHost (P4d) and SettingHost (Wave 1B) are fully dismantled.
REMOVED_FIELDS = {}
NM = re.compile(r'#\[unsafe\((?:no_mangle|export_name\s*=\s*"[^"]+")\)\]')
# no_mangle/export_name counts per file must not change in this pass.
NO_MANGLE = {
    'command/substitution.rs': 0,
    'command/write_controller.rs': 0,
    'command/file_edit.rs': 0,
    'command/settings.rs': 0,
}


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
    for (rel, struct), fields in REMOVED_FIELDS.items():
        text = (CMD / rel).read_text()
        if re.search(r'pub struct ' + struct + r'\(pub u8\);', text):
            continue
        body = re.search(r'pub struct ' + struct + r'\s*\{(.*?)\n\}', text, re.S)
        if body is None:
            bad.append(f'{rel}: struct {struct} missing')
            continue
        for field in fields:
            if re.search(r'\bpub ' + field + r':', body.group(1)):
                bad.append(f'{struct}.{field}')
    for rel, count in NO_MANGLE.items():
        got = len(NM.findall((CMD / rel).read_text()))
        if got != count:
            bad.append(f'{rel}: no_mangle {got} != {count}')
    if bad:
        raise SystemExit('command host structs p4b regression: ' + ', '.join(bad))
    print(f'command host structs p4b verify: {len(REMOVED)} structs and '
          f'{sum(map(len, REMOVED_FIELDS.values()))} fields stay removed')


if __name__ == '__main__':
    main()
