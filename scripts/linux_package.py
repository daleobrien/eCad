#!/usr/bin/env python3
"""Pack a Linux build of eCad for `make linux`.

    scripts/linux_package.py BINARY LIBRARY OUT.tar.gz

The archive holds one folder, named after it: the program, the starter library
where the program looks for it (`library_location.rs`), and what a desktop
needs, which `install.sh` puts in place. Nothing is unpacked on the way.
"""

import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ID = "com.daleobrien.eCad"


def contents(binary, library):
    """Each file to pack: its place in the folder, and where it is now."""
    linux = ROOT / "Resources/linux"
    icons = "desktop/icons/hicolor"
    yield "bin/ecad", binary
    yield "install.sh", linux / "install.sh"
    yield "LICENSE", ROOT / "LICENSE"
    yield f"desktop/{ID}.desktop", linux / f"{ID}.desktop"
    yield f"desktop/{ID}.xml", linux / f"{ID}.xml"
    yield f"{icons}/scalable/apps/{ID}.svg", ROOT / "Resources/eCad-icon.svg"
    # The simpler drawing, where the full one is too small to read.
    for size in ("16x16", "32x32"):
        yield f"{icons}/{size}/apps/{ID}.svg", ROOT / "Resources/eCad-icon-small.svg"
    for path in sorted(library.rglob("*")):
        if path.is_file() and path.name != ".DS_Store":
            yield f"share/ecad/Library/{path.relative_to(library)}", path


def main():
    if len(sys.argv) != 4 or not sys.argv[3].endswith(".tar.gz"):
        sys.exit(__doc__)
    binary, library, out = map(Path, sys.argv[1:])
    folder = out.name.removesuffix(".tar.gz")
    out.parent.mkdir(parents=True, exist_ok=True)

    def plain(info):
        """Nobody's in particular, and only the programs can be run."""
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        runs = info.name in (f"{folder}/bin/ecad", f"{folder}/install.sh")
        info.mode = 0o755 if runs else 0o644
        return info

    with tarfile.open(out, "w:gz") as archive:
        for name, path in contents(binary, library):
            archive.add(path, f"{folder}/{name}", recursive=False, filter=plain)
    print(f"Built {out}")


if __name__ == "__main__":
    main()
