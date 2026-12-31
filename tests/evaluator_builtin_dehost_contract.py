#!/usr/bin/env python3
"""Pin the evaluator builtin host retirement: the removed *Host structs stay gone."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
EVALUATOR = ROOT / "crates/expr/src/value/expression/evaluator"

# file -> host structs this file used to define and must no longer define.
RETIRED = {
    "capture.rs": ["CaptureHost"],
    "channel_builtins.rs": ["ChannelBuiltinHost", "JobWaitHost"],
    "context_builtins.rs": ["ContextBuiltinHost"],
    "datetime.rs": ["DateTimeHost"],
    "environment.rs": ["EnvironmentHost"],
    "features.rs": ["FeatureHost"],
    "input_builtins.rs": ["InputBuiltinHost"],
    "job_environment.rs": ["Host"],
    "job_start.rs": ["Host"],
    "region_builtins.rs": ["Host"],
    "registers.rs": ["RegisterHost"],
    "remaining_builtins.rs": ["SearchFlagHost"],
    "rpc_builtins.rs": ["Host", "ServerHost"],
    "screen_builtins.rs": ["ScreenBuiltinHost"],
    "search_builtins.rs": ["Host"],
    "services.rs": ["ServiceBuiltinHost"],
    "spell_builtins.rs": ["SpellBuiltinHost"],
    "syntax_builtins.rs": ["SyntaxBuiltinHost"],
    "text_builtins.rs": ["TextBuiltinHost"],
    "viewport_builtins.rs": ["Host"],
    "wait_builtin.rs": ["Host"],
}


def main():
    failures = []
    names = {n for ns in RETIRED.values() for n in ns if n != "Host"}
    for file, structs in RETIRED.items():
        text = (EVALUATOR / file).read_text()
        for name in structs:
            if re.search(r"\bstruct\s+" + name + r"\b", text):
                failures.append(f"{file}: struct {name} reintroduced")
    # Named hosts must not reappear anywhere under the evaluator either.
    for path in sorted(EVALUATOR.rglob("*.rs")):
        text = path.read_text()
        for name in sorted(names):
            if re.search(r"\b" + name + r"\b", text):
                failures.append(f"{path.relative_to(ROOT)}: {name} referenced")
    if failures:
        raise SystemExit("\n".join(failures))
    print(f"evaluator builtin dehost contract: {sum(map(len, RETIRED.values()))} hosts stay retired")


if __name__ == "__main__":
    main()
