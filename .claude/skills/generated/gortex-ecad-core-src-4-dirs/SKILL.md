---
name: gortex-ecad-core-src-4-dirs
description: "Work in the ecad-core/src +4 dirs area — 157 symbols across 14 files (78% cohesion)"
---

# ecad-core/src +4 dirs

157 symbols | 14 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/library_location.rs`
- `crates/ecad-app/src/main.rs`
- `crates/ecad-app/src/paths.rs`
- `crates/ecad-app/src/recent.rs`
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/history.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/document.rs`
- `crates/ecad-core/src/fsutil.rs`
- `crates/ecad-core/src/gzip.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/tests/schematic.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/library_location.rs` | name, to, copying_never_overwrites_an_existing_library, to, copy_tree, ... |
| `crates/ecad-app/src/main.rs` | cx, load_window_bounds, load_initial |
| `crates/ecad-app/src/paths.rs` | state_dir |
| `crates/ecad-app/src/recent.rs` | files, repeated_file_names_gain_their_folder, clear, file, add, ... |
| `crates/ecad-app/src/sheet_view/files.rs` | autosave, cx, cx, upgrade_library_files, maybe_schedule_autosave, ... |
| `crates/ecad-app/src/sheet_view/history.rs` | save_window_state, window |
| `crates/ecad-core/src/board.rs` | copper_layer_keeps_its_file_value |
| `crates/ecad-core/src/board_copper.rs` | b, join, new, footprints, drawing, ... |
| `crates/ecad-core/src/document.rs` | the_saved_view_round_trips, drawing, footprint, value, current, ... |
| `crates/ecad-core/src/fsutil.rs` | a_failed_write_reports_an_error_and_cleans_up, write_atomic, temporary_names_are_hidden_unique_and_beside_the_target, keeps_permissions, write_then_rename, ... |
| `crates/ecad-core/src/gzip.rs` | unwrap, data, data, compress, decompress, ... |
| `crates/ecad-core/src/line_style.rs` | styles_serialise_in_snake_case |
| `crates/ecad-core/src/model/drawing.rs` | title_block, sheet_size, Drawing, pages, new_drawing, ... |
| `crates/ecad-core/tests/schematic.rs` | older_drawings_still_open, drawing_round_trips_through_json, gzip_round_trip |

## Entry Points

- `crates/ecad-core/src/document.rs::upgrade_library_resaves_and_upgrades`
- `crates/ecad-app/src/library_location.rs::copying_the_starter_library_copies_every_file`
- `crates/ecad-core/src/document.rs::drawing_round_trips_through_the_envelope`
- `crates/ecad-core/src/document.rs::the_saved_view_round_trips`

## Connected Communities

- **ecad-core/src +6 dirs · len** (9 cross-edges)
- **src/sheet_view +5 dirs · clear** (8 cross-edges)
- **ecad-core/src +3 dirs** (6 cross-edges)
- **ecad-core/src · manufacturing** (4 cross-edges)
- **ecad-core/src +2 dirs · run** (4 cross-edges)
- **src/sheet_view +2 dirs · csv** (3 cross-edges)
- **ecad-core/src +6 dirs · new** (3 cross-edges)
- **ecad-core · resistor** (2 cross-edges)
- **ecad-app/src · push** (2 cross-edges)
- **src/sheet_view +5 dirs · child** (2 cross-edges)
- **src/primitive +3 dirs** (1 cross-edges)
- **ecad-core/src · CopperLayer** (1 cross-edges)
- **ecad-core/src · Footprint** (1 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)
- **ecad-app/src · Platform** (1 cross-edges)
- **ecad-app/src · dir_for** (1 cross-edges)
- **ecad-core/src · snake_case_keys** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-34")
explore(operation:"context", task:"understand ecad-core/src +4 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/document.rs::upgrade_library_resaves_and_upgrades"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
