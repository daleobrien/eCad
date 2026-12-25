#!/usr/bin/env python3
"""Make the site to publish from the web build: `fingerprint.py BUILD SITE`.

Every file but index.html goes in SITE/assets with a name that changes with its
contents, so browsers can keep it for good, and what loads it is pointed at the
new name. BUILD is left as it is.
"""

import hashlib
import pathlib
import shutil
import sys

# Each file, then the one that loads it and how that names it. A file comes
# before the one that loads it, whose own name depends on it.
LOADED = [
    ("ecad_bg.wasm", "ecad.js", "'{}'", "'{}'"),
    ("library.pack", "files.js", '"./{}"', '"./assets/{}"'),
    ("ecad.js", "index.html", '"./{}"', '"./assets/{}"'),
    ("files.js", "index.html", '"./{}"', '"./assets/{}"'),
]
LARGEST = 25 * 1024 * 1024  # Cloudflare's limit for a file

build, site = map(pathlib.Path, sys.argv[1:])
files = {p.name: p.read_bytes() for p in build.iterdir() if p.is_file()}
unknown = set(files) - {name for name, *_ in LOADED} - {"index.html"}
if unknown:
    sys.exit(f"fingerprint.py doesn't know what loads {', '.join(sorted(unknown))}")

shutil.rmtree(site, ignore_errors=True)
(site / "assets").mkdir(parents=True)
for name, loader, old, new in LOADED:
    content = files[name]
    if len(content) > LARGEST:
        sys.exit(f"{name} is {len(content) / 2**20:.1f} MiB; Cloudflare takes 25")
    stem, kind = name.rsplit(".", 1)
    hashed = f"{stem}-{hashlib.sha256(content).hexdigest()[:10]}.{kind}"
    (site / "assets" / hashed).write_bytes(content)
    old, new = old.format(name).encode(), new.format(hashed).encode()
    if files[loader].count(old) != 1:
        sys.exit(f"{loader} should name {old.decode()} exactly once")
    files[loader] = files[loader].replace(old, new)
    print(f"{name}: assets/{hashed}, {len(content) / 1e6:.1f} MB")
(site / "index.html").write_bytes(files["index.html"])
shutil.copy(pathlib.Path(__file__).with_name("_headers"), site)
