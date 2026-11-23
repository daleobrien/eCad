#!/usr/bin/env python3
"""Build a starter eCad parts library (.ecadpart files: gzip-compressed, minified JSON).

It follows the folder layout and part names of the 2002 Library folder,
whose .part files were empty placeholders. Each part is one group: a
schematic symbol with numbered pins whose outer ends sit on the 10 mm grid.

Usage: make_starter_library.py <output folder>
"""

import gzip
import json
import math
import sys
import uuid
from pathlib import Path

INK = {"r": 0.88, "g": 0.92, "b": 1.0, "a": 1.0}


def prim(kind, points, **kw):
    p = {
        "kind": kind,
        "points": [[float(x), float(y)] for x, y in points],
        "lineWidth": 0.5,
        "color": INK,
        "filled": False,
        "text": "",
        "number": 1,
        "angle": 0.0,
        "radius": 0.0,
    }
    p.update(kw)
    return p


def line(a, b, width=0.5):
    return prim("line", [a, b], lineWidth=width)


def circle(c, r):
    return prim("circle2pt", [c, (c[0] + r, c[1])])


def rect(x0, y0, x1, y1):
    return prim("rectangle", [(x0, y0), (x0, y1), (x1, y1), (x1, y0)])


def pin(origin, angle, length, number, name=""):
    """Origin is the connection point; the pin runs inward along `angle`.
    Names go in the pin table but are hidden on the sheet."""
    return prim("pin", [origin], angle=float(angle), radius=float(length), number=number,
                text=name, pinType="passive", nameHidden=True)


def label(field, text, at):
    """Straight text centred on `at`, showing one of the part's fields."""
    return prim("text", [at], text=text, field=field)


def info(prefix, name="", value="", footprint="", description=""):
    return {"prefix": prefix, "name": name, "value": value, "footprint": footprint,
            "manufacturer": "", "description": description, "datasheet": "", "fields": []}


def arrow(tip, frm, size=2.2):
    """Two short strokes forming an arrowhead at `tip`, pointing away from `frm`."""
    a = math.atan2(tip[1] - frm[1], tip[0] - frm[0])
    out = []
    for da in (math.radians(155), math.radians(-155)):
        out.append(line(tip, (tip[0] + size * math.cos(a + da), tip[1] + size * math.sin(a + da))))
    return out


def part(items, details):
    return [{"id": str(uuid.uuid4()).upper(), "items": items, "info": details}]


def resistor(value, size):
    return part([
        rect(-10, -3.5, 10, 3.5),
        pin((-20, 0), 0, 10, 1),
        pin((20, 0), math.pi, 10, 2),
        label("reference", "R?", (0, 8)),
        label("value", value, (0, -8)),
    ], info("R", value=value, footprint=size, description=f"Resistor, {size}"))


def bjt(name, pnp, description):
    # SOT-23 pinout for BC8xx: 1 base, 2 emitter, 3 collector.
    bar_x = -8
    items = [
        circle((-1, 0), 11),
        pin((-20, 0), 0, 12, 1, "B"),            # base
        line((bar_x, -6), (bar_x, 6), 1.0),      # base bar
        pin((0, 20), -math.pi / 2, 10, 3, "C"),  # collector
        line((bar_x, 3), (0, 7)),
        line((0, 7), (0, 10)),
        pin((0, -20), math.pi / 2, 10, 2, "E"),  # emitter
        line((bar_x, -3), (0, -7)),
        line((0, -7), (0, -10)),
        label("reference", "Q?", (19, 4)),
        label("name", name, (19, -4)),
    ]
    if pnp:
        items += arrow((bar_x + 2.2, -4.1), (0, -7))   # arrow points into the base
    else:
        items += arrow((0, -7), (bar_x, -3))           # arrow points out of the emitter
    return part(items, info("Q", name=name, footprint="SOT-23", description=description))


def nmos(name):
    # TO-220 style pinout: 1 gate, 2 drain, 3 source.
    items = [
        circle((-1, 0), 11),
        pin((-20, 0), 0, 12, 1, "G"),            # gate
        line((-8, -6), (-8, 6), 1.0),            # gate plate
        line((-6, 4), (-6, 7), 1.0),             # channel (enhancement: three pieces)
        line((-6, -1.5), (-6, 1.5), 1.0),
        line((-6, -7), (-6, -4), 1.0),
        pin((0, 20), -math.pi / 2, 10, 2, "D"),  # drain
        line((-6, 5.5), (0, 5.5)),
        line((0, 5.5), (0, 10)),
        pin((0, -20), math.pi / 2, 10, 3, "S"),  # source
        line((-6, -5.5), (0, -5.5)),
        line((0, -5.5), (0, -10)),
        line((-6, 0), (0, 0)),
        line((0, 0), (0, -5.5)),
        label("reference", "Q?", (19, 4)),
        label("name", name, (19, -4)),
    ]
    items += arrow((-5.6, 0), (0, 0))            # N-channel: arrow points in
    return part(items, info("Q", name=name, footprint="TO-220", description="N-channel MOSFET"))


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "Library-eCad")
    parts = {
        "Resistors/0402/100kΩ.0402": resistor("100kΩ", "0402"),
        "Resistors/0603/100kΩ.0603": resistor("100kΩ", "0603"),
        "Resistors/0805/100kΩ.0805": resistor("100kΩ", "0805"),
        "Resistors/1206/100kΩ.1206": resistor("100kΩ", "1206"),
        "Transistors/NPN/BC817": bjt("BC817", False, "NPN transistor, 45 V 500 mA"),
        "Transistors/NPN/BC846AB": bjt("BC846AB", False, "NPN transistor, 65 V 100 mA"),
        "Transistors/PNP/BC807AB": bjt("BC807AB", True, "PNP transistor, 45 V 500 mA"),
        "Transistors/PNP/BC856": bjt("BC856", True, "PNP transistor, 65 V 100 mA"),
        "FET/N Channel/M15N60": nmos("M15N60"),
    }
    for rel, data in parts.items():
        path = out / (rel + ".ecadpart")
        path.parent.mkdir(parents=True, exist_ok=True)
        raw = json.dumps(data, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()
        path.write_bytes(gzip.compress(raw, mtime=0))
        print(path)


if __name__ == "__main__":
    main()
