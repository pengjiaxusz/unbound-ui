#!/usr/bin/env python3
"""Unified local and CI test partition planner and runner for unbound-ui."""

# 声明式测试分区规划与执行脚本（本机 just 与 GitHub Actions CI 共用单一事实源）。
# 仅使用 Python 3 标准库，避免在轻量化 plan job 中触发 Rust 工具链安装。

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

try:
    import tomllib  # type: ignore[import-not-found]
except ModuleNotFoundError:  # pragma: no cover - Python < 3.11 回退分支
    tomllib = None

REPO_ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = REPO_ROOT / ".config" / "test-partitions.json"


def load_toml(path: Path) -> dict:
    """Parse a TOML file using stdlib tomllib (or minimal fallback parser)."""
    raw = path.read_text(encoding="utf-8")
    if tomllib is not None:
        return tomllib.loads(raw)
    # 极简回退解析器：仅用于兼容旧版 Python 3.10 环境读取包名与成员列表
    data: dict = {}
    name_match = re.search(r'^name\s*=\s*"([^"]+)"', raw, re.MULTILINE)
    if name_match:
        data["package"] = {"name": name_match.group(1)}
    members_match = re.search(r"members\s*=\s*\[(.*?)\]", raw, re.DOTALL)
    if members_match:
        members = re.findall(r'"([^"]+)"', members_match.group(1))
        data["workspace"] = {"members": members}
    return data


def load_config() -> dict:
    """Load the declarative test partition manifest."""
    if not CONFIG_PATH.is_file():
        raise SystemExit(f"Partition config not found: {CONFIG_PATH}")
    return json.loads(CONFIG_PATH.read_text(encoding="utf-8"))


def discover_workspace() -> tuple[dict[str, Path], dict[str, set[str]]]:
    """Build workspace package map and internal dependency graph (including dev/target deps)."""
    root_toml = load_toml(REPO_ROOT / "Cargo.toml")
    members: list[str] = root_toml.get("workspace", {}).get("members", [])

    pkg_dirs: dict[str, Path] = {}
    raw_manifests: dict[str, tuple[Path, dict, str]] = {}

    for rel in members:
        member_dir = REPO_ROOT / rel
        manifest_path = member_dir / "Cargo.toml"
        if not manifest_path.is_file():
            continue
        parsed = load_toml(manifest_path)
        pkg_name = parsed.get("package", {}).get("name")
        if not pkg_name:
            continue
        pkg_dirs[pkg_name] = Path(rel)
        raw_manifests[pkg_name] = (
            manifest_path,
            parsed,
            manifest_path.read_text(encoding="utf-8"),
        )

    workspace_names = set(pkg_dirs.keys())
    deps_map: dict[str, set[str]] = {name: set() for name in workspace_names}

    for pkg_name, (_path, parsed, raw_text) in raw_manifests.items():
        if tomllib is not None:
            dep_tables: list[dict] = []
            for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                tbl = parsed.get(key)
                if isinstance(tbl, dict):
                    dep_tables.append(tbl)
            targets = parsed.get("target", {})
            if isinstance(targets, dict):
                for target_cfg in targets.values():
                    if not isinstance(target_cfg, dict):
                        continue
                    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                        tbl = target_cfg.get(key)
                        if isinstance(tbl, dict):
                            dep_tables.append(tbl)
            for tbl in dep_tables:
                for dep_key, dep_val in tbl.items():
                    actual = dep_key
                    if isinstance(dep_val, dict) and isinstance(dep_val.get("package"), str):
                        actual = dep_val["package"]
                    if actual in workspace_names and actual != pkg_name:
                        deps_map[pkg_name].add(actual)
        else:
            # 回退模式通过正则提取内部依赖名
            for m in re.finditer(r"^\s*([a-zA-Z0-9_-]+)(?:\.workspace)?\s*=", raw_text, re.MULTILINE):
                candidate = m.group(1)
                if candidate in workspace_names and candidate != pkg_name:
                    deps_map[pkg_name].add(candidate)

    return pkg_dirs, deps_map


def resolve_partitions(config: dict, pkg_dirs: dict[str, Path]) -> list[dict]:
    """Attach any unregistered workspace crates to the fallback partition with a warning."""
    partitions = [dict(p, packages=list(p["packages"])) for p in config["partitions"]]
    excluded = set(config.get("exclude_from_tests", []))
    assigned: set[str] = set()
    for part in partitions:
        assigned.update(part["packages"])

    missing = sorted(set(pkg_dirs.keys()) - assigned - excluded)
    if missing:
        fallback_name = config.get("fallback_partition", partitions[0]["name"])
        target = next((p for p in partitions if p["name"] == fallback_name), partitions[0])
        target["packages"].extend(missing)
        print(
            f"Warning: unregistered workspace crates routed to '{target['name']}': {', '.join(missing)}",
            file=sys.stderr,
        )
    return partitions


def git_changed_files(base: str | None, head: str, include_working_tree: bool) -> list[str] | None:
    """Return changed repo-relative paths, or None if base ref cannot be resolved."""
    files: set[str] = set()
    if base:
        if re.fullmatch(r"0+", base):
            return None
        verify = subprocess.run(
            ["git", "rev-parse", "--verify", "--quiet", f"{base}^{{commit}}"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
        )
        if verify.returncode != 0:
            return None
        diff_range = f"{base}...{head}"
        proc = subprocess.run(
            ["git", "diff", "--name-only", diff_range],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
        )
        if proc.returncode != 0:
            # 浅克隆场景下三点 diff 可能缺少 merge-base，回退到两点 diff
            proc = subprocess.run(
                ["git", "diff", "--name-only", base, head],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
            )
            if proc.returncode != 0:
                return None
        files.update(line.strip() for line in proc.stdout.splitlines() if line.strip())

    if include_working_tree:
        for cmd in (
            ["git", "diff", "--name-only"],
            ["git", "diff", "--name-only", "--cached"],
            ["git", "ls-files", "--others", "--exclude-standard"],
        ):
            proc = subprocess.run(cmd, cwd=REPO_ROOT, capture_output=True, text=True, check=True)
            files.update(line.strip() for line in proc.stdout.splitlines() if line.strip())

    return sorted(files)


def matches_full_run(path: str, full_run_paths: list[str]) -> bool:
    """Check whether a changed file requires running all test partitions."""
    norm = path.replace("\\", "/")
    for pattern in full_run_paths:
        if pattern.endswith("/"):
            if norm.startswith(pattern):
                return True
        elif norm == pattern:
            return True
    return False


def compute_plan(
    config: dict,
    base: str | None,
    head: str,
    include_working_tree: bool,
    force_all: bool,
) -> dict:
    """Compute the affected crates and partitions from changed files and Cargo DAG."""
    pkg_dirs, deps_map = discover_workspace()
    partitions = resolve_partitions(config, pkg_dirs)

    # 构建反向依赖邻接表：dep -> dependents
    rev_deps: dict[str, set[str]] = {name: set() for name in pkg_dirs}
    for pkg, deps in deps_map.items():
        for dep in deps:
            rev_deps.setdefault(dep, set()).add(pkg)

    if force_all:
        return {
            "mode": "full",
            "reason": "forced",
            "changed_files": [],
            "affected_packages": sorted(pkg_dirs.keys()),
            "partitions": partitions,
        }

    changed_files = git_changed_files(base, head, include_working_tree)
    if changed_files is None:
        return {
            "mode": "full",
            "reason": "base_unavailable",
            "changed_files": [],
            "affected_packages": sorted(pkg_dirs.keys()),
            "partitions": partitions,
        }

    full_run_paths = config.get("full_run_paths", [])
    full_triggers = [f for f in changed_files if matches_full_run(f, full_run_paths)]
    if full_triggers:
        return {
            "mode": "full",
            "reason": f"global_config_changed:{full_triggers[0]}",
            "changed_files": changed_files,
            "affected_packages": sorted(pkg_dirs.keys()),
            "partitions": partitions,
        }

    # 将改动路径映射到直接命中的工作区 crate
    direct_pkgs: set[str] = set()
    dir_items = sorted(
        ((name, rel.as_posix().rstrip("/") + "/") for name, rel in pkg_dirs.items()),
        key=lambda item: -len(item[1]),
    )
    for fpath in changed_files:
        norm = fpath.replace("\\", "/")
        for pkg_name, prefix in dir_items:
            if norm.startswith(prefix):
                direct_pkgs.add(pkg_name)
                break

    # 传递展开所有反向依赖 crate
    affected: set[str] = set(direct_pkgs)
    stack = list(direct_pkgs)
    while stack:
        current = stack.pop()
        for dependent in rev_deps.get(current, ()):
            if dependent not in affected:
                affected.add(dependent)
                stack.append(dependent)

    selected_partitions = [
        part for part in partitions if any(pkg in affected for pkg in part["packages"])
    ]
    return {
        "mode": "affected",
        "reason": "dependency_graph",
        "changed_files": changed_files,
        "direct_packages": sorted(direct_pkgs),
        "affected_packages": sorted(affected),
        "partitions": selected_partitions,
    }


def detect_default_base() -> str | None:
    """Detect a sensible local git base branch for affected-only runs."""
    for candidate in ("origin/main", "main", "HEAD~1"):
        proc = subprocess.run(
            ["git", "rev-parse", "--verify", "--quiet", f"{candidate}^{{commit}}"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
        )
        if proc.returncode == 0:
            return candidate
    return None


def has_lib_target(pkg_dir: Path) -> bool:
    """Return True if the crate defines a library target eligible for cargo test --doc."""
    full_dir = REPO_ROOT / pkg_dir
    if (full_dir / "src" / "lib.rs").is_file():
        return True
    manifest = load_toml(full_dir / "Cargo.toml")
    return "lib" in manifest


def exec_cmd(cmd: list[str], use_bque: bool, dry_run: bool) -> None:
    """Execute (or print in dry-run mode) a cargo command, optionally via bque."""
    full_cmd = ["bque", "run", "--", *cmd] if use_bque else cmd
    print("+", " ".join(full_cmd), flush=True)
    if dry_run:
        return
    proc = subprocess.run(full_cmd, cwd=REPO_ROOT)
    if proc.returncode != 0:
        raise SystemExit(proc.returncode)


def run_partition(
    part: dict,
    pkg_dirs: dict[str, Path],
    profile: str,
    with_doc: bool,
    use_bque: bool,
    dry_run: bool,
    extra_args: list[str],
) -> None:
    """Run prebuild, optional probe, nextest, and optional doctests for a partition."""
    print(f"=== Partition: {part['name']} ({len(part['packages'])} crates) ===", flush=True)

    for prebuild in part.get("prebuild_packages", []):
        exec_cmd(["cargo", "build", "-p", prebuild], use_bque, dry_run)

    probe = part.get("probe")
    if isinstance(probe, dict):
        exec_cmd(
            [
                "cargo",
                "nextest",
                "run",
                "--profile",
                profile,
                "-p",
                probe["package"],
                "--test",
                probe["test"],
                "--no-capture",
            ],
            use_bque,
            dry_run,
        )

    pkg_flags: list[str] = []
    for pkg in part["packages"]:
        pkg_flags.extend(["-p", pkg])

    feature_flags: list[str] = []
    features = part.get("features", [])
    if features:
        feature_flags.extend(["--features", ",".join(features)])

    nextest_cmd = [
        "cargo",
        "nextest",
        "run",
        "--profile",
        profile,
        *pkg_flags,
        *feature_flags,
        *extra_args,
    ]
    exec_cmd(nextest_cmd, use_bque, dry_run)

    if with_doc:
        # 纯二进制包（如 uipi-probe）没有 lib 目标，cargo test --doc 会报错，需自动过滤
        doc_pkgs = [pkg for pkg in part["packages"] if pkg in pkg_dirs and has_lib_target(pkg_dirs[pkg])]
        if doc_pkgs:
            doc_flags: list[str] = []
            for pkg in doc_pkgs:
                doc_flags.extend(["-p", pkg])
            doc_cmd = ["cargo", "test", "--doc", *doc_flags, *feature_flags]
            exec_cmd(doc_cmd, use_bque, dry_run)


def main() -> int:
    parser = argparse.ArgumentParser(description="Unified test partition planner and runner.")
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("list", help="List all configured test partitions.")

    p_plan = sub.add_parser("plan", help="Compute affected test partitions.")
    p_plan.add_argument("--base", default=None, help="Base git ref or commit SHA.")
    p_plan.add_argument("--head", default="HEAD", help="Head git ref or commit SHA.")
    p_plan.add_argument("--include-working-tree", action="store_true", help="Include local uncommitted files.")
    p_plan.add_argument("--force-all", action="store_true", help="Select all partitions regardless of diff.")
    p_plan.add_argument("--format", choices=("json", "gha-matrix", "names"), default="json")

    p_run = sub.add_parser("run", help="Run a single named test partition.")
    p_run.add_argument("--partition", required=True, help="Partition name.")
    p_run.add_argument("--profile", default="default", help="cargo-nextest profile.")
    p_run.add_argument("--with-doc", action="store_true", help="Also run cargo test --doc.")
    p_run.add_argument("--bque", action="store_true", help="Wrap cargo commands with bque run --.")
    p_run.add_argument("--dry-run", action="store_true", help="Print commands without executing.")
    p_run.add_argument("extra_args", nargs="*", help="Extra arguments forwarded to cargo nextest run.")

    p_aff = sub.add_parser("run-affected", help="Compute and run only affected partitions locally.")
    p_aff.add_argument("--base", default=None, help="Base git ref (defaults to origin/main or main).")
    p_aff.add_argument("--profile", default="fast", help="cargo-nextest profile.")
    p_aff.add_argument("--with-doc", action="store_true", help="Also run cargo test --doc.")
    p_aff.add_argument("--bque", action="store_true", help="Wrap cargo commands with bque run --.")
    p_aff.add_argument("--dry-run", action="store_true", help="Print planned partitions and commands only.")
    p_aff.add_argument("extra_args", nargs="*", help="Extra arguments forwarded to cargo nextest run.")

    args = parser.parse_args()
    config = load_config()
    pkg_dirs, _deps = discover_workspace()
    partitions = resolve_partitions(config, pkg_dirs)

    if args.command == "list":
        for p in partitions:
            vulkan = "vulkan" if p.get("needs_vulkan") else "cpu"
            print(f"{p['name']:<12} [{vulkan:<6}] ({len(p['packages']):2d} crates): {', '.join(p['packages'])}")
        return 0

    if args.command == "plan":
        plan = compute_plan(
            config=config,
            base=args.base,
            head=args.head,
            include_working_tree=args.include_working_tree,
            force_all=args.force_all,
        )
        if args.format == "names":
            for p in plan["partitions"]:
                print(p["name"])
        elif args.format == "gha-matrix":
            matrix = {
                "include": [
                    {
                        "name": p["name"],
                        "needs_vulkan": bool(p.get("needs_vulkan", False)),
                        "crate_count": len(p["packages"]),
                    }
                    for p in plan["partitions"]
                ]
            }
            print(json.dumps(matrix, separators=(",", ":")))
        else:
            print(json.dumps(plan, indent=2))
        return 0

    if args.command == "run":
        target = next((p for p in partitions if p["name"] == args.partition), None)
        if target is None:
            valid = ", ".join(p["name"] for p in partitions)
            raise SystemExit(f"Unknown partition '{args.partition}'. Available: {valid}")
        extra = [a for a in args.extra_args if a != "--"]
        run_partition(target, pkg_dirs, args.profile, args.with_doc, args.bque, args.dry_run, extra)
        return 0

    if args.command == "run-affected":
        base = args.base or detect_default_base()
        plan = compute_plan(
            config=config,
            base=base,
            head="HEAD",
            include_working_tree=True,
            force_all=False,
        )
        selected = plan["partitions"]
        names = [p["name"] for p in selected]
        print(f"Affected plan (mode={plan['mode']}, reason={plan['reason']}, base={base}): {names}", flush=True)
        if not selected:
            print("No test partitions affected by current changes.", flush=True)
            return 0
        extra = [a for a in args.extra_args if a != "--"]
        for part in selected:
            run_partition(part, pkg_dirs, args.profile, args.with_doc, args.bque, args.dry_run, extra)
        return 0

    return 1


if __name__ == "__main__":
    raise SystemExit(main())
