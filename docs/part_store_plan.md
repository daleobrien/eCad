# Part store plan (L): each library part saved once

Today a drawing saves every placed copy of a library part whole: its
`items` in sheet coordinates, its `info`, and a `link` (library path,
offset, turn, mirroring). Five copies of `Resistors/100k 0603.ecadpart`
are five full drawings of a resistor in the file. The link is only a note
of where a copy came from; `link.revision` is in the format but nothing
ever sets it. Footprints, by contrast, are saved once, in the library, and
named from the drawing, so a drawing isn't whole without its library.

This plan saves each library part's drawing **once**, in a table in the
drawing, and has each copy refer to it, saving only what makes that copy
different. A drawing stays whole on its own, gets smaller and its text
form (S8) diffs more clearly, and the drawing can tell when the library
has moved on from what its copies were drawn from.

Phases are **L1–L4**. Each is one commit-sized step that leaves
`make check` passing and the app usable. L1 decides whether the rest is
worth doing.

## The design

### Only saving changes; the model doesn't

`Part.items` stays as it is in memory: every copy's primitives in sheet
coordinates, which rendering, hit tests, the netlist, the board and
checks all read. Only `document::write_drawing` and `read_drawing` change.
They **reduce** linked copies as they write and **expand** them as they
read. Nothing outside `document.rs` and a new `part_store.rs` needs to
know about it.

### A table of definitions, keyed by fingerprint

A new drawing-level table, as `format-plan.md` asks for shared things:

```json
"definitions": {
  "9c41…": {"path": "Resistors/100k 0603.ecadpart",
            "items": [ … ], "units": [ … ], "info": { … }}
}
```

- **Key:** a fingerprint (a hash of the definition's text form, S8, which
  is byte-stable) of what the copy was **drawn from**, not of the library
  file as it is now. Two copies of one path drawn from different versions
  of the file (one placed before a library edit, one after) get two
  entries, so expanding either gives back exactly what was saved.
- **`link.revision`** gets its intended meaning: the key of the copy's
  definition. Placing a copy (`insert_library_part`) and redrawing it
  (`refresh_copies`) set it from the definition they used.
- **Kept only while used:** writing puts in the definitions that some saved
  copy refers to (`grouped_from` and block members included) and leaves out
  the rest.

### A copy saves what makes it different

To reduce a copy, the writer rebuilds it from its definition: the unit's
items through `link.apply`, then `sync_labels` with the copy's own `info`.
Then it compares the result with the copy's `items`, item by item. A
copy's own changes are all in-place edits of items the definition already
has: labels moved by `label_place` or hidden, pins marked no-connect
(`keep_marks`), pin numbers traded by swaps (`keep_swaps`). So:

```json
{"id": "…", "info": { … },
 "link": {"path": "…", "offset": [120, 80], "rotation": 0,
          "mirrored": false, "revision": "9c41…"},
 "changed": [[3, { …the whole primitive… }], [4, { … }]]}
```

- **`changed`:** `[index, primitive]` for each item that differs from the
  rebuilt one. Left out when there are none, and `items` is left out too.
- **Falling back is always allowed:** if the item counts differ (the copy
  was edited past what the definition has), or a definition can't be
  rebuilt, the copy is saved whole with `items`, as it is today. A copy
  never loses anything by being reduced.
- **Checked as it's written:** the writer expands every copy it reduced
  and checks the result equals the copy. If it doesn't, it saves that copy
  whole. This keeps floating-point turns and any future per-copy edit safe
  without the reducer having to know about them.

### Versions

An older app reading a reduced copy would find no `items` and show an
empty part, then save it back that way. So this is a **version** (drawing
version 3), not a revision. The migration from 2 to 3 is a no-op: a
version 2 copy has its `items` and expands to itself. A version 3 file is
refused by an older app, as the format says, rather than damaged.

Parts and footprint files don't change.

## Phases

| Phase | What | Model, effort |
| ----- | ---- | ------------- |
| L1 | Measure first | Sonnet, medium |
| L2 | Definitions table, reduce and expand | Opus, high |
| L3 | Out-of-date copies | Sonnet, medium |
| L4 | Footprints in the drawing (optional) | Opus, medium |

### L1: measure first

- [x] A throwaway probe (the `ecad-probe` skill) on real drawings (36Keys
  and the corpus's stand-in schematics): the share of each file's bytes
  that is linked copies' `items`; how many copies would rebuild exactly
  from their library file today; and how big `changed` would be for the
  rest.
- [x] Note the numbers in the progress log. If linked copies are a small
  share of real files (boards and tracks may dominate), stop here, say so
  in `roadmap.md`, and delete this plan.

  **Result (2026-12-21):** on 36Keys only 3 of 166 parts are linked, none
  rebuilds exactly from today's library, and the 18 identical key switches
  aren't linked at all, so this plan as written saves nothing there. The
  best case, sharing the switches too, makes the gzipped file 17% smaller
  and the text form 42% smaller. Waiting on the user: revise the plan to
  share identical copies whether or not they're linked, or drop it.

### L2: definitions table, reduce and expand

- [ ] `crates/ecad-core/src/part_store.rs`: `fingerprint(definition)`,
  `reduce(drawing) -> (definitions, reduced pages)` and
  `expand(definitions, part)`, with the write-time check and the fallback
  to a whole copy.
- [ ] `insert_library_part` and `refresh_copies` set `link.revision`.
  Copies that have none (every drawing saved before this) get their
  definition when the drawing is saved: from the library file if it still
  rebuilds them exactly, else they stay whole.
- [ ] `document.rs`: `DRAWING_VERSION` 3, revision 0, the no-op step in
  `migrate`; `write_drawing` and `write_drawing_text` reduce,
  `read_drawing` expands. A copy whose definition is missing from the
  table is an error naming the part, not an empty part.
- [ ] Tests: every fixture loads, saves and loads equal; a turned,
  mirrored multi-unit copy with moved labels, a no-connect pin and a
  swap reduces to `changed` and expands exactly; a hand-edited copy
  falls back to whole; two copies drawn from different library versions
  get two definitions.
- [ ] `docs/file-formats.md` (version 3, `definitions`, `changed`,
  `link.revision`), a `drawing-v3.json` fixture and its test in
  `tests/format.rs`.

### L3: out-of-date copies

- [ ] When a drawing opens, compare each definition with its library
  file's fingerprint now. The Library activity marks parts whose copies
  are behind; **Update copies** redraws them with `refresh_copies`, which
  now moves each copy's `changed` edits across by pin number and field
  rather than by position.
- [ ] A library file that's gone is noted, not an error: its copies
  still draw from the drawing's own definitions.
- [ ] `docs/using.md` and `docs/library.md`.

### L4: footprints in the drawing (optional)

Decide with the user before starting. The same idea for footprints: a
`footprints` table of the ones the board uses, keyed by fingerprint, so a
drawing opens whole on another machine. That makes a footprint edit in
the library no longer reach every board on its own; it would need L3's
**Update** too. That changes how footprints behave today, so it's a
choice, not a fix.

## Left out

- Changing the in-memory model so copies hold only a reference. Every
  reader of `items` would have to resolve it, for little gain over doing
  it only on save.
- Saving library `.ecadpart` files differently. They hold one definition
  each already.
