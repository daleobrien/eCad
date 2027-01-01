---
name: ecad-saved-field
description: Change what eCad saves in a file (drawing, part or footprint) - a new field, a new kind, a rename - with the revision or version bump, fixture, test and docs it needs. Use before adding or changing any serde field on a saved struct in ecad-core (model/, board.rs, footprint.rs and the like), and when deciding whether a feature needs saving at all.
---

# Change what a file saves

## First: does it need saving?

Avoid it when you can. A value worked out from what's already saved needs no
file change: twins are found from the board's pads, swappable pins from the
sets, linked review rows from notes sharing their words. Save something only
when it's the user's choice or can't be recovered.

## Additive change: a new field with a default (a **revision**)

A field that has a default and is left out of the file while it has it
(`#[serde(default, skip_serializing_if = "…")]`) is a new revision:

1. **Bump** the kind's revision in `crates/ecad-core/src/jobs/document.rs`:
   `DRAWING_REVISION`, `PART_REVISION` or `FOOTPRINT_REVISION`.
2. **Fixture**: copy the newest fixture in `crates/ecad-core/tests/fixtures`
   (e.g. `drawing-v2-r20.json` → `drawing-v2-r21.json`), set its `revision`,
   and use the new field in it.
3. **Test** in `crates/ecad-core/tests/it/format.rs`: `round_trips("…-r21.json")`,
   assert the field reads back, and that the previous fixture has the default
   (see the keep-outs test for revision 20). Tests that read "the newest
   fixture" (the text form's) may need the new name.
4. **Docs**: a row in the Revisions table of `docs/file-formats.md` (kind,
   revision, what was added, and what an older app does with it), and the
   field in that kind's section.
5. A part field saved inside a drawing (`info.…`) usually bumps both the
   drawing's and the part's revision.

Older apps keep fields they don't know and write them back, so nothing is lost
by opening a newer file in an older eCad.

## Breaking change: rename, remove, change meaning (a **version**)

Bump the kind's version in `document.rs`, add the step to `migrate`, add a
fixture of the old version, and test that it upgrades. An older app refuses a
newer version. Ask the user before doing this.

## Then

Finish as usual (skill `ecad-finish-step`); the progress-log entry names the
revision.
