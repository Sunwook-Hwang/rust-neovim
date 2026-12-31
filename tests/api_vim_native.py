"""Read original vim API identities despite nested macro return types."""
from pathlib import Path
import tempfile
from foundations_native import functions


def vim_functions(path):
    original = Path(path).read_text()
    macro = "ArrayOf(DictAs(get_keymap))"
    source = original.replace(macro, "Array" + " " * (len(macro) - 5))
    with tempfile.NamedTemporaryFile(mode="w+", suffix=".c") as file:
        file.write(source)
        file.flush()
        entries = functions(file.name)
    result = {}
    for name, (start, end, signature, body, whole) in entries.items():
        brace = start + whole.index("{")
        result[name] = (
            start, end, original[start:brace].strip(),
            original[brace + 1:end - 1], original[start:end],
        )
    return result
