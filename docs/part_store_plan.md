# Part store plan (L): a drawing that stands alone, each shape saved once

Today a drawing saves every placed part whole: its `items` in sheet
coordinates, its `info`, and, for a copy of a library part, a `link`
(library path, offset, turn, mirroring). Footprints are the other way
round: the board only names them, and they're looked up in
`<library>/Footprints/`.

So, with the library gone, a drawing's schematic still opens complete,
but its board can't: every footprint is an amber box with a question
mark, with no pads, so no connections, routing or Gerbers. And 36Keys'
18 identical key switches are saved 18 times over.

This plan does two things:

1. **The drawing keeps the footprints its board uses.** It opens whole,
   board and all, on a machine without the library, or after the library
   has moved on.
2. **Each part's shape is saved once.** Copies that look the same, linked
   to the library or not, share one shape in the file and save only what
   makes each different (its labels' places, its marks).

Phases are **L1–L4**. Each is one commit-sized step that leaves
`make check` passing and the app usable.

| Phase | What | Model, effort |
| ----- | ---- | ------------- |
| L1 | Measure first | done |
| L2 | Footprints in the drawing | done |
| L3 | Shapes saved once | done |
| L4 | Behind the library: mark and update | done |

## Footprints in the drawing (L2)

### What changes

- **`Drawing.footprints`:** the footprints the board uses, by name, as a
  real part of the drawing in memory and in the file (a `footprints`
  table, each the same body a `.ecadfoot` holds). It's additive (drawing
  revision 22): an older app keeps the table (`model::Extra`) and goes on
  using the library as it does today.
- **Where a footprint comes from:** the drawing's own copy first, then the
  library. The app's `footprint_cache` lookups, `BoardCopper`, the Gerbers
  and `ecad-eval`'s `from_ecad` all go through one lookup that does this,
  so the drawing's copy wins everywhere.
- **Filling it:** a footprint goes into the drawing the first time the
  board needs it from the library: placing a part, changing a part's
  footprint, importing a KiCad board, or opening a drawing saved before
  this (filled on open, saved with the next save, not marked as unsaved
  on its own). Footprints no placement uses any more are left out when
  saving.
- **Editing a footprint:** saving one to the library (Save Footprint,
  editing it from the Library activity, **Notch pads clear of holes**)
  also replaces the open drawing's copy, so the board in front of you
  changes as it does today. Other drawings keep their own copy until they
  are updated (L4).
- **Neither has it:** the amber box and the design check's note, as today.

### What it costs

A footprint edit in the library no longer reaches every board by itself.
That's the point (a board doesn't change under you when the library
does), and L4 makes catching up one click.

## Shapes saved once (L3)

### Only saving changes; the model doesn't

`Part.items` stays as it is in memory: every copy's primitives in sheet
coordinates, which rendering, hit tests, the netlist, the board and
checks all read. Only `document::write_drawing`, `write_drawing_text` and
`read_drawing` change. They **reduce** copies as they write and **expand**
them as they read, in a new `part_store.rs`. Nothing else needs to know.
Shapes are worked out from the copies as the drawing is saved, so there
is no table to keep up to date while editing.

### Which copies share a shape

Only parts with `info` (components; wires and plain drawing are left as
they are). Each copy gets a **placement**:

its first pin's place as the offset (its first item's first point if it
has no pin), and the flip and turn, **in degrees**, that bring it to its
shape: turned so it faces along +x (from its anchor to its first other
point), then a quarter turn or none, flipped or not, whichever of the
eight sorts first. So copies turned to any angle or flipped against each
other share a shape, linked or not. A whole number of quarter turns is
made exactly; any other comes back within 1e-9 mm.

Its items taken back through the placement (`unapply`), with the text of
its field labels left out (`sync_labels` puts that back from `info`) and
its field labels themselves left out, give a key: copies with the same
key share a shape. The key rounds coordinates to 1e-6 mm so that copies
placed at different spots still match.

### The table and a reduced copy

```json
"shapes": {
  "9c41…": {"items": [ … ], "from": "Switches/Kailh PG1350.ecadpart"}
},
```

```json
{"id": "…", "info": { … }, "link": { … },
 "shape": {"of": "9c41…", "offset": [120, 80], "rotation": 0,
           "mirrored": false},
 "changed": [[3, { …the whole primitive… }]]}
```

- **A shape** is the first copy's items taken back through its placement,
  field labels included; keyed by a fingerprint (FNV-1a, 64-bit, of its
  text form, S8, which is byte-stable); `from` names the library file when
  that copy was linked. Only shapes shared by two or more copies are
  written; a part with a shape of its own is saved whole, as today.
- **Expanding** a copy: the shape's items through `shape`'s placement,
  then `sync_labels` with the copy's own `info`, then `changed` put in by
  index. `items` is left out.
- **`changed`** holds each item that doesn't come out the same as the
  copy's: labels moved by `label_place` or hidden, no-connect marks, pins
  renumbered by a swap. If the item counts differ, or `changed` would be
  at least as big as the items, the copy is saved whole.
- **Checked as it's written:** the writer expands every copy it reduced
  and compares it with the copy, coordinates within 1e-9 mm (a millionth
  of the Gerbers' 1e-6 mm). A copy that doesn't compare equal is saved
  whole. So turns and float rounding can never move anything that
  matters, and a loaded drawing saves back to the same bytes after its
  first save.

### Versions

An older app reading a reduced copy would find no `items` and show an
empty part, then save it back that way. So this is a **version** (drawing
version 3), not a revision. Upgrading from 2 to 3 is a no-op: a version 2
copy has its `items`. A version 3 file is refused by an older app, as the
format says, rather than damaged. Part and footprint files don't change.

### Left out

- A part that is all one point (a lone pin) can't say which way it
  faces, so only quarter turns of it share a shape.
- Changing the in-memory model so copies hold only a reference. Every
  reader of `items` would have to resolve it, for little gain over doing
  it on save.

## Behind the library (L4)

A drawing now keeps its own footprints and, for linked copies, draws
from the library only when told to. So it says when the library has moved
on:

- **Footprints:** one whose library file differs from the drawing's copy
  is marked in the Library activity's Footprints list and named in the
  design check (as a note, not a problem). **Update** replaces the
  drawing's copy and redraws the board; **Keep** leaves it.
- **Library parts:** a linked copy that `refresh_copies` would redraw
  differently (its items, ignoring label places) is marked on its row in
  the Library activity, with **Update copies**, which runs
  `refresh_copies` as editing the part does today.
- **A library file that's gone** is noted, not an error: the drawing
  keeps working from its own footprints and copies.

## Steps

### L1: measure first

- [x] A throwaway probe (the `ecad-probe` skill) on copies of 36Keys and
  two older drawings: the share of each file that is linked copies'
  `items`, and how many rebuild from their library file.
- [x] Numbers in the progress log (2026-12-21). On 36Keys only 3 of 166
  parts are linked and none rebuilds from today's library; the 18
  identical key switches aren't linked. Sharing them and the linked
  copies would make the gzipped file 17% smaller and the text form 42%.
  So the plan was revised to share copies whether or not they're linked,
  and to keep footprints in the drawing.

### L2: footprints in the drawing

- [x] `Drawing.footprints` and the one lookup (drawing first, then
  library) in `ecad-core`, used by `BoardCopper`, the Gerbers and the
  app's `footprint_cache`, and by `ecad-eval`.
- [x] Filling it: placing, changing a footprint, KiCad board import, and
  opening an older drawing; unused ones left out on save.
- [x] A footprint saved to the library replaces the open drawing's copy.
- [x] Tests: a drawing opens with every pad when the library is empty; an
  older drawing gains its footprints when saved (filling on open turned out
  not to be needed: the board loads them from the library as before, and
  the next save keeps them); a footprint changed in the library doesn't
  change a drawing that has its own copy; a saved footprint replaces the
  drawing's copy, also under a KiCad-style name.
- [x] Drawing revision 22, `docs/file-formats.md`, fixture
  `drawing-v2-r22.json` and its test in `tests/format.rs`;
  `docs/using.md` and `docs/library.md` (a drawing carries its
  footprints).

### L3: shapes saved once

- [x] `crates/ecad-core/src/part_store.rs`: placement, key, fingerprint,
  `reduce` and `expand`, with the write-time check and the fallback to a
  whole copy; parts in `grouped_from` and blocks' parts too.
- [x] `document.rs`: `DRAWING_VERSION` 3, revision 0, the no-op step in
  `migrate`; writing reduces (both forms), reading expands. A copy whose
  shape is missing is an error naming the part, not an empty part.
- [x] Tests: every fixture loads, saves and loads equal (within 1e-9 mm);
  saving twice gives the same bytes; a turned, mirrored multi-unit linked
  copy with moved labels, a no-connect pin and a swap reduces to
  `changed` and expands exactly; unlinked identical copies at different
  places share one shape; a hand-edited copy falls back to whole.
- [x] `docs/file-formats.md` (version 3, `shapes`, `shape`, `changed`), a
  `drawing-v3.json` fixture and its test.
- [x] Measure again with the probe on a copy of 36Keys: the gzipped and
  text sizes before and after, in the progress log.

  **Done (2026-12-21):** the turn is saved in degrees (`rotation`), and
  any angle is matched, not only quarter turns. Pins' numbers, names,
  types and no-connect marks are left out of the match, so swapped or
  marked copies still share a shape and keep those in `changed`. An angle
  that comes back a whole turn apart is kept in `changed` rather than
  rewritten. 36Keys (a copy): text form 422 KB to 294 KB, 18 parts from 2
  shapes; gzipped 19.6 KB with its footprints (21.6 KB after L2 alone).

### L4: behind the library

- [x] Footprints and linked copies marked when the library differs;
  **Update** and **Keep** for footprints, **Update copies** for parts; a
  missing library file noted.
- [x] Tests for each mark and update; `docs/using.md` and
  `docs/library.md`.

  **Done (2026-12-21):** the marks are in the Library activity's rows
  (`sheet_view/library_behind.rs`), worked out by
  `footprints::behind`, `footprints::only_in_drawing`,
  `part_library::copies_behind` and `part_library::links_missing`. The
  design check doesn't name behind footprints: it has no kind of finding
  that isn't a problem, and the Library rows say it where it can be acted
  on. **Keep** lasts until the library is read again; it isn't saved.
