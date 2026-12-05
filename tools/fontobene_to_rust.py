#!/usr/bin/env python3
"""Convert a FontoBene font into the compact Rust stroke font used by eCad.

Usage:
    python3 tools/fontobene_to_rust.py INPUT.bene OUTPUT.rs
    python3 tools/fontobene_to_rust.py INPUT.bene OUTPUT.rs --ascii

The parser implements the FontoBene 1.0 format: header sections, glyph
references (which are expanded), polylines with optional circular-arc bulges,
and per-glyph trailing whitespace.  Circular arcs are flattened into line
segments because the Gerber backend only draws strokes.

The generated Rust file keeps the API of the old hand-written ``font.rs``:

* ``glyph(c)`` returns the glyph's polylines in FontoBene units (9 units per
  cap height, y pointing up).
* ``ref_polylines(...)`` lays out a single line of text with the font's
  proportional spacing.

Coordinates are emitted as scaled integers and expanded by the ``glyph!`` and
``units!`` macros.  That keeps the generated file much smaller than spelling
out every ``vec![vec![(f64, f64), ...]]`` literally.
"""

from __future__ import annotations

import argparse
import math
import re
import sys
from dataclasses import dataclass, field
from decimal import Decimal, InvalidOperation
from pathlib import Path

CODEPOINT_RE = re.compile(r"^\[([0-9A-Fa-f]{4,6})\]")
NUMBER_RE = re.compile(r"^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$")


@dataclass
class Glyph:
    codepoint: int
    preview: str = ""
    refs: list[int] = field(default_factory=list)
    polylines: list[list[tuple[Decimal, Decimal, Decimal | None]]] = field(
        default_factory=list
    )
    whitespace: Decimal = Decimal(0)
    has_whitespace: bool = False


@dataclass
class Font:
    headers: dict[str, dict[str, list[str]]]
    glyphs: dict[int, Glyph]

    def header(self, section: str, key: str, default: str | None = None) -> str | None:
        values = self.headers.get(section, {}).get(key)
        if not values:
            return default
        return values[-1]


def parse_number(text: str, lineno: int) -> Decimal:
    if not NUMBER_RE.match(text):
        raise ValueError(f"line {lineno}: invalid number {text!r}")
    try:
        return Decimal(text)
    except InvalidOperation:
        raise ValueError(f"line {lineno}: invalid number {text!r}") from None


def parse_polyline(
    text: str, lineno: int
) -> list[tuple[Decimal, Decimal, Decimal | None]]:
    points: list[tuple[Decimal, Decimal, Decimal | None]] = []
    for segment in text.split(";"):
        if not segment:
            raise ValueError(f"line {lineno}: empty coordinate in polyline")
        fields = segment.split(",")
        if len(fields) not in (2, 3):
            raise ValueError(f"line {lineno}: bad coordinate {segment!r}")
        x = parse_number(fields[0], lineno)
        y = parse_number(fields[1], lineno)
        bulge = parse_number(fields[2], lineno) if len(fields) == 3 else None
        if bulge is not None and not -9 <= bulge <= 9:
            raise ValueError(f"line {lineno}: bulge {bulge} is outside -9..9")
        points.append((x, y, bulge))
    return points


def parse_font(path: Path) -> Font:
    headers: dict[str, dict[str, list[str]]] = {}
    glyphs: dict[int, Glyph] = {}
    section: str | None = None
    in_body = False
    current: Glyph | None = None

    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue

        if not in_body:
            if line == "---":
                in_body = True
                continue
            section_match = re.match(r"^\[([^]]+)\]$", line)
            if section_match:
                section = section_match.group(1).strip().lower()
                headers.setdefault(section, {})
                continue
            if section is None or "=" not in line:
                raise ValueError(f"line {lineno}: expected a header entry")
            key, value = line.split("=", 1)
            headers[section].setdefault(key.strip(), []).append(value.strip())
            continue

        declaration = CODEPOINT_RE.match(line)
        if declaration:
            codepoint = int(declaration.group(1), 16)
            if codepoint > 0x10FFFF or 0xD800 <= codepoint <= 0xDFFF:
                raise ValueError(f"line {lineno}: invalid Unicode codepoint")
            if codepoint in glyphs:
                raise ValueError(
                    f"line {lineno}: duplicate glyph U+{codepoint:04X}"
                )
            current = Glyph(codepoint, preview=line[declaration.end() :].strip())
            glyphs[codepoint] = current
            continue

        if current is None:
            raise ValueError(f"line {lineno}: data before the first glyph")

        if line.startswith("@"):
            ref_text = line[1:].strip()
            if not re.match(r"^[0-9A-Fa-f]{4,6}$", ref_text):
                raise ValueError(f"line {lineno}: bad glyph reference {line!r}")
            current.refs.append(int(ref_text, 16))
        elif line.startswith("~"):
            if current.has_whitespace:
                raise ValueError(f"line {lineno}: duplicate whitespace definition")
            current.whitespace = parse_number(line[1:].strip(), lineno)
            current.has_whitespace = True
        else:
            current.polylines.append(parse_polyline(line, lineno))

    if not in_body:
        raise ValueError("missing '---' separator between header and glyphs")
    return Font(headers=headers, glyphs=glyphs)


def arc_segment(
    x0: float, y0: float, x1: float, y1: float, bulge: float, arc_step: float
) -> list[tuple[float, float]]:
    """Points after the start of a circular arc, including its end point.

    A bulge of 9 means +180 degrees (counter-clockwise); -9 means -180 degrees.
    """
    theta = math.radians(bulge * 20.0)
    dx = x1 - x0
    dy = y1 - y0
    chord = math.hypot(dx, dy)
    if chord == 0.0:
        return [(x1, y1)]

    # The centre lies on the perpendicular bisector.  Positive angles put it
    # to the left of the chord, negative angles to the right.
    half = theta / 2.0
    centre_distance = (chord / 2.0) / math.tan(half)
    mx = (x0 + x1) / 2.0
    my = (y0 + y1) / 2.0
    cx = mx - centre_distance * dy / chord
    cy = my + centre_distance * dx / chord

    rx = x0 - cx
    ry = y0 - cy
    steps = max(1, math.ceil(abs(math.degrees(theta)) / arc_step))
    points: list[tuple[float, float]] = []
    for step in range(1, steps + 1):
        if step == steps:
            points.append((x1, y1))
            break
        angle = theta * step / steps
        cos_a = math.cos(angle)
        sin_a = math.sin(angle)
        points.append((cx + rx * cos_a - ry * sin_a, cy + rx * sin_a + ry * cos_a))
    return points


def flatten_polyline(
    points: list[tuple[Decimal, Decimal, Decimal | None]], arc_step: float
) -> list[tuple[Decimal | float, Decimal | float]]:
    if not points:
        return []
    result: list[tuple[Decimal | float, Decimal | float]] = [(points[0][0], points[0][1])]
    for index in range(len(points) - 1):
        x0, y0, bulge = points[index]
        x1, y1, _ = points[index + 1]
        if bulge is None or bulge == 0:
            result.append((x1, y1))
        else:
            result.extend(
                arc_segment(
                    float(x0), float(y0), float(x1), float(y1), float(bulge), arc_step
                )
            )
    return result


def expand_glyphs(
    glyphs: dict[int, Glyph], arc_step: float
) -> tuple[dict[int, list[list[tuple[Decimal | float, Decimal | float]]]], dict[int, Decimal]]:
    """Resolve references and flatten arcs.  References may only point backwards."""
    strokes: dict[int, list[list[tuple[Decimal | float, Decimal | float]]]] = {}
    whitespace: dict[int, Decimal] = {}
    for codepoint, glyph in glyphs.items():
        glyph_strokes: list[list[tuple[Decimal | float, Decimal | float]]] = []
        glyph_whitespace = Decimal(0)
        for ref in glyph.refs:
            if ref not in strokes:
                raise ValueError(
                    f"U+{codepoint:04X}: reference U+{ref:04X} is not defined earlier"
                )
            glyph_strokes.extend(strokes[ref])
            glyph_whitespace = whitespace[ref]
        for polyline in glyph.polylines:
            glyph_strokes.append(flatten_polyline(polyline, arc_step))
        if glyph.has_whitespace:
            glyph_whitespace = glyph.whitespace
        strokes[codepoint] = glyph_strokes
        whitespace[codepoint] = glyph_whitespace
    return strokes, whitespace


def decimal_places(value: Decimal) -> int:
    exponent = value.as_tuple().exponent
    return max(0, -exponent)


def choose_scale(glyphs: dict[int, Glyph]) -> int:
    places = 0
    for glyph in glyphs.values():
        for polyline in glyph.polylines:
            for x, y, _ in polyline:
                places = max(places, decimal_places(x), decimal_places(y))
    if places > 6:
        raise ValueError(
            f"coordinates need {places} decimal places; refusing to make a huge scale"
        )
    return 10**places


def to_units(value: Decimal | float, scale: int) -> int:
    if isinstance(value, Decimal):
        scaled = value * scale
        if scaled != scaled.to_integral_value():
            raise ValueError(f"coordinate {value} is not representable at scale {scale}")
        return int(scaled)
    return int(round(float(value) * scale))


def rust_char(codepoint: int) -> str:
    if codepoint == 0x27:
        return r"'\''"
    if codepoint == 0x5C:
        return r"'\\'"
    if 0x20 <= codepoint <= 0x7E:
        return f"'{chr(codepoint)}'"
    return f"'\\u{{{codepoint:X}}}'"


def rust_float(value: Decimal) -> str:
    text = format(value, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    if not text or text == "-0":
        text = "0"
    if "." not in text:
        text += ".0"
    return text


def format_strokes(
    strokes: list[list[tuple[Decimal | float, Decimal | float]]], scale: int
) -> str:
    blocks = []
    for stroke in strokes:
        points = ";".join(
            f"{to_units(x, scale)},{to_units(y, scale)}" for x, y in stroke
        )
        blocks.append("{" + points + "}")
    return "".join(blocks)


def generate(
    font: Font,
    strokes: dict[int, list[list[tuple[Decimal | float, Decimal | float]]]],
    whitespace: dict[int, Decimal],
    scale: int,
    source_name: str,
    ascii_only: bool,
) -> str:
    codepoints = [
        cp for cp in font.glyphs if not ascii_only or 0x20 <= cp <= 0x7E
    ]
    if not codepoints:
        raise ValueError("no glyphs selected for output")

    name = font.header("font", "name", "FontoBene font")
    version = font.header("font", "version", "")
    font_id = font.header("font", "id", "")
    license_name = font.header("font", "license", "")
    authors = font.headers.get("font", {}).get("author", [])
    letter_spacing = Decimal(font.header("font", "letter_spacing", "0") or "0")
    line_spacing = Decimal(font.header("font", "line_spacing", "9") or "9")
    monospace_width = font.header("font", "monospace_width")
    if monospace_width is not None:
        raise ValueError("monospace_width fonts are not supported yet")

    out: list[str] = []
    add = out.append
    add(f"//! Stroke font generated from `{source_name}` by `tools/fontobene_to_rust.py`.")
    add("//!")
    add(f"//! Font: {name}" + (f" {version}" if version else "") + (f" ({font_id})" if font_id else ""))
    for author in authors:
        add(f"//! Author: {author}")
    if license_name:
        add(f"//! License: {license_name}")
    add("//!")
    add("//! FontoBene coordinates use a 9-unit cap height with y pointing up.")
    add(f"//! Coordinates are stored as integers in units of 1/{scale} of a font unit")
    add("//! and expanded by the `glyph!` macro.")
    add("")
    add("use super::*;")
    add("")
    add("type GlyphStrokes = Vec<Vec<(f64, f64)>>;")
    add("type PlacedGlyph = (f64, GlyphStrokes);")
    add("")
    add("/// Cap height of the font, in FontoBene units.")
    add("pub(crate) const CAP_HEIGHT: f64 = 9.0;")
    add("")
    add("/// Global letter spacing, in FontoBene units.")
    add(f"pub(crate) const LETTER_SPACING: f64 = {rust_float(letter_spacing)};")
    add("")
    add("/// Baseline distance for multi-line text, in FontoBene units.")
    add("#[allow(dead_code)]")
    add(f"pub(crate) const LINE_SPACING: f64 = {rust_float(line_spacing)};")
    add("")
    add(f"const FONT_SCALE: f64 = {float(scale)};")
    add("")
    add("/// Expand one stored integer coordinate to FontoBene units.")
    add("macro_rules! units {")
    add("    ($value:expr) => {")
    add("        $value as f64 / FONT_SCALE")
    add("    };")
    add("}")
    add("")
    add("/// Build polylines from `{x,y;x,y;...}` blocks of scaled coordinates.")
    add("macro_rules! glyph {")
    add("    ( $( { $( $x:expr, $y:expr );* $(;)? } )* ) => {")
    add("        vec![ $( vec![ $( (units!($x), units!($y)) ),* ] ),* ]")
    add("    };")
    add("}")
    add("")
    add("#[rustfmt::skip]")
    add("#[allow(clippy::large_unopt_stack_frames)]")
    add("fn glyph_exact(c: char) -> Option<GlyphStrokes> {")
    add("    match c {")
    for codepoint in codepoints:
        data = format_strokes(strokes[codepoint], scale)
        add(f"        {rust_char(codepoint)} => Some(glyph!({data})),")
    add("        _ => None,")
    add("    }")
    add("}")
    add("")
    add("#[rustfmt::skip]")
    add("fn whitespace_exact(c: char) -> Option<f64> {")
    add("    match c {")
    for codepoint in codepoints:
        if whitespace[codepoint] != 0:
            add(
                f"        {rust_char(codepoint)} => Some({rust_float(whitespace[codepoint])}),"
            )
    add("        _ => None,")
    add("    }")
    add("}")
    add("")
    add("/// A character as polylines on a 9-unit cap-height grid (y up), for")
    add("/// silkscreen strokes.  Unknown characters produce no strokes.")
    add("pub(crate) fn glyph(c: char) -> GlyphStrokes {")
    add("    if let Some(strokes) = glyph_exact(c) {")
    add("        return strokes;")
    add("    }")
    add("    let upper = c.to_ascii_uppercase();")
    add("    if upper != c {")
    add("        if let Some(strokes) = glyph_exact(upper) {")
    add("            return strokes;")
    add("        }")
    add("    }")
    add("    Vec::new()")
    add("}")
    add("")
    add("fn whitespace(c: char) -> f64 {")
    add("    if let Some(whitespace) = whitespace_exact(c) {")
    add("        return whitespace;")
    add("    }")
    add("    let upper = c.to_ascii_uppercase();")
    add("    if upper != c {")
    add("        if let Some(whitespace) = whitespace_exact(upper) {")
    add("            return whitespace;")
    add("        }")
    add("    }")
    add("    0.0")
    add("}")
    add("")
    add("/// `text` as silk polylines, centred on `center`, `size` millimetres tall.")
    add("pub(crate) fn ref_polylines(text: &str, size: f64, center: Pt, mirrored: bool) -> Vec<Vec<Pt>> {")
    add("    let scale = size / CAP_HEIGHT;")
    add("    let mut placed: Vec<PlacedGlyph> = Vec::new();")
    add("    let mut pen = 0.0;")
    add("    let mut ink_left = f64::INFINITY;")
    add("    let mut ink_right = f64::NEG_INFINITY;")
    add("")
    add("    for (index, ch) in text.chars().enumerate() {")
    add("        let strokes = glyph(ch);")
    add("        let mut min_x = f64::INFINITY;")
    add("        let mut max_x = f64::NEG_INFINITY;")
    add("        for &(x, _) in strokes.iter().flatten() {")
    add("            min_x = min_x.min(x);")
    add("            max_x = max_x.max(x);")
    add("        }")
    add("        if min_x.is_finite() {")
    add("            if index == 0 {")
    add("                pen = -min_x;")
    add("            }")
    add("            ink_left = ink_left.min(pen + min_x);")
    add("            ink_right = ink_right.max(pen + max_x);")
    add("        } else {")
    add("            max_x = 0.0;")
    add("        }")
    add("        placed.push((pen, strokes));")
    add("        pen += max_x + whitespace(ch) + LETTER_SPACING;")
    add("    }")
    add("")
    add("    let width = if ink_left.is_finite() {")
    add("        (ink_right - ink_left) * scale")
    add("    } else {")
    add("        0.0")
    add("    };")
    add("    let start_x = center.x - width / 2.0;")
    add("    let base_y = center.y - size / 2.0;")
    add("    let mut out = Vec::new();")
    add("    for (pen, strokes) in placed {")
    add("        for line in strokes {")
    add("            let pts: Vec<Pt> = line")
    add("                .iter()")
    add("                .map(|&(x, y)| {")
    add("                    let mut px = start_x + (pen + x - ink_left) * scale;")
    add("                    if mirrored {")
    add("                        px = 2.0 * center.x - px;")
    add("                    }")
    add("                    Pt::new(px, base_y + y * scale)")
    add("                })")
    add("                .collect();")
    add("            if pts.len() >= 2 {")
    add("                out.push(pts);")
    add("            }")
    add("        }")
    add("    }")
    add("    out")
    add("}")
    add("")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("input", type=Path, help="input .bene file")
    parser.add_argument("output", type=Path, help="output Rust file")
    parser.add_argument(
        "--ascii",
        action="store_true",
        help="only emit printable ASCII glyphs (U+0020..U+007E)",
    )
    parser.add_argument(
        "--arc-step",
        type=float,
        default=15.0,
        metavar="DEGREES",
        help="maximum angle between flattened arc points (default: 15)",
    )
    parser.add_argument(
        "--scale",
        type=int,
        default=None,
        help="integer units per FontoBene unit (default: auto from the coordinates)",
    )
    args = parser.parse_args(argv)

    if args.arc_step <= 0:
        parser.error("--arc-step must be positive")
    if args.scale is not None and args.scale <= 0:
        parser.error("--scale must be positive")

    font = parse_font(args.input)
    strokes, whitespace = expand_glyphs(font.glyphs, args.arc_step)
    scale = args.scale if args.scale is not None else choose_scale(font.glyphs)
    text = generate(
        font,
        strokes,
        whitespace,
        scale,
        args.input.name,
        args.ascii,
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8")

    selected = [
        cp for cp in font.glyphs if not args.ascii or 0x20 <= cp <= 0x7E
    ]
    point_count = sum(
        len(stroke) for cp in selected for stroke in strokes[cp]
    )
    print(
        f"wrote {args.output}: {len(selected)} glyphs, {point_count} points, "
        f"scale 1/{scale}, {len(text):,} bytes",
        file=sys.stderr,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())