"""Route with eCad: routes the open KiCad board's open connections.

A copy of the board goes to the `ecad-kicad` program beside this file, and the
tracks and vias it prints are added to the board as one undo step. Nothing that's
on the board is moved or taken away. What came of it is printed, and shown in a
window when KiCad ran this.

ECAD_KICAD names another program to run, and ECAD_SECONDS how long it may route.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from kipy import KiCad
from kipy.board_types import Net, Track, Via, ViaType
from kipy.geometry import Vector2
from kipy.util.board_layer import layer_from_canonical_name

SECONDS = os.environ.get("ECAD_SECONDS", "60")


def program():
    name = "ecad-kicad.exe" if os.name == "nt" else "ecad-kicad"
    return os.environ.get("ECAD_KICAD") or str(Path(__file__).resolve().parent / name)


def route(text, board):
    """What `ecad-kicad` makes of `text`, the board as KiCad would save it."""
    with tempfile.TemporaryDirectory(prefix="ecad-") as folder:
        copy = Path(folder) / "board.kicad_pcb"
        copy.write_text(text, encoding="utf-8")
        # The rules as last saved: File > Save keeps Board Setup's there.
        saved = Path(board.get_project().path) / board.name
        for kind in (".kicad_pro", ".kicad_dru"):
            if saved.with_suffix(kind).is_file():
                shutil.copy(saved.with_suffix(kind), copy.with_suffix(kind))
        done = subprocess.run(
            [program(), "route", str(copy), "--seconds", SECONDS],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
        )
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip() or f"ecad-kicad ended with {done.returncode}")
    return json.loads(done.stdout)


def items(reply):
    """The tracks and vias in `reply`, as KiCad's."""
    made = []
    for t in reply["tracks"]:
        track = Track()
        track.start = Vector2.from_xy(*t["start"])
        track.end = Vector2.from_xy(*t["end"])
        track.width = t["width"]
        track.layer = layer_from_canonical_name(t["layer"])
        made.append((track, t["net"]))
    for v in reply["vias"]:
        via = Via()
        via.position = Vector2.from_xy(*v["at"])
        via.diameter = v["diameter"]
        via.drill_diameter = v["drill"]
        if v["blind"]:
            via.type = ViaType.VT_BLIND_BURIED
            first, last = (layer_from_canonical_name(name) for name in v["layers"])
            via.padstack.drill.start_layer = first
            via.padstack.drill.end_layer = last
        made.append((via, v["net"]))
    for item, net in made:
        if net:
            item.net = Net(name=net)
    return [item for item, _ in made]


def add(board, new):
    """`new` put on the board as one undo step, or none of it."""
    commit = board.begin_commit()
    try:
        created = board.create_items(new)
        if len(created) != len(new):
            raise RuntimeError(f"KiCad took {len(created)} of {len(new)} tracks and vias")
    except BaseException:
        board.drop_commit(commit)
        raise
    board.push_commit(commit, "Route with eCad")


def say(text):
    """Print `text`, and show it if KiCad ran this: KiCad itself wouldn't."""
    print(text)
    if "KICAD_API_SOCKET" not in os.environ:
        return
    try:
        import wx  # KiCad's own Python has it

        app = wx.App()
        wx.MessageBox(text, "Route with eCad", wx.OK | wx.STAY_ON_TOP)
        app.Destroy()
    except Exception as error:  # a Python with no wx, or no display
        print(f"no window to show that in: {error}", file=sys.stderr)


def main():
    """Route the open board. What to say of it."""
    # A big board takes KiCad a while to write out.
    board = KiCad(timeout_ms=60_000).get_board()
    before = board.get_as_string()
    reply = route(before, board)
    for note in reply["notes"]:
        print(f"Note: {note}")
    if reply["open_before"] == 0:
        return "Nothing is open."
    new = items(reply)
    if not new:
        return f"No way was found for the {reply['open_before']} open connections."
    if board.get_as_string() != before:
        raise RuntimeError("The board changed while it was being routed.")
    add(board, new)
    return (
        f"{reply['open_before']} connections were open, {reply['open_after']} are now"
        + (" (out of time)." if reply["stopped"] else ".")
        + "\n\nPress B to refill the zones, then run the DRC."
    )


if __name__ == "__main__":
    try:
        say(main())
    except Exception as error:
        say(f"Nothing was added. {error}")
        sys.exit(1)
