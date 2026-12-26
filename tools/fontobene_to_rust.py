#!/usr/bin/env python3
"""Convert a FontoBene font into the stroke font table used by eCad.

Usage:
    python3 tools/fontobene_to_rust.py newstroke.bene crates/ecad-core/src/gerber/glyphs.rs

NewStroke Bene is at https://github.com/fontobene/fontobene-fonts.

The parser implements the FontoBene 1.0 format: header sections, glyph
references (which are expanded), polylines with optional circular-arc bulges,
and per-glyph trailing whitespace.  Arcs are kept.  A polyline with none, as
all of NewStroke's are, has smooth ones fitted to it (``fit_arcs.py``), its
sharp corners left; ``--lines`` leaves it as it is.

The table holds each glyph's left and right edge as the font has them, so
fitting arcs doesn't change the spacing.  ``gerber/font.rs`` lays text out.
"""

from __future__ import annotations

import argparse
import math
import re
import sys
from dataclasses import dataclass, field
from decimal import Decimal, InvalidOperation
from pathlib import Path

import fit_arcs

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


Stroke = list[tuple[int, int, int]]
"""Points and the bulge of the piece leaving each, in units of 1/SCALE."""

SCALE = 100
FULL_BULGE = 9 * SCALE


@dataclass
class Outline:
    left: int = 0
    right: int = 0
    space: int = 0
    strokes: list[Stroke] = field(default_factory=list)


def scaled(value: Decimal | float) -> int:
    return round(float(value) * SCALE)


def arc_stroke(
    points: list[tuple[Decimal, Decimal, Decimal | None]], fit: bool
) -> Stroke:
    if not fit or any(bulge for _, _, bulge in points):
        # A bulge on the last point has no piece to bend.
        bulges = [bulge or 0 for _, _, bulge in points[:-1]] + [0]
        return [(scaled(x), scaled(y), scaled(b)) for (x, y, _), b in zip(points, bulges)]
    line = [(float(x), float(y)) for x, y, _ in points]
    stroke = [
        (scaled(x), scaled(y), scaled(math.degrees(sweep) / 20))
        for x, y, sweep in fit_arcs.fit(line)
    ]
    check_fit(line, stroke)
    return stroke


def check_fit(line: list[tuple[float, float]], stroke: Stroke) -> None:
    """Fails where the fitted stroke, as it's written, strays from ``line``."""
    drawn = [(stroke[0][0] / SCALE, stroke[0][1] / SCALE)]
    for (_, _, bulge), (x, y, _) in zip(stroke, stroke[1:]):
        if abs(bulge) > FULL_BULGE:
            raise ValueError(f"an arc of more than half a turn fitted to {line}")
        sweep = math.radians(bulge / SCALE * 20)
        drawn += fit_arcs.arc_points(drawn[-1], (x / SCALE, y / SCALE), sweep)
    if len(line) < 2 or len(drawn) < 2:
        return
    most = fit_arcs.TOLERANCE + 0.02
    if any(fit_arcs.to_line(p, line) > most for p in drawn) or any(
        fit_arcs.to_line(p, drawn) > most for p in line
    ):
        raise ValueError(f"the arcs fitted to {line} stray from it")


def expand_glyphs(glyphs: dict[int, Glyph], fit: bool) -> dict[int, Outline]:
    """Resolve references and fit arcs.  References may only point backwards."""
    out: dict[int, Outline] = {}
    for codepoint, glyph in glyphs.items():
        outline = Outline()
        edges: list[int] = []
        for ref in glyph.refs:
            if ref not in out:
                raise ValueError(
                    f"U+{codepoint:04X}: reference U+{ref:04X} is not defined earlier"
                )
            outline.strokes += out[ref].strokes
            if out[ref].strokes:
                edges += [out[ref].left, out[ref].right]
            outline.space = out[ref].space
        for polyline in glyph.polylines:
            outline.strokes.append(arc_stroke(polyline, fit))
            edges += [scaled(x) for x, _, _ in polyline]
        if glyph.has_whitespace:
            outline.space = scaled(glyph.whitespace)
        if edges:
            outline.left, outline.right = min(edges), max(edges)
        out[codepoint] = outline
    return out


def rust_char(codepoint: int) -> str:
    if codepoint == 0x27:
        return r"'\''"
    if codepoint == 0x5C:
        return r"'\\'"
    if 0x20 <= codepoint <= 0x7E:
        return f"'{chr(codepoint)}'"
    return f"'\\u{{{codepoint:X}}}'"


def generate(font: Font, outlines: dict[int, Outline], source_name: str) -> str:
    if font.header("font", "monospace_width") is not None:
        raise ValueError("monospace_width fonts are not supported yet")
    name = font.header("font", "name", "FontoBene font")
    version = font.header("font", "version", "")
    font_id = font.header("font", "id", "")
    license_name = font.header("font", "license", "")
    spacing = Decimal(font.header("font", "letter_spacing", "0") or "0")

    out: list[str] = []
    add = out.append
    add("//! The stroke font's glyphs, made by `tools/fontobene_to_rust.py` from")
    add(f"//! `{source_name}`: change that, not this. `font.rs` lays them out.")
    add("//!")
    add(f"//! Font: {name}" + (f" {version}" if version else "") + (f" ({font_id})" if font_id else ""))
    for author in font.headers.get("font", {}).get("author", []):
        add(f"//! Author: {author}")
    if license_name:
        add(f"//! License: {license_name}")
    add("")
    add("use super::font::Glyph;")
    add("")
    add("/// Between letters, in the table's units.")
    add(f"pub(super) const LETTER_SPACING: i16 = {scaled(spacing)};")
    add("")
    add("/// Every glyph, in the order of their characters.")
    add("#[rustfmt::skip]")
    add("pub(super) static GLYPHS: &[(char, Glyph)] = &[")
    for codepoint in sorted(outlines):
        glyph = outlines[codepoint]
        strokes = ",".join(
            "&[" + ",".join(f"({x},{y},{b})" for x, y, b in stroke) + "]"
            for stroke in glyph.strokes
        )
        add(
            f"    ({rust_char(codepoint)}, Glyph {{ left: {glyph.left}, right: {glyph.right}, "
            f"space: {glyph.space}, strokes: &[{strokes}] }}),"
        )
    add("];")
    add("")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("input", type=Path, help="input .bene file")
    parser.add_argument("output", type=Path, help="output Rust file")
    parser.add_argument(
        "--lines",
        action="store_true",
        help="keep straight pieces straight, with no arcs fitted to them",
    )
    args = parser.parse_args(argv)

    font = parse_font(args.input)
    outlines = expand_glyphs(font.glyphs, not args.lines)
    text = generate(font, outlines, args.input.name)
    args.output.write_text(text, encoding="utf-8")

    strokes = [s for o in outlines.values() for s in o.strokes]
    arcs = sum(1 for s in strokes for p in s if p[2])
    print(
        f"wrote {args.output}: {len(outlines)} glyphs, "
        f"{sum(len(s) - 1 for s in strokes)} pieces, {arcs} of them arcs, "
        f"{len(text):,} bytes",
        file=sys.stderr,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
