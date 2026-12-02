#!/usr/bin/env python3
"""Summarize and rank unbound-ui parity report.json failures for pixel tuning."""

from __future__ import annotations

import json
import sys
import zipfile
from pathlib import Path


def load_report(path: Path) -> dict:
    if path.suffix.lower() == ".zip":
        with zipfile.ZipFile(path, "r") as zf:
            for name in zf.namelist():
                if name.endswith("report.json"):
                    return json.loads(zf.read(name).decode("utf-8"))
        raise FileNotFoundError(f"report.json not found inside {path}")
    return json.loads(path.read_text(encoding="utf-8"))


def fmt_bbox(bbox) -> str:
    if not bbox:
        return "none"
    if isinstance(bbox, list) and len(bbox) == 4:
        return f"[{bbox[0]},{bbox[1]},{bbox[2]},{bbox[3]}]"
    return str(bbox)


def main() -> int:
    if len(sys.argv) < 2:
        print("Usage: summarize_parity_report.py <report.json | parity-report.zip>", file=sys.stderr)
        return 2

    target = Path(sys.argv[1])
    report = load_report(target)
    cases = report.get("cases", [])

    counts = {"pass": 0, "exempt": 0, "fail": 0, "invalid": 0}
    by_control: dict[str, list[dict]] = {}
    for c in cases:
        st = c.get("status", "unknown")
        counts[st] = counts.get(st, 0) + 1
        ctrl = c.get("control") or str(c.get("name", "")).split("_")[0]
        by_control.setdefault(ctrl, []).append(c)

    print(
        f"TOTAL={len(cases)} pass={counts.get('pass',0)} exempt={counts.get('exempt',0)} "
        f"fail={counts.get('fail',0)} invalid={counts.get('invalid',0)}"
    )
    print("")
    print(f"{'Control':<26} {'Pass':>4} {'Exmp':>4} {'Fail':>4} {'Inv':>3} {'BBox':>4} {'Intr':>4} {'MaxMean':>8} {'MaxOver%':>9}")
    print("-" * 76)

    rows = []
    for ctrl, items in by_control.items():
        p = sum(1 for i in items if i.get("status") == "pass")
        e = sum(1 for i in items if i.get("status") == "exempt")
        f = sum(1 for i in items if i.get("status") == "fail")
        inv = sum(1 for i in items if i.get("status") == "invalid")
        bbox_bad = sum(1 for i in items if not (i.get("referenceBbox") and i.get("oursBbox") and all(abs(a - b) <= 1 for a, b in zip(i["referenceBbox"], i["oursBbox"]))))
        intr_bad = sum(1 for i in items if i.get("intrinsicMatches") is False)
        max_mean = max((float(i.get("meanDe", 0.0)) for i in items), default=0.0)
        max_over = max((float(i.get("overLimitRatio", 0.0)) * 100.0 for i in items), default=0.0)
        rows.append((inv, intr_bad, bbox_bad, max_mean, ctrl, p, e, f, max_over))

    for inv, intr_bad, bbox_bad, max_mean, ctrl, p, e, f, max_over in sorted(
        rows, key=lambda r: (-r[0], -r[1], -r[2], -r[3], r[4])
    ):
        print(
            f"{ctrl:<26} {p:>4} {e:>4} {f:>4} {inv:>3} {bbox_bad:>4} {intr_bad:>4} "
            f"{max_mean:>8.2f} {max_over:>8.2f}%"
        )

    print("\n=== TOP FAILING CASE DETAILS (normal_light & normal_dark) ===")
    for c in cases:
        if c.get("status") in ("fail", "invalid") and str(c.get("state", "")).startswith("normal"):
            name = c.get("name", "")
            mean_de = float(c.get("meanDe", 0.0))
            p95_de = float(c.get("p95De", 0.0))
            over = float(c.get("overLimitRatio", 0.0)) * 100.0
            rb = fmt_bbox(c.get("referenceBbox"))
            ob = fmt_bbox(c.get("oursBbox"))
            intr = c.get("intrinsicMatches")
            print(
                f"  {name:<36} mean={mean_de:>5.2f} p95={p95_de:>5.2f} over={over:>5.1f}% "
                f"intr={intr} refBbox={rb} oursBbox={ob}"
            )
    return 0


if __name__ == "__main__":
    sys.exit(main())
