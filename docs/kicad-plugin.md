# The KiCad plugin

A prototype. It puts a **Route with eCad** button in KiCad's PCB editor. The
button routes the board's open connections with eCad's router and adds the
tracks and vias as one undo step. Tracks and vias already on the board are never
moved or taken away.

It needs KiCad 9 or later. It has only been tried with KiCad 10.0.6 on a Mac.

## Install it

1. `make kicad-plugin` builds `build/kicad-plugin/ecad-router`.
2. Copy that folder into KiCad's plugins folder. **Tools ▸ External Plugins ▸
   Reveal Plugin Folder** shows it; on a Mac it's `~/Documents/KiCad/10.0/plugins`.
3. In KiCad's settings, under **Plugins**, turn on **Enable KiCad API**.
4. Start KiCad again. The first time, it downloads the plugin's Python library
   (`kicad-python`), and the button shows once that's done.

## Use it

- Save the board first: the rules come from the saved `.kicad_pro`. The board
  itself is read from the editor, saved or not.
- Press the button. It looks for better ways for up to a minute, and a little
  longer to finish off; small boards take seconds. `ECAD_SECONDS`
  in KiCad's environment changes that. Don't edit meanwhile: if the board
  has changed, nothing is added.
- A window says how many connections were open and how many still are, or why
  nothing was added.
- Then press **B** to refill the zones, and run the DRC.

## What it doesn't do

- Custom rules (`.kicad_dru`) aren't kept to, nor a net class's own via or
  differential pair sizes. The rest of what an import leaves out is
  under Import KiCad Board in [Using eCad](using.md#importing-from-kicad).
- It never pushes tracks aside to make room, and never swaps pins.
- eCad takes a part's pads with the same number as joined inside it, so it
  leaves those open where KiCad wants a track.
- It has no progress bar and no way to stop it.
- It isn't in KiCad's Plugin and Content Manager.

## How it works

`plugin/route_with_ecad.py` in `crates/ecad-kicad` asks KiCad for the board's
text over its IPC API, and writes it to a temporary folder with copies of the
project's rules. The program beside it reads that and prints the copper to add:

```
ecad-kicad route board.kicad_pcb --seconds 60
```

The JSON has `open_before` and `open_after`, `stopped` (out of time), `notes`
(what eCad couldn't read exactly), and `tracks` and `vias` in KiCad's own
nanometres, layer names and net names. `ECAD_KICAD` names another program for the
plugin to run.
