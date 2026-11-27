#!/usr/bin/env python3
"""Convert eCad files from the original Swift format to the new Rust format.

The Swift app saved gzip-compressed, minified JSON with camelCase keys
(`lineWidth`, `sheetSize`, `noConnect`, ...). The Rust app keeps the same JSON
values but uses snake_case keys and wraps the document in a small versioned
envelope:

    {"format": "ecad.drawing", "version": 2, "body": { ... }}

This script reads old files (gzip or plain JSON, with extensions
`.ecad`, `.ecadpart`, `.ecadfoot`), renames the keys recursively, and writes
the new file. Points (`[x, y]`), colours (`{r, g, b, a}`), enum strings
(`"openCollector"`, `"circle3pt"`, ...) and UUIDs are left untouched.

Back up your library first: this rewrites files.

Usage
    ecad_convert.py PATH [PATH ...]            # writes NAME.new next to each
    ecad_convert.py --in-place PATH [PATH ...] # rewrites the files in place
    ecad_convert.py --plain PATH               # write readable JSON, not gzip

PATH may be a file or a directory (searched recursively for the three
extensions). Nothing is overwritten unless you pass --in-place.
"""

import argparse
import gzip
import json
import re
import sys
from pathlib import Path

# File extension -> envelope format tag.
FORMATS = {
    ".ecad": "ecad.drawing",
    ".ecadpart": "ecad.part",
    ".ecadfoot": "ecad.footprint",
}

FORMAT_VERSION = 2


def read_json(path: Path):
    """Read gzip or plain JSON."""
    data = path.read_bytes()
    if data[:2] == b"\x1f\x8b":
        data = gzip.decompress(data)
    return json.loads(data)


def snake_case(key: str) -> str:
    """camelCase / PascalCase -> snake_case, leaving existing keys alone.

    `lineWidth` -> `line_width`, `sheetSize` -> `sheet_size`, `x` -> `x`.
    """
    return re.sub(r"(?<!^)(?=[A-Z])", "_", key).lower()


def convert_keys(value):
    """Recursively rename object keys; leave arrays and scalars as they are."""
    if isinstance(value, dict):
        return {snake_case(k): convert_keys(v) for k, v in value.items()}
    if isinstance(value, list):
        return [convert_keys(v) for v in value]
    return value


def encode(doc, plain: bool) -> bytes:
    if plain:
        return (json.dumps(doc, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    raw = json.dumps(doc, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    # mtime=0 keeps the output byte-for-byte reproducible.
    return gzip.compress(raw, mtime=0)


def targets(paths):
    for arg in paths:
        path = Path(arg)
        if path.is_dir():
            for file in sorted(path.rglob("*")):
                if file.is_file() and file.suffix in FORMATS:
                    yield file
        elif path.is_file():
            if path.suffix not in FORMATS:
                print(f"skipping {path}: not an eCad file", file=sys.stderr)
                continue
            yield path
        else:
            print(f"skipping {path}: no such file or directory", file=sys.stderr)


def convert_file(path: Path, in_place: bool, plain: bool) -> Path:
    fmt = FORMATS[path.suffix]
    old = read_json(path)
    doc = {
        "format": fmt,
        "version": FORMAT_VERSION,
        "body": convert_keys(old),
    }
    out = path if in_place else path.with_name(path.name + ".new")
    out.write_bytes(encode(doc, plain))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Convert eCad files from the Swift format to the Rust format.",
    )
    parser.add_argument("paths", nargs="+", help="files or directories to convert")
    parser.add_argument(
        "--in-place",
        action="store_true",
        help="rewrite the files (default writes NAME.new next to them)",
    )
    parser.add_argument(
        "--plain",
        action="store_true",
        help="write readable JSON instead of gzip (useful for inspection)",
    )
    args = parser.parse_args()

    written = 0
    for path in targets(args.paths):
        out = convert_file(path, args.in_place, args.plain)
        written += 1
        print(f"{path} -> {out}")
    if written == 0:
        print("nothing converted", file=sys.stderr)
        return 1
    print(f"converted {written} file{'s' if written != 1 else ''}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
