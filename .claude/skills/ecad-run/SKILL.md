---
name: ecad-run
description: Launch the eCad app on a scratch copy of a drawing and look at it, to check a UI change (a card, a button, a mark on the sheet or board) actually works and fits before telling the user it's done. Use after changing anything in crates/ecad-app that the user will see, or when the user asks to run or screenshot the app.
---

# Run eCad and look at a change

Tests can't tell whether a card fits its panel or a mark is visible. Look.

## Rules

- **Always open a copy.** Autosave writes the drawing's own file, so opening
  `~/Documents/36Keys.ecad` would change the user's drawing. Copy it to the
  scratchpad and open the copy.
- Stop only the app you started (by the background task or its process id).
- The app shares its state folder (engine choice, palette layout, recent
  files) with the user's own eCad; don't change settings you weren't asked to.

## Launch

```bash
cp ~/Documents/36Keys.ecad <scratchpad>/run-copy.ecad
PATH="/opt/homebrew/opt/rustup/bin:$PATH" cargo run -p ecad-app -- <scratchpad>/run-copy.ecad
```

Run it with `run_in_background` (it keeps running). The debug build is enough;
`make app` builds the release bundle `eCad.app` and is only needed for the
bundle itself. The first argument is the file to open.

## Look

Use computer use on the app (it runs as `ecad`): `request_access` for it, then
`app_screenshot`, `app_click`, `app_zoom` to read a card closely. Typical paths:

- **Board, Route activity**: the Connections card (Swaps, Nudges, Options with
  the Engine row and Show toggles).
- **Sheet**: pins' marks (swapped dot, swap set colours), hover highlights.
- **A part's cards**: select it; Pins (with each pin's swap set), Datasheet, Interfaces, Block.

Check what the change promised: it fits the panel (nothing cut off on the
right), buttons are reachable, text reads, the mark shows where expected.

## Report

Say what you saw (a screenshot helps: send it with SendUserFile), and what you
couldn't reach. If you couldn't look, say so plainly: "not seen in the app".
Then stop the app you started.
