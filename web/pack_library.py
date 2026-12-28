#!/usr/bin/env python3
"""Pack the starter library into one file for the web version:
`pack_library.py LIBRARY OUT`. `starter_library.rs` says how it's laid out."""

import json
import pathlib
import sys

library, out = map(pathlib.Path, sys.argv[1:])
kinds = {".ecadpart", ".ecadfoot"}
files = sorted(p for p in library.rglob("*") if p.suffix in kinds or p.name == "LICENSES.md")
contents = [p.read_bytes() for p in files]
names = [p.relative_to(library).as_posix() for p in files]
listed = [[name, len(content)] for name, content in zip(names, contents)]
head = json.dumps(listed, separators=(",", ":"), ensure_ascii=False)
out.write_bytes(head.encode() + b"\n" + b"".join(contents))
