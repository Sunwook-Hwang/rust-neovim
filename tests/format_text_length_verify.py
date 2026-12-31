#!/usr/bin/env python3
"""A text that has a length is a byte slice, never a C pointer that something runs `strlen` on.

`FormatArg::from_ptr` looks for a NUL before the length is applied. The text behind a length is a part of a
longer one or an empty slice whose pointer is dangling: json_decode([]) crashed that way in release builds. The message functions take `&[u8]` or `&CStr` for the
same reason: a pointer turned into a `&CStr` in their arguments must be a C string, not a part of a text.
"""
import re
import sys
from pathlib import Path

from unsafe_ratchet_guard import mask_non_code

ROOT = Path(__file__).resolve().parents[1]
CALL = re.compile(r'FormatArg::from_ptr\(')
# An argument that is a length, right before the pointer.
LENGTH = re.compile(r'Signed\(([^;]*)\),\s*(?:[a-z_]+::)*$')


def bad(text: str) -> list[int]:
    found = []
    for call in CALL.finditer(text):
        before = text[max(0, call.start() - 400):call.start()]
        length = LENGTH.search(before[before.rfind('Signed('):]) if 'Signed(' in before else None
        if length and re.search(r'\b(len|length|n)\b', length[1]):
            found.append(text.count('\n', 0, call.start()) + 1)
    return found

# The functions of message.rs that show or keep a text.
MESSAGE = re.compile(
    r'\b(?:msg_(?:puts|outtrans|multiline|keep|prt_line|progress|trunc|strtrunc|make|home_replace)\w*|msg_cstr'
    r'|(?:emsg|iemsg|filtered|verb_msg|give_warning)_cstr|(?:set_keep_msg|do_dialog|vim_dialog|str2special)_bytes'
    r'|with_str2special|trunc_string_into)\('
)
FROM_PTR = re.compile(r'CStr::from_ptr\(')
FUNCTION = re.compile(r'\bfn\s+\w+[^({;]*\(')
POINTER = re.compile(r'\b(\w+)\s*:\s*\*(?:const|mut)\s+(?:u8|c_char|i8)\s*,\s*\w*(?:len|length|size)\w*\s*:')


def closing(text: str, start: int) -> int:
    """The end of the bracket that opens right before `start`."""
    depth = 1
    for at in range(start, len(text)):
        depth += (text[at] in '([{') - (text[at] in ')]}')
        if depth == 0:
            return at
    return len(text)


def bad_message_text(text: str) -> list[int]:
    """Lines where a message function gets a C string made of a slice, an API string or a (pointer, length)."""
    if not MESSAGE.search(text):
        return []
    code = mask_non_code(text)
    parts = {}
    for function in FUNCTION.finditer(code):
        end = closing(code, function.end())
        names = POINTER.findall(code[function.end():end])
        if names:
            brace = code.find('{', end)
            parts[brace, closing(code, brace + 1)] = names
    found = set()
    for call in MESSAGE.finditer(code):
        end = closing(code, call.end())
        for made in FROM_PTR.finditer(code, call.end(), end):
            pointer = re.sub(r'\s', '', code[made.end():closing(code, made.end())])
            pointer = re.sub(r'(?:\.cast(?:_mut|_const)?(?:::<[^>]*>)?\(\))+$', '', pointer).strip('()')
            has_length = pointer.endswith(('.as_ptr', '.as_mut_ptr', '.data')) or any(
                begin < call.start() < stop and pointer in names for (begin, stop), names in parts.items()
            )
            if has_length:
                found.add(code.count('\n', 0, made.start()) + 1)
    return sorted(found)


def main() -> int:
    probe = 'semsg_fmt(f, &[FormatArg::Signed(i64::from(length)),\n    crate::message::FormatArg::from_ptr(text)])'
    assert bad(probe) == [2], 'the check does not see what it is for'
    for probe in (
        'fn f(b: &[u8]) { msg_puts_bytes(CStr::from_ptr(b.as_ptr().cast()).to_bytes()) }',
        'fn f(s: ApiString) { message::msg_cstr(\n CStr::from_ptr(s.data.cast()), 0) }',
        'fn f(text: *const u8, len: i32) { msg_outtrans_bytes(CStr::from_ptr(text.cast()).to_bytes(), 0, false) }',
    ):
        assert bad_message_text(probe), f'the check does not see {probe}'
    assert not bad_message_text('fn f(s: *const u8, hl: i32) { msg_cstr(CStr::from_ptr(s.cast()), hl) }')
    files = sorted((ROOT / 'crates').rglob('*.rs'))
    assert len(files) > 300, len(files)
    wrong = [f'{f.relative_to(ROOT)}:{line}' for f in files for line in bad(f.read_text())]
    for place in wrong:
        print(f'{place}: a length and a C pointer; pass FormatArg::Bytes(slice)', file=sys.stderr)
    texts = [f'{f.relative_to(ROOT)}:{line}' for f in files for line in bad_message_text(f.read_text())]
    for place in texts:
        print(f'{place}: a message text with a length goes through strlen; pass the slice', file=sys.stderr)
    wrong += texts
    print(f'format_text_length_verify: {len(files)} files, {len(wrong)} wrong')
    return bool(wrong)


if __name__ == '__main__':
    sys.exit(main())
