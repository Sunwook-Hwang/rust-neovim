"""The queue/packer/runtime contract scripts must create their whole output path.

Each script writes below build/<family>/<name>.  Nothing else in the tree
creates build/<family>, so a script that calls mkdir() without parents=True
stops with FileNotFoundError on a tree where that family has not run before.
"""
import ast
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = [
    'event_part_queue_contracts',
    'event_queue_supplement_contracts',
    'event_queue_supplement_runtime',
    'rpc_ab_contracts',
    'rpc_containers_contracts',
    'rpc_serialization_contracts',
    'rpc_three_packer',
    'rpc_three_queue',
    'rpc_three_runtime',
]


def output_mkdirs(tree):
    for node in ast.walk(tree):
        if (isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute)
                and node.func.attr == 'mkdir'
                and isinstance(node.func.value, ast.Name) and node.func.value.id == 'out'):
            yield node


failures = []
for name in SCRIPTS:
    calls = list(output_mkdirs(ast.parse((ROOT / 'tests' / (name + '.py')).read_text())))
    assert calls, name
    for call in calls:
        parents = [k.value for k in call.keywords if k.arg == 'parents']
        if not (parents and isinstance(parents[0], ast.Constant) and parents[0].value is True):
            failures.append(f'{name}.py:{call.lineno}: out.mkdir() without parents=True')
assert not failures, '\n'.join(failures)
# Check top-level, literal build paths throughout the test suite, including
# benchmark scripts that take arguments or require historical binaries.
def path_parts(node):
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div):
        if isinstance(node.right, ast.Constant) and isinstance(node.right.value, str):
            return path_parts(node.left) + list(Path(node.right.value).parts)
    return []

checked = 0
for script in sorted((ROOT / 'tests').glob('*.py')):
    paths = {}
    for stmt in ast.parse(script.read_text()).body:
        if isinstance(stmt, ast.Assign):
            for target in stmt.targets:
                if isinstance(target, ast.Name):
                    paths[target.id] = path_parts(stmt.value)
        if not isinstance(stmt, ast.Expr) or not isinstance(stmt.value, ast.Call):
            continue
        call = stmt.value
        if not isinstance(call.func, ast.Attribute) or call.func.attr != 'mkdir':
            continue
        obj = call.func.value
        parts = paths.get(obj.id, []) if isinstance(obj, ast.Name) else path_parts(obj)
        if parts[:1] == ['build'] and len(parts) >= 3:
            checked += 1
            assert any(k.arg == 'parents' and isinstance(k.value, ast.Constant)
                       and k.value.value is True for k in call.keywords), f'{script.name}:{call.lineno}'
print(f'{checked} nested build directory calls and {len(SCRIPTS)} contract scripts checked')
