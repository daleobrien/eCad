# How the file format grows

The rules for adding to eCad's files as the plans in
[`roadmap.md`](roadmap.md) land, so each stage fits in without a migration of
its own. How the files look today is in [`file-formats.md`](file-formats.md).

## Versions and revisions

- **Additive changes are revisions.** A new field with a default, written
  only when it's set, bumps the kind's revision (in `document.rs`) and gets a
  row in `file-formats.md`. No migration: older files simply lack it.
- **Breaking changes are versions.** Renaming, removing or re-meaning a field
  bumps the kind's version and adds a step to `migrate`. Prefer a revision:
  add the new field, keep reading the old one, and only retire it in a
  version when that's clearly worth it.
- **Older apps keep what they don't know.** The main structures carry the
  fields they don't recognise and write them back (`model::Extra`), so a
  newer file re-saved by an older app loses nothing. New structures that can
  hold fields of their own should carry an `extra` too.

## Where new things go

- **Shared things live in drawing-level tables, keyed by name or id.** Net
  properties (`nets`, by net name) and classes (`net_classes`, by name) do
  this already. The same goes for what's to come:
  - **Buses and interfaces** (S4): `buses`, by name, each with its members'
    net names (or a pattern like `D[0..7]`) and, for an interface, its kind
    (I²C, SPI, USB…) and roles.
  - **Differential pairs** stay on nets (`pair_with`) rather than in a table
    of their own, so a pair is never half-renamed.
  - **Variants** (later): `variants`, by name, each listing the parts it
    leaves out or changes, by part id.
- **Items refer to tables; they don't copy them.** A wire is on a net by its
  labels, not by a stored net name; a part's unit names its group by id. A
  rename then changes one place.
- **Ids for anything referred to from elsewhere.** Parts, placements, tracks,
  vias and zones have ids already; anything new that something else points at
  gets one too, made up when missing so older files still open.
- **Reusable blocks** (S6) get a file kind of their own, `ecad.block`, with
  its own version and revision, like parts and footprints: a block's
  schematic, the board layout that goes with it, and its ports. A drawing
  refers to a block file by library path, as a part copy does, and keeps its
  own copy so it opens without the library.

## Testing

`crates/ecad-core/tests/fixtures` holds a saved file for each version and
revision of each kind; `tests/it/format.rs` opens each, checks what it should
hold, and saves it again. Add a fixture with every version or revision, and
a test that a newer file's unknown fields survive a save when adding a
structure.
