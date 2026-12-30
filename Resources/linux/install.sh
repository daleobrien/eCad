#!/bin/sh
# Adds eCad to your apps, from the folder this script is in, and makes it what
# opens .ecad files. The program stays in this folder: to move it or bring it
# up to date, run this again from the new one.
set -eu

here=$(cd "$(dirname "$0")" && pwd -P)
data=${XDG_DATA_HOME:-$HOME/.local/share}
id=com.daleobrien.eCad

mkdir -p "$HOME/.local/bin" "$data/applications" "$data/mime/packages" "$data/icons/hicolor"
cp -R "$here/desktop/icons/hicolor/." "$data/icons/hicolor/"
cp "$here/desktop/$id.xml" "$data/mime/packages/$id.xml"

# The whole path, as ~/.local/bin isn't always on the desktop's PATH.
program=$(printf '%s' "$here/bin/ecad" | sed 's/[\\&|]/\\&/g')
sed "s|^Exec=ecad|Exec=\"$program\"|" "$here/desktop/$id.desktop" > "$data/applications/$id.desktop"

# `ecad` in a terminal, unless something else has the name.
link=$HOME/.local/bin/ecad
if [ -L "$link" ] || [ ! -e "$link" ]; then
	ln -sfn "$here/bin/ecad" "$link"
else
	echo "$link is something else, so it was left alone"
fi

# Tell the desktop now; without these it may only notice at the next log in.
if command -v update-mime-database >/dev/null 2>&1; then
	update-mime-database "$data/mime" || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
	update-desktop-database "$data/applications" || true
fi

echo "eCad is in your apps. It runs from $here, so keep that folder."
