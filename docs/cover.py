#!/usr/bin/env python3
"""Cover for eCad: a corner of a real schematic, drawn from the starter
library's own .ecadpart files the way the app draws them (black on white,
10 mm alignment dots, a blue selection glow).

Usage: cover.py <library folder> <out.png>   (needs Pillow)
"""

import gzip
import json
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

W, H = 1280, 640
SS = 3                      # drawn 3x larger, then scaled down for smooth edges
S = 4.0 * SS                # pixels per mm
VW, VH = W / 4.0, H / 4.0   # view: 320 x 160 mm, y up
BLUE = (0, 115, 255)
FONTS = ["/System/Library/Fonts/Helvetica.ttc", "/Library/Fonts/Arial.ttf",
         "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]
img = Image.new("RGB", (W * SS, H * SS), "white")
pen = ImageDraw.Draw(img, "RGBA")
_fonts = {}


def font(size):
    px = round(size * S)
    if px not in _fonts:
        for path in FONTS:
            try:
                _fonts[px] = ImageFont.truetype(path, px)
                break
            except OSError:
                continue
        else:
            _fonts[px] = ImageFont.load_default()
    return _fonts[px]


def P(p):
    return (p[0] * S, (VH - p[1]) * S)


def readable(a):
    a = math.atan2(math.sin(a), math.cos(a))
    if a > math.pi / 2:
        a -= math.pi
    elif a <= -math.pi / 2:
        a += math.pi
    return a


def stroke_line(a, b, w=0.5, color=(0, 0, 0, 255)):
    width = max(1, round(w * S))
    pen.line([P(a), P(b)], fill=color, width=width)
    for q in (a, b):                       # round caps
        x, y = P(q)
        r = width / 2
        pen.ellipse([x - r, y - r, x + r, y + r], fill=color)


def text(p, s, size, angle=0.0, anchor="middle"):
    f = font(size)
    box = f.getbbox(s)
    tw, th = box[2] - box[0], round(size * S * 1.3)
    tile = Image.new("RGBA", (tw + 4, th), (0, 0, 0, 0))
    ImageDraw.Draw(tile).text((2 - box[0], th / 2), s, font=f, fill=(0, 0, 0, 255), anchor="lm")
    # Shift so the anchor point (start, middle or end of the text) sits on p.
    shift = {"start": tw / 2, "middle": 0, "end": -tw / 2}[anchor]
    c = (math.cos(angle), math.sin(angle))
    centre = P((p[0] + c[0] * shift / S, p[1] + c[1] * shift / S))
    tile = tile.rotate(math.degrees(angle), expand=True, resample=Image.BICUBIC)
    img.paste(tile, (round(centre[0] - tile.width / 2), round(centre[1] - tile.height / 2)), tile)


def circle_through(a, b, c):
    ax, ay = a; bx, by = b; cx, cy = c
    d = 2 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by))
    ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d
    uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d
    return (ux, uy), math.hypot(ax - ux, ay - uy)


def arc_points(a, m, b, n=24):
    (cx, cy), r = circle_through(a, m, b)
    t0, tm, t1 = (math.atan2(p[1] - cy, p[0] - cx) for p in (a, m, b))
    ccw = (tm - t0) % (2 * math.pi) < (t1 - t0) % (2 * math.pi)
    span = (t1 - t0) % (2 * math.pi) if ccw else -((t0 - t1) % (2 * math.pi))
    return [(cx + r * math.cos(t0 + span * i / n), cy + r * math.sin(t0 + span * i / n)) for i in range(n + 1)]


def polyline(points, w, filled=False, closed=False, color=(0, 0, 0, 255)):
    if filled:
        pen.polygon([P(p) for p in points], fill=color)
    pts = list(points) + ([points[0]] if closed else [])
    for a, b in zip(pts, pts[1:]):
        stroke_line(a, b, w, color)


def draw(item, color=(0, 0, 0, 255), extra=0.0):
    k, pts, w = item["kind"], [tuple(p) for p in item["points"]], item.get("line_width", 0.5) + extra
    if k == "line":
        stroke_line(pts[0], pts[1], w, color)
    elif k == "rectangle":
        polyline(pts, w, item.get("filled", False), closed=True, color=color)
    elif k == "circle2pt":
        c, r = pts[0], math.dist(pts[0], pts[1])
        n = 48
        polyline([(c[0] + r * math.cos(2 * math.pi * i / n), c[1] + r * math.sin(2 * math.pi * i / n)) for i in range(n)],
                 w, closed=True, color=color)
    elif k == "arc3pt":
        polyline(arc_points(*pts), w, color=color)
    elif k == "pin":
        o, a, length = pts[0], item["angle"], item["radius"]
        d = (math.cos(a), math.sin(a))
        end = (o[0] + d[0] * length, o[1] + d[1] * length)
        if extra:
            stroke_line(o, end, w, color)
            return
        num = str(item["number"])
        mid = (o[0] + d[0] * length / 2, o[1] + d[1] * length / 2)
        gap = min(len(num) * 2.1 + 1, length * 0.8) / 2
        stroke_line(o, (mid[0] - d[0] * gap, mid[1] - d[1] * gap), w, color)
        stroke_line((mid[0] + d[0] * gap, mid[1] + d[1] * gap), end, w, color)
        rot = readable(a)
        text(mid, num, 3.5, rot)
        if item.get("text") and not item.get("name_hidden"):
            along = abs(math.atan2(math.sin(rot - a), math.cos(rot - a))) < 0.1
            text((end[0] + d[0] * 1.5, end[1] + d[1] * 1.5), item["text"], 3.5, rot, "start" if along else "end")
    elif k == "text" and not extra:
        text(pts[0], item["text"], 5, anchor=item.get("anchor", "middle"))


def place(definition, at, rotation=0.0, reference=None, value=None, labels=None):
    """labels: {field: (point, anchor)} to put a rotated part's labels beside it."""
    items = []
    for item in definition["items"]:
        item = json.loads(json.dumps(item))
        c, s = math.cos(rotation), math.sin(rotation)
        item["points"] = [[at[0] + x * c - y * s, at[1] + x * s + y * c] for x, y in item["points"]]
        if item["kind"] == "pin":
            item["angle"] += rotation
        if item.get("field") == "reference" and reference:
            item["text"] = reference
        if item.get("field") == "value" and value:
            item["text"] = value
        if labels and item.get("field") in labels:
            item["points"][0], item["anchor"] = labels[item["field"]]
        items.append(item)
    return items


def wire(*pts):
    polyline(pts, 0.5)


def ground(p):
    stroke_line(p, (p[0], p[1] - 4))
    for i, half in enumerate((3, 2, 1)):
        y = p[1] - 4 - 1.2 * i
        stroke_line((p[0] - half, y), (p[0] + half, y))


def power(p, name):
    stroke_line(p, (p[0], p[1] + 4))
    stroke_line((p[0] - 3, p[1] + 4), (p[0] + 3, p[1] + 4))
    text((p[0], p[1] + 7.5), name, 4)


def net_label(p, name):
    text((p[0] + 1, p[1] + 2.5), name, 4, anchor="start")
    stroke_line(p, (p[0] + len(name) * 2.6 + 2, p[1]))


def main():
    global img, pen
    lib = Path(sys.argv[1])

    def part(path):
        data = json.loads(gzip.open(lib / (path + ".ecadpart")).read())
        # Library parts are a small versioned envelope around an array of parts.
        body = data.get("body", data) if isinstance(data, dict) else data
        return body[0]

    d = 1.5 * SS
    for i in range(0, int(VW) + 1, 10):
        for j in range(0, int(VH) + 1, 10):
            x, y = P((i, j))
            pen.rectangle([x - d / 2, y - d / 2, x + d / 2, y + d / 2], fill=(160, 160, 160))

    ic = place(part("ICs/XIAO-nRF54LM20A-SMD"), (-100, 150), reference="U1")
    r1 = place(part("Resistors/0402/100kΩ.0402"), (90, 90), reference="R1", value="330Ω")
    d1 = place(part("Diodes/LED/LED Green.0603"), (150, 90), reference="D1")
    sw = place(part("Switches/Push Button 6x6"), (90, 50), reference="SW1")
    c1 = place(part("Capacitors/0402/100nF.0402"), (210, 60), math.pi / 2, reference="C1",
               labels={"reference": ((216, 64), "start"), "value": ((216, 56), "start")})
    j1 = place(part("Connectors/Pin Header 2.54mm/1x03"), (290, 130), reference="J1", value="UART")

    # The selected part glows blue, as on the sheet: drawn solid on its own
    # layer, then laid over the sheet at a third strength.
    sheet, img = img, Image.new("RGBA", img.size, (0, 0, 0, 0))
    pen = ImageDraw.Draw(img)
    for item in sw:
        if item["kind"] != "text":
            draw(item, BLUE + (255,), extra=2.0)
    glow = img
    glow.putalpha(glow.getchannel("A").point(lambda a: a * 0.35))
    img = sheet
    img.paste(glow, (0, 0), glow)
    pen = ImageDraw.Draw(img, "RGBA")

    wire((50, 130), (270, 130))
    wire((50, 120), (270, 120))
    wire((270, 110), (255, 110), (255, 105))
    ground((255, 105))
    wire((50, 90), (70, 90))
    wire((110, 90), (130, 90))
    wire((170, 90), (185, 90), (185, 85))
    ground((185, 85))
    wire((50, 50), (70, 50))
    wire((110, 50), (125, 50), (125, 45))
    ground((125, 45))
    power((210, 80), "VDD")
    ground((210, 40))
    wire((50, 20), (75, 20))
    net_label((75, 20), "SWDIO")
    wire((50, 10), (75, 10))
    net_label((75, 10), "SWCLK")

    for items in (ic, r1, d1, sw, c1, j1):
        for item in items:
            draw(item)
    img.resize((W, H), Image.LANCZOS).save(sys.argv[2])


if __name__ == "__main__":
    main()
