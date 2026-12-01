#!/usr/bin/env python3
"""纯文本 Parity 诊断脚本（零第三方依赖）。

从 `target/parity/report.json` 及对应的参考图/本框架渲染图计算四项文本诊断指标：
1. 包围盒偏移 `(dx, dy, dw, dh)`；
2. `±2px` 平移对齐后的最小 RGB MAE 与最优偏移 `(sx, sy)`（区分排版偏移与光栅化差异）；
3. 总墨量比 `ink_ratio = ours_ink / ref_ink`（判断字干整体偏粗或偏细）；
4. 最大色度 `ref_chroma / ours_chroma`（检测参考图或本框架是否混入 ClearType 彩边）。
"""

from __future__ import annotations

import json
import os
import struct
import sys
import zlib
from pathlib import Path


def read_png_rgb(path: Path) -> tuple[int, int, bytes]:
    """最小纯 Python PNG 解码器，支持 8-bit RGB 与 RGBA（返回平铺 RGB 字节流）。"""
    raw = path.read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"not a PNG file: {path}")

    pos = 8
    width = height = bit_depth = color_type = 0
    idat_chunks: list[bytes] = []
    while pos < len(raw):
        length = struct.unpack(">I", raw[pos : pos + 4])[0]
        ctype = raw[pos + 4 : pos + 8]
        data = raw[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            width, height, bit_depth, color_type, _, _, interlace = struct.unpack(
                ">IIBBBBB", data
            )
            if bit_depth != 8 or interlace != 0 or color_type not in (2, 6):
                raise ValueError(
                    f"unsupported PNG format ({bit_depth}-bit, type={color_type}, interlace={interlace}): {path}"
                )
        elif ctype == b"IDAT":
            idat_chunks.append(data)
        elif ctype == b"IEND":
            break

    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    decompressed = zlib.decompress(b"".join(idat_chunks))

    # 逐行反滤波，还原扫描线字节
    prev = bytearray(stride)
    rgb = bytearray(width * height * 3)
    src = 0
    dst = 0
    for _ in range(height):
        flt = decompressed[src]
        src += 1
        row = bytearray(decompressed[src : src + stride])
        src += stride
        if flt == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif flt == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif flt == 3:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif flt == 4:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 0xFF
        elif flt != 0:
            raise ValueError(f"unsupported PNG filter {flt}: {path}")
        prev = row
        if bpp == 3:
            rgb[dst : dst + width * 3] = row
            dst += width * 3
        else:
            for x in range(0, stride, 4):
                rgb[dst] = row[x]
                rgb[dst + 1] = row[x + 1]
                rgb[dst + 2] = row[x + 2]
                dst += 3
    return width, height, bytes(rgb)


def analyze_case(
    ref_path: Path, ours_path: Path, roi: list[int]
) -> dict[str, float | int]:
    """在 ROI 内计算平移对齐最小 MAE、总墨量比与最大色度。"""
    rw, rh, rbuf = read_png_rgb(ref_path)
    ow, oh, obuf = read_png_rgb(ours_path)
    w = min(rw, ow)
    h = min(rh, oh)

    x0 = max(0, min(roi[0], w - 1))
    y0 = max(0, min(roi[1], h - 1))
    x1 = max(x0 + 1, min(roi[2] + 1, w))
    y1 = max(y0 + 1, min(roi[3] + 1, h))

    # 以左上角 (0, 0) 作为背景采样色
    bg_r, bg_g, bg_b = rbuf[0], rbuf[1], rbuf[2]

    ref_ink = 0
    ours_ink = 0
    ref_chroma = 0
    ours_chroma = 0
    for y in range(y0, y1):
        row_off = y * rw * 3
        orow_off = y * ow * 3
        for x in range(x0, x1):
            ri = row_off + x * 3
            oi = orow_off + x * 3
            rr, rg, rb = rbuf[ri], rbuf[ri + 1], rbuf[ri + 2]
            or_, og, ob = obuf[oi], obuf[oi + 1], obuf[oi + 2]
            ref_ink += abs(rr - bg_r) + abs(rg - bg_g) + abs(rb - bg_b)
            ours_ink += abs(or_ - bg_r) + abs(og - bg_g) + abs(ob - bg_b)
            rc = max(rr, rg, rb) - min(rr, rg, rb)
            oc = max(or_, og, ob) - min(or_, og, ob)
            if rc > ref_chroma:
                ref_chroma = rc
            if oc > ours_chroma:
                ours_chroma = oc

    # 在 [-2, +2] x [-2, +2] 内搜索使 RGB MAE 最小的平移量 (sx, sy)
    raw_mae = 0.0
    best_mae = 1e9
    best_sx = 0
    best_sy = 0
    for sy in range(-2, 3):
        for sx in range(-2, 3):
            total_diff = 0
            count = 0
            for y in range(y0, y1):
                oy = y + sy
                if oy < 0 or oy >= oh:
                    continue
                row_off = y * rw * 3
                orow_off = oy * ow * 3
                for x in range(x0, x1):
                    ox = x + sx
                    if ox < 0 or ox >= ow:
                        continue
                    ri = row_off + x * 3
                    oi = orow_off + ox * 3
                    total_diff += (
                        abs(rbuf[ri] - obuf[oi])
                        + abs(rbuf[ri + 1] - obuf[oi + 1])
                        + abs(rbuf[ri + 2] - obuf[oi + 2])
                    )
                    count += 1
            mae = (total_diff / (count * 3.0)) if count > 0 else 255.0
            if sx == 0 and sy == 0:
                raw_mae = mae
            if mae < best_mae:
                best_mae = mae
                best_sx = sx
                best_sy = sy

    ink_ratio = (ours_ink / ref_ink) if ref_ink > 0 else 0.0
    return {
        "raw_mae": raw_mae,
        "aligned_mae": best_mae,
        "best_sx": best_sx,
        "best_sy": best_sy,
        "ink_ratio": ink_ratio,
        "ref_chroma": ref_chroma,
        "ours_chroma": ours_chroma,
    }



def print_horizontal_profile(parity_dir: Path, cases: list[dict]) -> None:
    """对代表性多字符样本按水平切片分段诊断局部 (sx, sy) 偏移与局部 MAE，定位逐字漂移。"""
    targets = {
        "TextParity_body_14_light",
        "TextParity_body_14_stems_light",
        "TextParity_title_28_light",
        "TextParity_accent_14_light",
    }
    print("=== HORIZONTAL SLICE PROFILE (36px windows) ===")
    for c in sorted(cases, key=lambda item: item["name"]):
        name = c["name"]
        if name not in targets:
            continue
        ref_png = parity_dir / "reference" / f"{name}.png"
        ours_png = parity_dir / "ours" / f"{name}.png"
        if not (ref_png.is_file() and ours_png.is_file()):
            continue
        rb = c.get("referenceBbox") or [0, 0, 0, 0]
        roi = c.get("roiBbox") or rb
        x0, y0, x1, y1 = roi[0], roi[1], roi[2], roi[3]
        parts = []
        step = 36
        for sx0 in range(x0, x1, step):
            sx1 = min(sx0 + step - 1, x1)
            if sx1 - sx0 < 8:
                continue
            d = analyze_case(ref_png, ours_png, [sx0, y0, sx1, y1])
            parts.append(
                f"[{sx0}..{sx1}] s=({d['best_sx']:+d},{d['best_sy']:+d}) "
                f"mae={d['raw_mae']:.1f}->{d['aligned_mae']:.1f} ink={d['ink_ratio']:.2f}"
            )
        print(f"  {name}:")
        for part in parts:
            print(f"    {part}")


def print_ascii_side_by_side(parity_dir: Path, case_name: str, x0: int, y0: int, x1: int, y1: int) -> None:
    """并排打印参考图与本框架渲染图的局部 ASCII 灰度图，肉眼直观对比字形轮廓差异。"""
    ref_png = parity_dir / "reference" / f"{case_name}.png"
    ours_png = parity_dir / "ours" / f"{case_name}.png"
    if not (ref_png.is_file() and ours_png.is_file()):
        return
    rw, rh, rbuf = read_png_rgb(ref_png)
    ow, oh, obuf = read_png_rgb(ours_png)
    bg_r, bg_g, bg_b = rbuf[0], rbuf[1], rbuf[2]
    ramp = " .:-=+*#%@"
    print(f"=== ASCII DIFF {case_name} x=[{x0}..{x1}] y=[{y0}..{y1}] (LEFT=WINUI, RIGHT=OURS) ===")
    for y in range(max(0, y0), min(min(rh, oh), y1 + 1)):
        left_chars = []
        right_chars = []
        for x in range(max(0, x0), min(min(rw, ow), x1 + 1)):
            ri = (y * rw + x) * 3
            oi = (y * ow + x) * 3
            rd = (abs(rbuf[ri] - bg_r) + abs(rbuf[ri + 1] - bg_g) + abs(rbuf[ri + 2] - bg_b)) / (3.0 * 255.0)
            od = (abs(obuf[oi] - bg_r) + abs(obuf[oi + 1] - bg_g) + abs(obuf[oi + 2] - bg_b)) / (3.0 * 255.0)
            left_chars.append(ramp[min(9, int(rd * 9.99))])
            right_chars.append(ramp[min(9, int(od * 9.99))])
        print(f"y={y:02d} |{''.join(left_chars)}| |{''.join(right_chars)}|")

def main() -> int:
    parity_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("target/parity")
    report_path = parity_dir / "report.json"
    if not report_path.is_file():
        print(f"report.json not found: {report_path}")
        return 0

    report = json.loads(report_path.read_text(encoding="utf-8"))
    cases = [c for c in report.get("cases", []) if c.get("control") == "TextParity"]
    if not cases:
        print("No TextParity cases found in report.json.")
        return 0

    passed = sum(1 for c in cases if c.get("status") == "pass")
    total = len(cases)
    print(
        f"=== TEXT PARITY DIAGNOSTICS: pass={passed}/{total} ({passed * 100.0 / total:.1f}%) ==="
    )
    header = (
        f"{'case':<34} {'st':<4} {'meanDe':>6} {'p95':>6} {'over%':>6} "
        f"{'dBox(x,y,w,h)':<17} {'shift':<7} {'mae->aln':<13} {'ink':>5} {'refY..Y2/oursY..Y2':<19}"
    )
    print(header)
    print("-" * len(header))

    summary_rows: list[dict[str, object]] = []
    for c in sorted(cases, key=lambda item: item["name"]):
        name = c["name"]
        rb = c.get("referenceBbox") or [0, 0, 0, 0]
        ob = c.get("oursBbox") or [0, 0, 0, 0]
        roi = c.get("roiBbox") or rb
        dx = ob[0] - rb[0]
        dy = ob[1] - rb[1]
        dw = (ob[2] - ob[0]) - (rb[2] - rb[0])
        dh = (ob[3] - ob[1]) - (rb[3] - rb[1])

        ref_png = parity_dir / "reference" / f"{name}.png"
        ours_png = parity_dir / "ours" / f"{name}.png"
        if ref_png.is_file() and ours_png.is_file():
            diag = analyze_case(ref_png, ours_png, roi)
        else:
            diag = {
                "raw_mae": -1.0,
                "aligned_mae": -1.0,
                "best_sx": 0,
                "best_sy": 0,
                "ink_ratio": 0.0,
                "ref_chroma": 0,
                "ours_chroma": 0,
            }

        dbox = f"({dx:+d},{dy:+d},{dw:+d},{dh:+d})"
        shift = f"({diag['best_sx']:+d},{diag['best_sy']:+d})"
        mae_pair = f"{diag['raw_mae']:.2f}->{diag['aligned_mae']:.2f}"
        y_pair = f"{rb[1]}..{rb[3]}/{ob[1]}..{ob[3]}"
        print(
            f"{name:<34} {c['status']:<4} {c['meanDe']:6.2f} {c['p95De']:6.2f} "
            f"{c['overLimitRatio'] * 100.0:5.1f}% {dbox:<17} {shift:<7} "
            f"{mae_pair:<13} {diag['ink_ratio']:5.2f} {y_pair:<19}"
        )
        summary_rows.append(
            {
                "name": name,
                "status": c["status"],
                "meanDe": c["meanDe"],
                "p95De": c["p95De"],
                "overLimitRatio": c["overLimitRatio"],
                "bboxDelta": [dx, dy, dw, dh],
                **diag,
            }
        )

    print_horizontal_profile(parity_dir, cases)
    if "--ascii" in sys.argv[2:]:
        print_ascii_side_by_side(parity_dir, "TextParity_title_28_light", 86, 26, 121, 55)
        print_ascii_side_by_side(parity_dir, "TextParity_body_14_light", 15, 32, 62, 48)

    out_json = parity_dir / "text_parity_diagnostics.json"
    out_json.write_text(json.dumps(summary_rows, indent=2), encoding="utf-8")
    print(f"Wrote {out_json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
