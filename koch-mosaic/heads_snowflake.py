#!/usr/bin/env python3
import argparse
import math
from pathlib import Path

from PIL import Image, ImageDraw

from koch_mosaic import fit_triangle, koch_edge, lerp, order_polygon, triangle_area


HEAD_SPECS = [
    ((0.06, 0.04, 0.33, 0.58), 0.46),
    ((0.30, 0.02, 0.58, 0.58), 0.40),
    ((0.65, 0.04, 0.94, 0.58), 0.44),
]


def crop_head(source, spec):
    box_norm, face_y = spec
    w, h = source.size
    x0 = int(box_norm[0] * w)
    y0 = int(box_norm[1] * h)
    x1 = int(box_norm[2] * w)
    y1 = int(box_norm[3] * h)
    region = source.crop((x0, y0, x1, y1))
    side = min(region.size)
    cx = region.width // 2
    cy = int(region.height * face_y)
    half = side // 2
    left = max(0, cx - half)
    top = max(0, cy - half)
    square = region.crop((left, top, left + side, top + side))
    mask = Image.new("L", (side, side), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, side - 1, side - 1), fill=255)
    square = square.convert("RGBA")
    square.putalpha(mask)
    return square


def extract_head(source, index):
    return crop_head(source, HEAD_SPECS[index])


def paste_head_oriented(canvas, head, peak, base_a, base_b, fill):
    base_mid = lerp(base_a, base_b, 0.5)
    height = math.hypot(peak[0] - base_mid[0], peak[1] - base_mid[1])
    if height < 2:
        return
    diameter = max(4, int(height * fill))
    cx = (peak[0] + base_a[0] + base_b[0]) / 3
    cy = (peak[1] + base_a[1] + base_b[1]) / 3
    angle = math.degrees(
        math.atan2(peak[1] - base_mid[1], peak[0] - base_mid[0])
    ) - 90
    scaled = head.resize((diameter, diameter), Image.LANCZOS)
    rotated = scaled.rotate(-angle, resample=Image.BICUBIC, expand=True)
    x = int(cx - rotated.width / 2)
    y = int(cy - rotated.height / 2)
    canvas.paste(rotated, (x, y), rotated)


def grow_heads(canvas, head, a, b, c, depth, root=False):
    if root:
        paste_head_oriented(canvas, head, a, b, c, fill=0.72)

    if depth == 0:
        return

    p1_ab, peak_ab, p2_ab = koch_edge(a, b, c)
    p1_bc, peak_bc, p2_bc = koch_edge(b, c, a)
    p1_ca, peak_ca, p2_ca = koch_edge(c, a, b)

    petals = [
        (peak_ab, p1_ab, p2_ab),
        (peak_bc, p1_bc, p2_bc),
        (peak_ca, p1_ca, p2_ca),
    ]
    for peak, p1, p2 in petals:
        paste_head_oriented(canvas, head, peak, p1, p2, fill=0.88)
        grow_heads(canvas, head, peak, p1, p2, depth - 1)

    corners = [
        (a, p1_ab, p2_ca),
        (p2_ab, p1_bc, b),
        (p2_bc, p2_ca, c),
    ]
    for ta, tb, tc in corners:
        grow_heads(canvas, head, ta, tb, tc, depth - 1)

    center = order_polygon([p2_ab, p1_bc, p2_bc, p2_ca, p1_ca, p1_ab])
    centroid = (
        sum(p[0] for p in center) / len(center),
        sum(p[1] for p in center) / len(center),
    )
    for i in range(len(center)):
        ta, tb = center[i], center[(i + 1) % len(center)]
        if triangle_area(centroid, ta, tb) < 1e-6:
            continue
        grow_heads(canvas, head, centroid, ta, tb, depth - 1)


def render_fractal_heads(source, head_index, depth, scale, background):
    w, h = source.size
    out_w, out_h = int(w * scale), int(h * scale)
    transparent = background == "transparent"
    mode = "RGBA" if transparent else "RGB"
    fill = (0, 0, 0, 0) if transparent else (0, 0, 0)
    canvas = Image.new(mode, (out_w, out_h), fill)
    head = extract_head(source, head_index)
    top, bl, br = fit_triangle(out_w, out_h)
    grow_heads(canvas, head, top, bl, br, depth, root=True)
    return canvas, head


def parse_args():
    parser = argparse.ArgumentParser(
        description="Koch snowflake: one big head with fractal smaller heads on petals"
    )
    parser.add_argument("input", type=Path)
    parser.add_argument("-o", "--output", type=Path, default=Path("output.png"))
    parser.add_argument("-d", "--depth", type=int, default=4)
    parser.add_argument("--scale", type=float, default=1.0)
    parser.add_argument(
        "--background",
        choices=("black", "transparent"),
        default="black",
    )
    parser.add_argument(
        "--head",
        type=int,
        choices=(0, 1, 2),
        default=1,
        help="0=left, 1=center, 2=right",
    )
    return parser.parse_args()


def main():
    args = parse_args()
    if args.depth < 0:
        raise SystemExit("depth must be >= 0")

    source = Image.open(args.input).convert("RGB")
    result, head = render_fractal_heads(
        source, args.head, args.depth, args.scale, args.background
    )
    stem = args.input.stem
    head.save(args.input.parent / f"{stem}_head.png")
    result.save(args.output)


if __name__ == "__main__":
    main()
