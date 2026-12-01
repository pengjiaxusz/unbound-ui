#!/usr/bin/env python3
"""Static parity contract validator for unbound-ui.

Checks deterministic invariants without requiring Rust or .NET compilation:
1. Catalog.cs ControlNameList matches apps/showcase/src/parity.rs SUPPORTED_CONTROLS 1:1.
2. Every WidgetCatalogId marked ParityCoverage::ReferenceBacked maps to a control in SUPPORTED_CONTROLS.
3. Every entry in apps/showcase/src/png_diff.rs EXEMPT_CASES has a non-empty name and reason.
4. No showcase catalog fallback escape (emit_widget_with_shaper / catalog::) exists in parity.rs emission match.
5. Every control in Catalog.cs SupportsState checked/special branches exists in ControlNameList.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path


def find_repo_root(start: Path) -> Path:
    cur = start.resolve()
    for parent in [cur, *cur.parents]:
        if (parent / "Cargo.toml").is_file() and (parent / "tools/winui-reference/Catalog.cs").is_file():
            return parent
    raise RuntimeError("Could not locate unbound-ui repository root")


def strip_line_comments(text: str) -> str:
    lines = []
    for line in text.splitlines():
        # Strip // comments outside string literals (simple heuristic safe for identifier lists)
        in_str = False
        escaped = False
        out = []
        i = 0
        while i < len(line):
            ch = line[i]
            if in_str:
                out.append(ch)
                if escaped:
                    escaped = False
                elif ch == "\\":
                    escaped = True
                elif ch == '"':
                    in_str = False
                i += 1
            else:
                if ch == '"':
                    in_str = True
                    out.append(ch)
                    i += 1
                elif ch == "/" and i + 1 < len(line) and line[i + 1] == "/":
                    break
                else:
                    out.append(ch)
                    i += 1
        lines.append("".join(out))
    return "\n".join(lines)


def extract_cs_control_names(catalog_src: str) -> list[str]:
    m = re.search(r"ControlNameList\s*=\s*\{(.*?)\};", catalog_src, re.S)
    if not m:
        raise ValueError("ControlNameList not found in Catalog.cs")
    body = strip_line_comments(m.group(1))
    return re.findall(r'"([^"]+)"', body)


def extract_rs_supported_controls(parity_src: str) -> list[str]:
    m = re.search(r"pub const SUPPORTED_CONTROLS:\s*\[&str;\s*\d+\]\s*=\s*\[(.*?)\];", parity_src, re.S)
    if not m:
        raise ValueError("SUPPORTED_CONTROLS not found in parity.rs")
    body = strip_line_comments(m.group(1))
    return re.findall(r'"([^"]+)"', body)


def extract_reference_backed_winui3_names(canonical_src: str) -> tuple[set[str], dict[str, str]]:
    # Parse parity_coverage() match arms to find ReferenceBacked variants
    m_cov = re.search(r"pub const fn parity_coverage\(self\)\s*->\s*ParityCoverage\s*\{(.*?)\n    \}", canonical_src, re.S)
    if not m_cov:
        raise ValueError("parity_coverage() not found in canonical.rs")
    cov_body = strip_line_comments(m_cov.group(1))

    ref_variants: set[str] = set()
    for arm_match in re.finditer(r"(.*?)=>\s*ParityCoverage::(\w+)", cov_body, re.S):
        lhs, variant_cov = arm_match.group(1), arm_match.group(2)
        if variant_cov == "ReferenceBacked":
            ref_variants.update(re.findall(r"Self::(\w+)", lhs))

    # Parse winui3_name() match arms: Self::Variant => "Name"
    m_name = re.search(r"pub const fn winui3_name\(self\)\s*->\s*&'static str\s*\{(.*?)\n    \}", canonical_src, re.S)
    if not m_name:
        raise ValueError("winui3_name() not found in canonical.rs")
    name_body = strip_line_comments(m_name.group(1))
    variant_to_name: dict[str, str] = {}
    for arm_match in re.finditer(r'(.*?)=>\s*"([^"]+)"', name_body, re.S):
        lhs, winui3_name = arm_match.group(1), arm_match.group(2)
        for variant in re.findall(r"Self::(\w+)", lhs):
            variant_to_name[variant] = winui3_name

    return ref_variants, variant_to_name


def check_exempt_cases(png_diff_src: str) -> list[str]:
    errors: list[str] = []
    m = re.search(r"pub const EXEMPT_CASES:\s*&\[ExemptCase\]\s*=\s*&\[(.*?)\];", png_diff_src, re.S)
    if not m:
        errors.append("EXEMPT_CASES declaration not found in apps/showcase/src/png_diff.rs")
        return errors
    body = strip_line_comments(m.group(1))
    entries = re.findall(r"ExemptCase\s*\{(.*?)\}", body, re.S)
    seen_names: set[str] = set()
    for idx, entry in enumerate(entries, start=1):
        name_m = re.search(r'name:\s*"([^"]*)"', entry)
        reason_m = re.search(r'reason:\s*"((?:[^"\\]|\\.)*)"', entry, re.S)
        name = name_m.group(1).strip() if name_m else ""
        reason = reason_m.group(1).strip() if reason_m else ""
        if not name:
            errors.append(f"EXEMPT_CASES entry #{idx} has an empty name")
        elif name in seen_names:
            errors.append(f"EXEMPT_CASES has duplicate entry: {name}")
        else:
            seen_names.add(name)
        if not reason:
            errors.append(f"EXEMPT_CASES entry '{name or idx}' is missing a non-empty reason (ADR-0028)")
    return errors


def check_no_catalog_fallback(parity_src: str) -> list[str]:
    errors: list[str] = []
    code = strip_line_comments(parity_src)
    # Disallow falling back to catalog showcase emitters in parity emission code
    for forbidden in ("emit_widget_with_shaper(", "catalog::emit_"):
        if forbidden in code:
            errors.append(f"Forbidden showcase fallback '{forbidden}' found in apps/showcase/src/parity.rs (ADR-0016)")
    return errors


def check_supports_state_controls(catalog_src: str, cs_controls: set[str]) -> list[str]:
    errors: list[str] = []
    m = re.search(r"public static bool SupportsState\(.*?\n    \}", catalog_src, re.S)
    if not m:
        errors.append("SupportsState() not found in tools/winui-reference/Catalog.cs")
        return errors
    body = strip_line_comments(m.group(0))
    # Find control names referenced after `canonical is`
    for cm in re.finditer(r"canonical\s+is\s+([^\n;=>]+)", body):
        for name in re.findall(r'"([^"]+)"', cm.group(1)):
            if name not in cs_controls:
                errors.append(f"SupportsState() references unknown control '{name}' not in ControlNameList")
    return errors


def main() -> int:
    repo_root = find_repo_root(Path(__file__).parent)
    catalog_path = repo_root / "tools/winui-reference/Catalog.cs"
    parity_path = repo_root / "apps/showcase/src/parity.rs"
    png_diff_path = repo_root / "apps/showcase/src/png_diff.rs"
    canonical_path = repo_root / "crates/unbound-widgets/src/canonical.rs"

    catalog_src = catalog_path.read_text(encoding="utf-8")
    parity_src = parity_path.read_text(encoding="utf-8")
    png_diff_src = png_diff_path.read_text(encoding="utf-8")
    canonical_src = canonical_path.read_text(encoding="utf-8")

    errors: list[str] = []

    # 1. ControlNameList <-> SUPPORTED_CONTROLS 1:1 sync
    cs_list = extract_cs_control_names(catalog_src)
    rs_list = extract_rs_supported_controls(parity_src)
    cs_set = set(cs_list)
    rs_set = set(rs_list)

    if len(cs_list) != len(cs_set):
        errors.append("Duplicate entries detected in Catalog.cs ControlNameList")
    if len(rs_list) != len(rs_set):
        errors.append("Duplicate entries detected in parity.rs SUPPORTED_CONTROLS")

    only_cs = sorted(cs_set - rs_set)
    only_rs = sorted(rs_set - cs_set)
    if only_cs:
        errors.append(f"Controls in Catalog.cs but missing from parity.rs SUPPORTED_CONTROLS: {only_cs}")
    if only_rs:
        errors.append(f"Controls in parity.rs SUPPORTED_CONTROLS but missing from Catalog.cs: {only_rs}")

    # 2. Every ReferenceBacked WidgetCatalogId maps to a supported parity control
    ref_variants, variant_to_name = extract_reference_backed_winui3_names(canonical_src)
    missing_ref = []
    for variant in sorted(ref_variants):
        winui3_name = variant_to_name.get(variant)
        if not winui3_name:
            missing_ref.append(f"{variant} (no winui3_name mapping)")
        elif winui3_name not in rs_set:
            missing_ref.append(f"{variant} -> {winui3_name}")
    if missing_ref:
        errors.append(f"ReferenceBacked WidgetCatalogId entries missing from SUPPORTED_CONTROLS: {missing_ref}")

    # 3. EXEMPT_CASES hygiene
    errors.extend(check_exempt_cases(png_diff_src))

    # 4. No showcase fallback escape
    errors.extend(check_no_catalog_fallback(parity_src))

    # 5. SupportsState control references valid
    errors.extend(check_supports_state_controls(catalog_src, cs_set))

    if errors:
        print("[parity-contract] FAILED:")
        for err in errors:
            print(f"  - {err}")
        return 1

    print(
        f"[parity-contract] OK: {len(rs_set)} controls synced 1:1 across Catalog.cs and parity.rs, "
        f"{len(ref_variants)} ReferenceBacked catalog variants covered, EXEMPT_CASES valid, no showcase fallback."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
