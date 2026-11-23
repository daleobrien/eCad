#!/usr/bin/env python3
"""Build a starter eCad parts library (.ecadpart files: gzip-compressed, minified JSON).

It follows the folder layout and part names of the 2002 Library folder,
whose .part files were empty placeholders. Each part is one group: a
schematic symbol with numbered pins whose outer ends sit on the 10 mm grid.

Usage: make_starter_library.py [output folder, default ../Library] [only parts whose path contains this]
"""

import gzip
import json
import math
import sys
import uuid
from pathlib import Path

INK = {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0}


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


def arc(a, mid, b):
    return prim("arc3pt", [a, mid, b])


def two_pin(body, prefix, value, footprint, description, *, left=10, right=10,
            name="", pin_names=("", ""), ref_at=(0, 8), value_at=(0, -8)):
    """A two-terminal part lying left to right: pin 1 on the left at
    (-20, 0), pin 2 on the right at (20, 0), reaching in to the body."""
    items = list(body) + [
        pin((-20, 0), 0, left, 1, pin_names[0]),
        pin((20, 0), math.pi, right, 2, pin_names[1]),
        label("reference", prefix + "?", ref_at),
        label("value", value, value_at),
    ]
    return part(items, info(prefix, name=name, value=value, footprint=footprint, description=description))


def capacitor(value, size, description="Ceramic capacitor"):
    plates = [line((-1.5, -5), (-1.5, 5), 1.0), line((1.5, -5), (1.5, 5), 1.0)]
    return two_pin(plates, "C", value, size, f"{description}, {size}", left=18.5, right=18.5)


def electrolytic(value, size):
    body = [
        line((-1.5, -5), (-1.5, 5), 1.0),
        arc((3, 5), (1.5, 0), (3, -5)),
        line((-6, 4), (-3, 4)), line((-4.5, 2.5), (-4.5, 5.5)),   # + sign by pin 1
    ]
    return two_pin(body, "C", value, size, "Polarised capacitor; pin 1 is +",
                   left=18.5, right=18.5, pin_names=("+", "-"))


def inductor(value, size):
    bumps = [arc((-10 + 5 * i, 0), (-7.5 + 5 * i, 2.5), (-5 + 5 * i, 0)) for i in range(4)]
    return two_pin(bumps, "L", value, size, f"Inductor, {size}")


def ferrite_bead(value, size):
    body = [rect(-8, -3, 8, 3)]
    body[0]["filled"] = True
    return two_pin(body, "FB", value, size, f"Ferrite bead, {value}, {size}", left=12, right=12)


def fuse(value, size):
    body = [rect(-8, -2.5, 8, 2.5), line((-8, 0), (8, 0))]
    return two_pin(body, "F", value, size, f"Fuse, {value}, {size}", left=12, right=12)


def crystal(value, size, description):
    body = [rect(-2, -5, 2, 5), line((-4, -5), (-4, 5), 1.0), line((4, -5), (4, 5), 1.0)]
    return two_pin(body, "Y", value, size, description, left=16, right=16)


def diode(name, size, description, cathode="plain", led=False):
    """Anode (pin 2) on the left, cathode (pin 1) on the right, as the
    usual SOD-123 / LED numbering has pin 1 at the cathode."""
    body = [line((-4, -4), (-4, 4)), line((-4, 4), (4, 0)), line((4, 0), (-4, -4)),
            line((4, -4), (4, 4))]
    if cathode == "zener":
        body += [line((4, 4), (2.5, 5)), line((4, -4), (5.5, -5))]
    elif cathode == "schottky":
        body += [line((4, 4), (5.5, 4)), line((5.5, 4), (5.5, 2.5)),
                 line((4, -4), (2.5, -4)), line((2.5, -4), (2.5, -2.5))]
    ref_at = (0, 8)
    if led:
        for x in (-1, 2.5):
            body.append(line((x, 4.5), (x + 3, 7.5)))
            body += arrow((x + 3, 7.5), (x, 4.5), 1.6)
        ref_at = (0, 13)
    items = list(body) + [
        pin((-20, 0), 0, 16, 2, "A"),
        pin((20, 0), math.pi, 16, 1, "K"),
        label("reference", "D?", ref_at),
        label("value", name, (0, -8)),
    ]
    return part(items, info("D", name=name, value=name, footprint=size, description=description))


def contact(x, y):
    return circle((x, y), 1.0)


def push_button(value, footprint):
    """Normally open push button: two contacts and a plunger bar above."""
    body = [contact(-6, 0), contact(6, 0),
            line((-7, 4), (7, 4)), line((0, 4), (0, 8)), line((-2, 8), (2, 8))]
    return two_pin(body, "SW", value, footprint, "Push button, normally open",
                   left=13, right=13, ref_at=(0, 13), value_at=(0, -6))


def toggle_spst(value, footprint):
    body = [contact(-6, 0), contact(6, 0), line((-5.1, 0.5), (6, 4.5))]
    return two_pin(body, "SW", value, footprint, "Switch, SPST", left=13, right=13,
                   ref_at=(0, 10), value_at=(0, -6))


def switch_spdt(value, footprint):
    """Common (pin 2) on the left, throws (pins 1 and 3) on the right."""
    items = [
        contact(-6, 0), contact(6, 10), contact(6, -10),
        line((-5.1, 0.5), (5.2, 8.6)),
        pin((-20, 0), 0, 13, 2, "COM"),
        pin((20, 10), math.pi, 13, 1, "A"),
        pin((20, -10), math.pi, 13, 3, "B"),
        label("reference", "SW?", (0, 18)),
        label("value", value, (0, -18)),
    ]
    return part(items, info("SW", value=value, footprint=footprint, description="Switch, SPDT"))


def connector_1xn(n, value, footprint, description, screws=False, names=None):
    """Single row: pins on the left, pin 1 at the top, 10 mm apart."""
    bottom = -10 * (n - 1) - 5
    items = [rect(-10, bottom, 0, 5)]
    for i in range(n):
        y = -10 * i
        name = names[i] if names else ""
        p = pin((-20, y), 0, 10, i + 1, name)
        if names:
            p["nameHidden"] = False
        items.append(p)
        if screws:
            items.append(circle((-5, y), 2.5))
            items.append(line((-6.8, y - 1.8), (-3.2, y + 1.8)))
    items += [label("reference", "J?", (-5, 10)), label("value", value, (-5, bottom - 5))]
    return part(items, info("J", value=value, footprint=footprint, description=description))


def connector_2xn(n_rows, value, footprint, description, names=None):
    """Two rows: odd pins on the left, even pins on the right, pin 1 top left."""
    bottom = -10 * (n_rows - 1) - 5
    items = [rect(-10, bottom, 10, 5)]
    for r in range(n_rows):
        y = -10 * r
        for side, number in ((0, 2 * r + 1), (1, 2 * r + 2)):
            name = names[number - 1] if names else ""
            origin, angle = ((-20, y), 0) if side == 0 else ((20, y), math.pi)
            p = pin(origin, angle, 10, number, name)
            if names:
                p["nameHidden"] = False
                p["pinType"] = "passive"
            items.append(p)
    items += [label("reference", "J?", (0, 10)), label("value", value, (0, bottom - 5))]
    return part(items, info("J", value=value, footprint=footprint, description=description))


def pin_shown(origin, angle, length, number, name, pin_type):
    """An IC pin whose name shows inside the body."""
    return prim("pin", [origin], angle=float(angle), radius=float(length), number=number,
                text=name, pinType=pin_type, nameHidden=False)


def nrf54l15():
    """Nordic nRF54L15 in QFN48 (QFAA), laid out by function rather than by
    package position: supply and radio on the left, port P1 on the right,
    port P2 along the top, port P0 and grounds along the bottom.
    Pin numbers follow the QFN48 pinout (exposed pad = 49, VSS)."""
    io = "bidirectional"
    left = [  # (number, name, type), top to bottom
        (10, "VDD", "power"), (22, "VDD", "power"), (36, "VDD", "power"),
        (47, "VDD", "power"), (48, "VDD", "power"),
        (46, "DCC", "output"), (45, "DECD", "power"), (43, "DECA", "power"),
        (33, "DECRF", "power"), (34, "XC1", "passive"), (35, "XC2", "passive"),
        (31, "ANT", "passive"), (30, "nRESET", "input"),
        (25, "SWDIO", io), (26, "SWDCLK", "input"),
    ]
    right = [
        (1, "P1.00/XL1", io), (2, "P1.01/XL2", io), (3, "P1.02/NFC1", io),
        (4, "P1.03/NFC2", io), (5, "P1.04/AIN0", io), (6, "P1.05/AIN1", io),
        (7, "P1.06/AIN2", io), (8, "P1.07/AIN3", io), (9, "P1.08/EXTREF", io),
        (37, "P1.09", io), (38, "P1.10", io), (39, "P1.11/AIN4", io),
        (40, "P1.12/AIN5", io), (41, "P1.13/AIN6", io), (42, "P1.14/AIN7", io),
    ]
    top = [  # left to right
        (11, "P2.00", io), (12, "P2.01", io), (13, "P2.02", io), (14, "P2.03", io),
        (15, "P2.04", io), (16, "P2.05", io), (17, "P2.06", io), (18, "P2.07/SWO", io),
        (19, "P2.08", io), (20, "P2.09", io), (21, "P2.10", io),
    ]
    bottom = [
        (23, "P0.00", io), (24, "P0.01", io), (27, "P0.02", io), (28, "P0.03", io),
        (29, "P0.04", io), (32, "VSS_PA", "power"), (44, "VSS", "power"), (49, "VSS", "power"),
    ]
    items = [rect(-60, -90, 60, 90)]
    for i, (n, name, kind) in enumerate(left):
        items.append(pin_shown((-70, 70 - 10 * i), 0, 10, n, name, kind))
    for i, (n, name, kind) in enumerate(right):
        items.append(pin_shown((70, 70 - 10 * i), math.pi, 10, n, name, kind))
    for i, (n, name, kind) in enumerate(top):
        items.append(pin_shown((-50 + 10 * i, 100), -math.pi / 2, 10, n, name, kind))
    for i, (n, name, kind) in enumerate(bottom):
        items.append(pin_shown((-40 + 10 * i, -100), math.pi / 2, 10, n, name, kind))
    items += [label("reference", "U?", (80, 96)), label("name", "nRF54L15", (80, 86))]
    details = info("U", name="nRF54L15", footprint="QFN-48",
                   description="Multiprotocol 2.4 GHz SoC (Bluetooth LE, 802.15.4, NFC)")
    details["manufacturer"] = "Nordic Semiconductor"
    details["datasheet"] = "https://www.nordicsemi.com/Products/nRF54L15"
    return part(items, details)


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "Library"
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
        "ICs/Nordic/nRF54L15 QFN48": nrf54l15(),
        "Capacitors/0402/100nF.0402": capacitor("100nF", "0402"),
        "Capacitors/0402/1nF.0402": capacitor("1nF", "0402"),
        "Capacitors/0603/100nF.0603": capacitor("100nF", "0603"),
        "Capacitors/0603/1µF.0603": capacitor("1µF", "0603"),
        "Capacitors/0805/10µF.0805": capacitor("10µF", "0805"),
        "Capacitors/1206/22µF.1206": capacitor("22µF", "1206"),
        "Capacitors/Electrolytic/100µF": electrolytic("100µF", "Radial 6.3x11"),
        "Inductors/0603/2.2µH.0603": inductor("2.2µH", "0603"),
        "Inductors/0805/4.7µH.0805": inductor("4.7µH", "0805"),
        "Inductors/1210/10µH.1210": inductor("10µH", "1210"),
        "Ferrite Beads/600Ω@100MHz.0603": ferrite_bead("600Ω@100MHz", "0603"),
        "Fuses/500mA.0805": fuse("500mA", "0805"),
        "Fuses/2A.1206": fuse("2A", "1206"),
        "Crystals/32MHz.2016": crystal("32MHz", "2016", "Crystal, 32 MHz, 2.0x1.6 mm"),
        "Crystals/32.768kHz.2012": crystal("32.768kHz", "2012", "Watch crystal, 32.768 kHz, 2.0x1.2 mm"),
        "Diodes/Signal/1N4148W": diode("1N4148W", "SOD-123", "Signal diode, 75 V 150 mA"),
        "Diodes/Schottky/B5819W": diode("B5819W", "SOD-123", "Schottky diode, 40 V 1 A", "schottky"),
        "Diodes/Zener/BZT52C3V3": diode("BZT52C3V3", "SOD-123", "Zener diode, 3.3 V", "zener"),
        "Diodes/LED/LED Red.0603": diode("LED Red", "0603", "LED, red", led=True),
        "Diodes/LED/LED Green.0603": diode("LED Green", "0603", "LED, green", led=True),
        "Switches/Push Button 6x6": push_button("Push button", "Tactile 6x6 mm"),
        "Switches/Push Button 3x4 SMD": push_button("Push button", "Tactile 3x4 mm SMD"),
        "Switches/Toggle SPST": toggle_spst("SPST", "Toggle SPST"),
        "Switches/Slide SPDT": switch_spdt("SPDT", "Slide SPDT 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x01": connector_1xn(1, "1x01", "PinHeader_1x01_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x02": connector_1xn(2, "1x02", "PinHeader_1x02_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x03": connector_1xn(3, "1x03", "PinHeader_1x03_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x04": connector_1xn(4, "1x04", "PinHeader_1x04_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x05": connector_1xn(5, "1x05", "PinHeader_1x05_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x06": connector_1xn(6, "1x06", "PinHeader_1x06_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x08": connector_1xn(8, "1x08", "PinHeader_1x08_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/1x10": connector_1xn(10, "1x10", "PinHeader_1x10_P2.54mm", "Pin header, 1 row, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/2x02": connector_2xn(2, "2x02", "PinHeader_2x02_P2.54mm", "Pin header, 2 rows, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/2x03": connector_2xn(3, "2x03", "PinHeader_2x03_P2.54mm", "Pin header, 2 rows, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/2x04": connector_2xn(4, "2x04", "PinHeader_2x04_P2.54mm", "Pin header, 2 rows, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/2x05": connector_2xn(5, "2x05", "PinHeader_2x05_P2.54mm", "Pin header, 2 rows, 2.54 mm"),
        "Connectors/Pin Header 2.54mm/2x10": connector_2xn(10, "2x10", "PinHeader_2x10_P2.54mm", "Pin header, 2 rows, 2.54 mm"),
        "Connectors/Debug/Cortex SWD 2x05 1.27mm": connector_2xn(5, "Cortex Debug", "PinHeader_2x05_P1.27mm",
            "ARM Cortex 10-pin SWD debug connector",
            names=["VTref", "SWDIO", "GND", "SWDCLK", "GND", "SWO", "KEY", "NC", "GNDDetect", "nRESET"]),
        "Connectors/JST PH/JST PH 2P": connector_1xn(2, "JST PH 2P", "JST_PH_B2B-PH-K_1x02_P2.00mm",
            "JST PH 2.00 mm, 2 pins (battery)"),
        "Connectors/JST PH/JST PH 3P": connector_1xn(3, "JST PH 3P", "JST_PH_B3B-PH-K_1x03_P2.00mm",
            "JST PH 2.00 mm, 3 pins"),
        "Connectors/Screw Terminal/Screw Terminal 2P": connector_1xn(2, "Terminal 2P", "TerminalBlock_1x02_P5.08mm",
            "Screw terminal, 2 pins, 5.08 mm", screws=True),
        "Connectors/Screw Terminal/Screw Terminal 3P": connector_1xn(3, "Terminal 3P", "TerminalBlock_1x03_P5.08mm",
            "Screw terminal, 3 pins, 5.08 mm", screws=True),
    }
    # An optional second argument only writes parts whose path contains it.
    if len(sys.argv) > 2:
        parts = {k: v for k, v in parts.items() if sys.argv[2] in k}
    for rel, data in parts.items():
        path = out / (rel + ".ecadpart")
        path.parent.mkdir(parents=True, exist_ok=True)
        raw = json.dumps(data, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()
        path.write_bytes(gzip.compress(raw, mtime=0))
        print(path)


if __name__ == "__main__":
    main()
