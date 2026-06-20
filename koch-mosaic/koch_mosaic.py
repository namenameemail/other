#!/usr/bin/env python3
import argparse
import math
from pathlib import Path

from PIL import Image


def canonical_triangle():
    side = 1.0
    tri_h = side * math.sqrt(3) / 2
    cx = 0.5
    y_top = 0.5 - tri_h / 2
    return (
        (cx, y_top),
        (cx - side / 2, y_top + tri_h),
        (cx + side / 2, y_top + tri_h),
    )


def fit_triangle(width, height):
    cx = width / 2
    side = min(width, height * 2 / math.sqrt(3))
    tri_h = side * math.sqrt(3) / 2
    y_top = (height - tri_h) / 2
    return (
        (cx, y_top),
        (cx - side / 2, y_top + tri_h),
        (cx + side / 2, y_top + tri_h),
    )


def lerp(a, b, t):
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)


def side(a, b, p):
    return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])


def koch_edge(a, b, opposite):
    p1 = lerp(a, b, 1 / 3)
    p2 = lerp(a, b, 2 / 3)
    dx = b[0] - a[0]
    dy = b[1] - a[1]
    length = math.hypot(dx, dy)
    if length < 1e-12:
        return p1, p1, p2
    px, py = -dy / length, dx / length
    h = math.hypot(p2[0] - p1[0], p2[1] - p1[1]) * math.sqrt(3) / 2
    mid = lerp(p1, p2, 0.5)
    peak = (mid[0] + px * h, mid[1] + py * h)
    if side(a, b, peak) * side(a, b, opposite) > 0:
        peak = (mid[0] - px * h, mid[1] - py * h)
    return p1, peak, p2


def triangle_area(a, b, c):
    return abs(side(a, b, c)) / 2


def order_polygon(points):
    center = (
        sum(p[0] for p in points) / len(points),
        sum(p[1] for p in points) / len(points),
    )
    return sorted(
        points,
        key=lambda p: math.atan2(p[1] - center[1], p[0] - center[0]),
    )


def subdivide_mapped(da, db, dc, ia, ib, ic, canon, depth):
    if depth == 0:
        yield (da, db, dc), (ia, ib, ic)
        return

    p1_ab, peak_ab, p2_ab = koch_edge(da, db, dc)
    p1_bc, peak_bc, p2_bc = koch_edge(db, dc, da)
    p1_ca, peak_ca, p2_ca = koch_edge(dc, da, db)

    i1_ab, i2_ab = lerp(ia, ib, 1 / 3), lerp(ia, ib, 2 / 3)
    i1_bc, i2_bc = lerp(ib, ic, 1 / 3), lerp(ib, ic, 2 / 3)
    i1_ca, i2_ca = lerp(ic, ia, 1 / 3), lerp(ic, ia, 2 / 3)

    petal_imag = canon

    parts = [
        ((da, p1_ab, p2_ca), (ia, i1_ab, i2_ca)),
        ((peak_ab, p1_ab, p2_ab), petal_imag),
        ((p2_ab, p1_bc, db), (i2_ab, i1_bc, ib)),
        ((peak_bc, p1_bc, p2_bc), petal_imag),
        ((p2_bc, p2_ca, dc), (i2_bc, i2_ca, ic)),
        ((peak_ca, p1_ca, p2_ca), petal_imag),
    ]

    center = order_polygon([p2_ab, p1_bc, p2_bc, p2_ca, p1_ca, p1_ab])
    center_imag = order_polygon([i2_ab, i1_bc, i2_bc, i2_ca, i1_ca, i1_ab])
    centroid = (
        sum(p[0] for p in center) / len(center),
        sum(p[1] for p in center) / len(center),
    )
    centroid_imag = (
        sum(p[0] for p in center_imag) / len(center_imag),
        sum(p[1] for p in center_imag) / len(center_imag),
    )
    for i in range(len(center)):
        parts.append(
            (
                (centroid, center[i], center[(i + 1) % len(center)]),
                (centroid_imag, center_imag[i], center_imag[(i + 1) % len(center_imag)]),
            )
        )

    for (ta, tb, tc), (ima, imb, imc) in parts:
        if triangle_area(ta, tb, tc) < 1e-6:
            continue
        yield from subdivide_mapped(ta, tb, tc, ima, imb, imc, canon, depth - 1)


def barycentric(p, a, b, c):
    den = side(a, b, c)
    if abs(den) < 1e-12:
        return -1, -1, -1
    w = side(b, c, p) / den
    u = side(c, a, p) / den
    v = side(a, b, p) / den
    return u, v, w


def imag_to_image(imx, imy, canon, inscr):
    u, v, w = barycentric((imx, imy), *canon)
    if u < -1e-4 or v < -1e-4 or w < -1e-4:
        return None
    return (
        u * inscr[0][0] + v * inscr[1][0] + w * inscr[2][0],
        u * inscr[0][1] + v * inscr[1][1] + w * inscr[2][1],
    )


def sample_bilinear(pixels, w, h, x, y):
    x = max(0.0, min(w - 1.001, x))
    y = max(0.0, min(h - 1.001, y))
    x0, y0 = int(x), int(y)
    x1, y1 = min(x0 + 1, w - 1), min(y0 + 1, h - 1)
    tx, ty = x - x0, y - y0
    c00 = pixels[x0, y0]
    c10 = pixels[x1, y0]
    c01 = pixels[x0, y1]
    c11 = pixels[x1, y1]
    out = []
    for i in range(len(c00)):
        top = c00[i] * (1 - tx) + c10[i] * tx
        bot = c01[i] * (1 - tx) + c11[i] * tx
        out.append(int(top * (1 - ty) + bot * ty))
    return tuple(out)


def rasterize_triangle(canvas_px, cw, ch, src_px, sw, sh, dst, imag, canon, inscr):
    xs = [p[0] for p in dst]
    ys = [p[1] for p in dst]
    x0 = max(0, int(math.floor(min(xs))))
    x1 = min(cw - 1, int(math.ceil(max(xs))))
    y0 = max(0, int(math.floor(min(ys))))
    y1 = min(ch - 1, int(math.ceil(max(ys))))
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            u, v, w = barycentric((x + 0.5, y + 0.5), *dst)
            if u < -1e-4 or v < -1e-4 or w < -1e-4:
                continue
            imx = u * imag[0][0] + v * imag[1][0] + w * imag[2][0]
            imy = u * imag[0][1] + v * imag[1][1] + w * imag[2][1]
            src_xy = imag_to_image(imx, imy, canon, inscr)
            if src_xy is None:
                continue
            canvas_px[x, y] = sample_bilinear(src_px, sw, sh, src_xy[0], src_xy[1])


def render_fractal(source, mapped_tris, scale, background):
    w, h = source.size
    out_w, out_h = int(w * scale), int(h * scale)
    transparent = background == "transparent"
    mode = "RGBA" if transparent else "RGB"
    fill = (0, 0, 0, 0) if transparent else (0, 0, 0)
    canvas = Image.new(mode, (out_w, out_h), fill)
    src = source.convert("RGB")
    src_px = src.load()
    canvas_px = canvas.load()
    canon = canonical_triangle()
    inscr = fit_triangle(w, h)

    if scale != 1:
        mapped_tris = [
            (
                tuple((p[0] * scale, p[1] * scale) for p in dst),
                imag,
            )
            for dst, imag in mapped_tris
        ]

    mapped_tris = sorted(
        mapped_tris,
        key=lambda t: triangle_area(*t[0]),
        reverse=True,
    )

    for dst, imag in mapped_tris:
        rasterize_triangle(
            canvas_px, out_w, out_h, src_px, w, h, dst, imag, canon, inscr
        )

    return canvas


def parse_args():
    parser = argparse.ArgumentParser(
        description="Koch snowflake fractal image (imaginary-space sampling)"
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
    return parser.parse_args()


def main():
    args = parse_args()
    if args.depth < 0:
        raise SystemExit("depth must be >= 0")

    source = Image.open(args.input)
    w, h = source.size
    canon = canonical_triangle()
    root = fit_triangle(w, h)
    mapped = list(
        subdivide_mapped(
            root[0],
            root[1],
            root[2],
            canon[0],
            canon[1],
            canon[2],
            canon,
            args.depth,
        )
    )
    result = render_fractal(source, mapped, args.scale, args.background)
    result.save(args.output)


if __name__ == "__main__":
    main()
