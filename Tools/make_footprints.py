#!/usr/bin/env python3
"""Build eCad's starter footprint library (.ecadfoot: gzip-compressed, minified JSON).

Footprints are drawn 1:1 in millimetres, y up, centred on the origin, with
pads numbered to match the symbol pins in the starter parts library. A part
finds its footprint by its Footprint field: "0603" -> Footprints/0603.ecadfoot.

Sizes follow common IPC/KiCad land patterns, but check them against the
datasheet before ordering boards (the QFN-48 exposed pad above all).

Usage: make_footprints.py [library folder, default ../Library] [only names containing this]
"""

import gzip
import json
import math
import sys
from pathlib import Path

INK = {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0}
SILK = 0.12


def prim(kind, points, **kw):
    p = {"kind": kind, "points": [[float(x), float(y)] for x, y in points], "lineWidth": SILK,
         "color": INK, "filled": False, "text": "", "number": 1, "angle": 0.0, "radius": 0.0}
    p.update(kw)
    return p


def line(a, b):
    return prim("line", [a, b])


def box(w, h, cx=0.0, cy=0.0):
    x0, x1, y0, y1 = cx - w / 2, cx + w / 2, cy - h / 2, cy + h / 2
    return [line((x0, y0), (x0, y1)), line((x0, y1), (x1, y1)), line((x1, y1), (x1, y0)), line((x1, y0), (x0, y0))]


def circle(c, r):
    return prim("circle2pt", [c, (c[0] + r, c[1])])


def pad(number, x, y, w, h, shape="roundRect", drill=None, rotation=0.0):
    p = {"number": number, "shape": shape, "center": [float(x), float(y)], "size": [float(w), float(h)],
         "rotation": float(rotation)}
    if drill is not None:
        p["drill"] = float(drill)
    return p


def footprint(name, pads, silk, description):
    return {"name": name, "pads": pads, "silk": silk, "description": description}


# Two-pad chips: pad width, pad height, pad centre x, body length, body width
CHIPS = {
    "0201": (0.46, 0.40, 0.345, 0.6, 0.3),
    "0402": (0.54, 0.64, 0.51, 1.0, 0.5),
    "0603": (0.80, 0.95, 0.825, 1.6, 0.8),
    "0805": (1.025, 1.40, 0.9125, 2.0, 1.25),
    "1206": (1.125, 1.75, 1.4625, 3.2, 1.6),
    "1210": (1.125, 2.65, 1.4625, 3.2, 2.5),
    "2512": (1.525, 3.35, 2.975, 6.3, 3.2),
}


def chip(code):
    w, h, x, length, width = CHIPS[code]
    silk = [line((-length / 2 + 0.1, width / 2 + 0.2), (length / 2 - 0.1, width / 2 + 0.2)),
            line((-length / 2 + 0.1, -width / 2 - 0.2), (length / 2 - 0.1, -width / 2 - 0.2))]
    return footprint(code, [pad(1, -x, 0, w, h), pad(2, x, 0, w, h)], silk,
                     f"Chip {code} (pad 1 left)")


def sod(name, pitch, w, h, body_w, body_h):
    """Pad 1 is the cathode, on the left, marked with a bar."""
    silk = box(body_w, body_h) + [line((-body_w / 2 + 0.4, -body_h / 2), (-body_w / 2 + 0.4, body_h / 2))]
    return footprint(name, [pad(1, -pitch / 2, 0, w, h), pad(2, pitch / 2, 0, w, h)], silk,
                     f"{name} diode, pad 1 = cathode")


def sot23():
    pads = [pad(1, -0.9375, 0.95, 1.475, 0.6), pad(2, -0.9375, -0.95, 1.475, 0.6), pad(3, 0.9375, 0, 1.475, 0.6)]
    silk = [line((0.65, 1.56), (-0.2, 1.56)), line((0.65, -1.56), (-0.65, -1.56)), line((0.65, 1.56), (0.65, 0.6)),
            line((0.65, -1.56), (0.65, -0.6))]
    return footprint("SOT-23", pads, silk, "SOT-23: 1 and 2 on the left, 3 on the right")


def qfn(name, count, pitch, body, pad_w, pad_l, ep):
    """Pin 1 at the top of the left side, numbered anticlockwise; the
    exposed pad is the last number + 1."""
    per = count // 4
    span = (per - 1) * pitch
    c = body / 2 - pad_l / 2 + 0.05
    pads = []
    for i in range(per):
        t = -span / 2 + i * pitch
        pads.append(pad(1 + i, -c, -t, pad_l, pad_w))                 # left, top to bottom
        pads.append(pad(1 + per + i, t, -c, pad_w, pad_l))            # bottom, left to right
        pads.append(pad(1 + 2 * per + i, c, t, pad_l, pad_w))         # right, bottom to top
        pads.append(pad(1 + 3 * per + i, -t, c, pad_w, pad_l))        # top, right to left
    pads.append(pad(count + 1, 0, 0, ep, ep, "rect"))
    h = body / 2
    corner = 0.6
    silk = []
    for sx, sy in ((-1, 1), (1, 1), (1, -1), (-1, -1)):
        silk.append(line((sx * h, sy * h), (sx * (h - corner), sy * h)))
        silk.append(line((sx * h, sy * h), (sx * h, sy * (h - corner))))
    silk.append(circle((-h - 0.5, h - 0.3), 0.15))
    return footprint(name, sorted(pads, key=lambda p: p["number"]), silk,
                     f"{name}, {body}x{body} mm, {pitch} mm pitch; exposed pad {ep} mm is approximate, check the datasheet")


def header(rows, cols, pitch, pad_size, drill, name, body=True):
    """Pin 1 at the origin (square), rows going down, odd pins in the first column."""
    pads = []
    n = 1
    for r in range(rows):
        for col in range(cols):
            shape = "rect" if n == 1 else "circle"
            pads.append(pad(n, col * pitch, -r * pitch, pad_size, pad_size, shape, drill))
            n += 1
    silk = []
    if body:
        w, h = cols * pitch, rows * pitch
        silk = box(w, h, (cols - 1) * pitch / 2, -(rows - 1) * pitch / 2)
    return footprint(name, pads, silk, f"{rows * cols} pins, {pitch} mm pitch, through-hole")


def jst_ph(n):
    pads = [pad(i + 1, i * 2.0, 0, 1.2, 1.75, "rect" if i == 0 else "oval", 0.75) for i in range(n)]
    w = (n - 1) * 2.0 + 3.9
    silk = box(w, 4.5, (n - 1) * 1.0, -1.15)
    return footprint(f"JST_PH_B{n}B-PH-K_1x{n:02d}_P2.00mm", pads, silk, f"JST PH, {n} pins, 2.00 mm, vertical")


def terminal(n):
    pads = [pad(i + 1, i * 5.08, 0, 2.6, 2.6, "rect" if i == 0 else "circle", 1.3) for i in range(n)]
    silk = box((n - 1) * 5.08 + 5.0, 8.0, (n - 1) * 2.54, 0.5)
    return footprint(f"TerminalBlock_1x{n:02d}_P5.08mm", pads, silk, f"Screw terminal, {n} pins, 5.08 mm")


def tactile_6x6():
    pads = [pad(1, -3.25, 2.25, 2.0, 2.0, "circle", 1.1), pad(2, 3.25, 2.25, 2.0, 2.0, "circle", 1.1),
            pad(1, -3.25, -2.25, 2.0, 2.0, "circle", 1.1), pad(2, 3.25, -2.25, 2.0, 2.0, "circle", 1.1)]
    silk = box(6.0, 6.0) + [circle((0, 0), 1.75)]
    return footprint("Tactile 6x6 mm", pads, silk, "Tactile switch 6x6 mm, through-hole; pads 1 and 2 each twice")


def radial(name, pitch, diameter, drill):
    pads = [pad(1, -pitch / 2, 0, 1.6, 1.6, "rect", drill), pad(2, pitch / 2, 0, 1.6, 1.6, "circle", drill)]
    silk = [circle((0, 0), diameter / 2), line((-pitch / 2 - 2.0, 1.6), (-pitch / 2 - 1.0, 1.6)),
            line((-pitch / 2 - 1.5, 1.1), (-pitch / 2 - 1.5, 2.1))]
    return footprint(name, pads, silk, f"Radial capacitor, {diameter} mm, {pitch} mm pitch; pad 1 = +")


def crystal_2016():
    """4-pad 2.0 x 1.6 mm crystal: the crystal runs corner to corner between
    pad 1 (bottom left) and pad 2 (top right, the datasheet's pin 3, renumbered
    to match the 2-pin symbol); the other two are case pads (0, no net)."""
    x, y, w, h = 0.675, 0.525, 0.65, 0.55
    pads = [pad(1, -x, -y, w, h), pad(2, x, y, w, h), pad(0, x, -y, w, h), pad(0, -x, y, w, h)]
    return footprint("2016", pads, box(2.4, 2.0), "Crystal 2.0x1.6 mm, 4 pads; check which pads carry the crystal")


def crystal_2012():
    pads = [pad(1, -0.7, 0, 0.6, 1.2), pad(2, 0.7, 0, 0.6, 1.2)]
    return footprint("2012", pads, [line((-0.3, 0.75), (0.3, 0.75)), line((-0.3, -0.75), (0.3, -0.75))],
                     "Crystal 2.0x1.2 mm, 2 pads")


def tactile_3x4_smd():
    pads = [pad(1, -1.85, 1.0, 1.0, 0.75), pad(1, -1.85, -1.0, 1.0, 0.75),
            pad(2, 1.85, 1.0, 1.0, 0.75), pad(2, 1.85, -1.0, 1.0, 0.75)]
    return footprint("Tactile 3x4 mm SMD", pads, box(3.0, 4.0) + [circle((0, 0), 0.8)],
                     "Tactile switch 4.2x3.2 mm SMD; pads 1 and 2 each twice; approximate, check the datasheet")


def slide_spdt():
    pads = [pad(1, -2.54, 0, 1.6, 1.6, "rect", 0.9), pad(2, 0, 0, 1.6, 1.6, "circle", 0.9),
            pad(3, 2.54, 0, 1.6, 1.6, "circle", 0.9)]
    return footprint("Slide SPDT 2.54 mm", pads, box(8.6, 3.6), "Slide switch SPDT, 2.54 mm pitch: 1 = A, 2 = common, 3 = B")


def toggle_spst():
    pads = [pad(1, -2.54, 0, 2.0, 2.0, "rect", 1.2), pad(2, 2.54, 0, 2.0, 2.0, "circle", 1.2)]
    return footprint("Toggle SPST", pads, box(8.0, 6.0), "Toggle switch SPST, 5.08 mm pitch; approximate")


def to220():
    pads = [pad(i + 1, (i - 1) * 2.54, 0, 1.8, 2.4, "rect" if i == 0 else "oval", 1.1) for i in range(3)]
    silk = box(10.2, 4.6, 0, 0.8) + [line((-5.1, 2.0), (5.1, 2.0))]
    return footprint("TO-220", pads, silk, "TO-220 standing up: 1, 2, 3 left to right, 2.54 mm pitch")


def main():
    lib = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "Library"
    out = lib / "Footprints"
    prints = {code: chip(code) for code in CHIPS}
    prints["SOD-123"] = sod("SOD-123", 3.3, 0.9, 1.2, 2.7, 1.6)
    prints["SOD-323"] = sod("SOD-323", 2.2, 0.6, 0.45, 1.7, 1.25)
    prints["SOT-23"] = sot23()
    prints["QFN-48"] = qfn("QFN-48", 48, 0.4, 6.0, 0.2, 0.85, 4.6)
    for n in (1, 2, 3, 4, 5, 6, 8, 10):
        f = header(n, 1, 2.54, 1.7, 1.0, f"PinHeader_1x{n:02d}_P2.54mm")
        prints[f["name"]] = f
    for n in (2, 3, 4, 5, 10):
        f = header(n, 2, 2.54, 1.7, 1.0, f"PinHeader_2x{n:02d}_P2.54mm")
        prints[f["name"]] = f
    f = header(5, 2, 1.27, 1.0, 0.65, "PinHeader_2x05_P1.27mm")
    prints[f["name"]] = f
    for n in (2, 3):
        f = jst_ph(n)
        prints[f["name"]] = f
        f = terminal(n)
        prints[f["name"]] = f
    prints["Tactile 6x6 mm"] = tactile_6x6()
    prints["Radial 6.3x11"] = radial("Radial 6.3x11", 2.5, 6.3, 0.8)
    prints["2016"] = crystal_2016()
    prints["2012"] = crystal_2012()
    prints["Tactile 3x4 mm SMD"] = tactile_3x4_smd()
    prints["Slide SPDT 2.54 mm"] = slide_spdt()
    prints["Toggle SPST"] = toggle_spst()
    prints["TO-220"] = to220()

    if len(sys.argv) > 2:
        prints = {k: v for k, v in prints.items() if sys.argv[2] in k}
    out.mkdir(parents=True, exist_ok=True)
    for name, data in prints.items():
        path = out / (name + ".ecadfoot")
        raw = json.dumps(data, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()
        path.write_bytes(gzip.compress(raw, mtime=0))
        print(path)


if __name__ == "__main__":
    main()
