#!/usr/bin/env python3
"""Declarative, idempotent crate-split codemod and contract verifier.

Driven by `scripts/crate_split_manifest.json`.
Contract:
  - Module -> crate table lives as data in `scripts/crate_split_manifest.json`.
  - `apply <crate-id>` creates crate skeleton + Cargo.toml + lib.rs (with R4
    `pub(crate) use` re-export aliases), runs `git mv`, and updates workspace
    `Cargo.toml` and `crates/core/Cargo.toml` idempotently.
  - NEVER edits moved file contents (`git diff -M` 100% similarity).
  - `--check` validates strict DAG ordering, disjointness, and workspace wiring.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path


def load_manifest(root: Path) -> dict:
    mpath = root / "scripts" / "crate_split_manifest.json"
    if not mpath.is_file():
        raise SystemExit(f"Missing manifest: {mpath}")
    return json.loads(mpath.read_text())


def save_manifest(root: Path, data: dict) -> None:
    mpath = root / "scripts" / "crate_split_manifest.json"
    mpath.write_text(json.dumps(data, indent=2) + "\n")


def check_manifest(root: Path) -> int:
    data = load_manifest(root)
    crates = data.get("crates", [])
    by_name = {}
    errors = []

    for c in crates:
        name = c["name"]
        if name in by_name:
            errors.append(f"Duplicate crate name: {name}")
        by_name[name] = c

    # 1. Strict DAG: every workspace crate dep must be at a strictly lower layer
    for c in crates:
        layer = c["layer"]
        for dep in c.get("deps", []):
            if dep in by_name:
                dep_layer = by_name[dep]["layer"]
                if dep_layer >= layer:
                    errors.append(
                        f"DAG violation: {c['name']} (L{layer}) depends on {dep} (L{dep_layer})"
                    )

    # 2. Disjoint src/dst paths across all crates
    seen_src = {}
    seen_dst = {}
    for c in crates:
        for mod in c.get("modules", []):
            src, dst = mod["src"], mod["dst"]
            if src in seen_src:
                errors.append(f"Duplicate src {src} in {seen_src[src]} and {c['name']}")
            seen_src[src] = c["name"]
            if dst in seen_dst:
                errors.append(f"Duplicate dst {dst} in {seen_dst[dst]} and {c['name']}")
            seen_dst[dst] = c["name"]

    # 3. Verify moved files & workspace registration
    ws_toml_path = root / "Cargo.toml"
    core_toml_path = root / "crates" / "core" / "Cargo.toml"
    state_toml_path = root / "crates" / "state" / "Cargo.toml"
    ws_text = ws_toml_path.read_text() if ws_toml_path.is_file() else ""
    core_text = core_toml_path.read_text() if core_toml_path.is_file() else ""
    state_text = state_toml_path.read_text() if state_toml_path.is_file() else ""
    dep_text = core_text + "\n" + state_text

    for c in crates:
        moved_mods = [m for m in c.get("modules", []) if m.get("moved")]
        if not moved_mods:
            continue
        crate_dir = root / c["dir"]
        if not (crate_dir / "Cargo.toml").is_file():
            errors.append(f"Moved crate missing Cargo.toml: {c['dir']}/Cargo.toml")
        if not (crate_dir / "src" / "lib.rs").is_file():
            errors.append(f"Moved crate missing src/lib.rs: {c['dir']}/src/lib.rs")
        if f'"{c["dir"]}"' not in ws_text:
            errors.append(f"Workspace Cargo.toml missing member \"{c['dir']}\"")
        if c["name"] != "reovim-core" and f'{c["name"]} =' not in dep_text:
            errors.append(f"crates/core or crates/state Cargo.toml missing dependency {c['name']}")
        for m in moved_mods:
            src_p = root / m["src"]
            dst_p = root / m["dst"]
            if not dst_p.exists():
                errors.append(f"Moved target missing: {m['dst']}")
            # A "facade" entry keeps a thin re-export shim at the old core path.
            if src_p.exists() and not m.get("facade"):
                errors.append(f"Moved source still exists: {m['src']}")

    if errors:
        for e in errors:
            print(f"ERROR: {e}", file=sys.stderr)
        return 1
    print(f"crate_split --check: OK ({len(crates)} crates in DAG)")
    return 0


def check_similarity(root: Path, base_ref: str) -> int:
    res = subprocess.run(
        ["git", "diff", "-M", "--raw", base_ref],
        cwd=str(root),
        text=True,
        capture_output=True,
        check=True,
    )
    bad = []
    moved = 0
    for line in res.stdout.splitlines():
        parts = line.split("\t")
        if len(parts) < 3:
            continue
        status = parts[0].split()[-1]
        if status.startswith("R") and parts[2].endswith(".rs"):
            moved += 1
            pct = int(status[1:])
            if pct < 100:
                bad.append((pct, parts[1], parts[2]))
    if bad:
        for pct, src, dst in bad:
            print(f"ERROR: moved file similarity {pct}% < 100%: {src} -> {dst}", file=sys.stderr)
        return 1
    print(f"crate_split --check-similarity: OK ({moved} moved .rs files at R100)")
    return 0


def render_crate_cargo_toml(crate: dict, all_by_name: dict) -> str:
    lines = [
        "[package]",
        f'name = "{crate["name"]}"',
        'version = "0.1.0"',
        'edition = "2024"',
        "publish = false",
        "",
        "[dependencies]",
    ]
    for dep in crate.get("deps", []):
        if dep in all_by_name:
            dep_dir = Path(all_by_name[dep]["dir"]).name
            lines.append(f'{dep} = {{ path = "../{dep_dir}" }}')
        else:
            lines.append(dep)
    return "\n".join(lines) + "\n"


def render_crate_lib_rs(crate: dict) -> str:
    lines = [
        f"//! Layer L{crate['layer']} crate `{crate['name']}` (generated by `scripts/crate_split.py`).",
        "#![allow(clippy::missing_safety_doc, clippy::new_without_default)]",
        "",
    ]
    for alias in crate.get("reexport_aliases", []):
        lines.append(alias)
    if crate.get("reexport_aliases"):
        lines.append("")
    for mod in crate.get("pub_mods", []):
        lines.append(f"pub mod {mod};")
    return "\n".join(lines) + "\n"


def ensure_workspace_member(root: Path, crate_dir: str) -> None:
    ws_path = root / "Cargo.toml"
    text = ws_path.read_text()
    if f'"{crate_dir}"' in text:
        return
    m = re.search(r"(members\s*=\s*\[)([^\]]*)(\])", text, re.DOTALL)
    if not m:
        raise SystemExit("Could not find [workspace] members in Cargo.toml")
    inner = m.group(2).strip()
    items = [x.strip() for x in inner.split(",") if x.strip()]
    items.append(f'"{crate_dir}"')
    items = sorted(set(items))
    replacement = f"{m.group(1)}{', '.join(items)}{m.group(3)}"
    ws_path.write_text(text[: m.start()] + replacement + text[m.end() :])


def ensure_core_dependency(root: Path, crate_name: str, crate_dir: str) -> None:
    core_toml = root / "crates" / "core" / "Cargo.toml"
    text = core_toml.read_text()
    if f"{crate_name} =" in text:
        return
    rel_dir = Path(crate_dir).name
    dep_line = f'{crate_name} = {{ path = "../{rel_dir}" }}\n'
    if "[dependencies]" not in text:
        raise SystemExit("Could not find [dependencies] in crates/core/Cargo.toml")
    idx = text.index("[dependencies]") + len("[dependencies]")
    nl = text.find("\n", idx)
    insert_at = nl + 1 if nl != -1 else len(text)
    core_toml.write_text(text[:insert_at] + dep_line + text[insert_at:])


def apply_crate(root: Path, crate_id: str) -> int:
    data = load_manifest(root)
    crates = data.get("crates", [])
    by_name = {c["name"]: c for c in crates}
    target = next((c for c in crates if c["id"] == crate_id or c["name"] == crate_id), None)
    if target is None:
        print(f"ERROR: unknown crate id '{crate_id}'", file=sys.stderr)
        return 1

    crate_dir = root / target["dir"]
    (crate_dir / "src").mkdir(parents=True, exist_ok=True)

    cargo_toml = crate_dir / "Cargo.toml"
    desired_cargo = render_crate_cargo_toml(target, by_name)
    if not cargo_toml.is_file() or cargo_toml.read_text() != desired_cargo:
        cargo_toml.write_text(desired_cargo)

    lib_rs = crate_dir / "src" / "lib.rs"
    desired_lib = render_crate_lib_rs(target)
    if not lib_rs.is_file() or lib_rs.read_text() != desired_lib:
        lib_rs.write_text(desired_lib)

    moved_any = False
    for mod in target.get("modules", []):
        src_p = root / mod["src"]
        dst_p = root / mod["dst"]
        if src_p.exists() and not dst_p.exists():
            dst_p.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(
                ["git", "mv", str(mod["src"]), str(mod["dst"])],
                cwd=str(root),
                check=True,
            )
            mod["moved"] = True
            moved_any = True
        elif dst_p.exists() and not src_p.exists():
            if not mod.get("moved"):
                mod["moved"] = True
                moved_any = True

    ensure_workspace_member(root, target["dir"])
    if target["name"] != "reovim-core":
        ensure_core_dependency(root, target["name"], target["dir"])

    if target.get("modules") and all(m.get("moved") for m in target["modules"]):
        if target["status"] != "moved":
            target["status"] = "moved"
            moved_any = True
    elif any(m.get("moved") for m in target.get("modules", [])):
        if target["status"] == "planned":
            target["status"] = "bootstrapped"
            moved_any = True

    if moved_any:
        save_manifest(root, data)

    print(f"crate_split apply {target['name']}: OK")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Layered crate-split codemod and verifier")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--check", action="store_true", help="Validate manifest DAG and wiring")
    parser.add_argument("--check-similarity", metavar="REF", help="Verify R100 similarity vs git ref")
    sub = parser.add_subparsers(dest="cmd")
    p_apply = sub.add_parser("apply", help="Idempotently apply a crate move from the manifest")
    p_apply.add_argument("crate_id", help="Crate id or package name from manifest")

    args = parser.parse_args()
    root = args.root.resolve()

    if args.check:
        return check_manifest(root)
    if args.check_similarity:
        return check_similarity(root, args.check_similarity)
    if args.cmd == "apply":
        return apply_crate(root, args.crate_id)

    parser.print_help()
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
