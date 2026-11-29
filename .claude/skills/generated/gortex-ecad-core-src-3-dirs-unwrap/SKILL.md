---
name: gortex-ecad-core-src-3-dirs-unwrap
description: "Work in the ecad-core/src +3 dirs · unwrap area — 126 symbols across 15 files (77% cohesion)"
---

# ecad-core/src +3 dirs · unwrap

126 symbols | 15 files | 77% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/library_location.rs`
- `crates/ecad-app/src/main.rs`
- `crates/ecad-app/src/paths.rs`
- `crates/ecad-app/src/recent.rs`
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/history.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/document.rs`
- `crates/ecad-core/src/fsutil.rs`
- `crates/ecad-core/src/gzip.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/tests/schematic.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/library_location.rs` | from, copying_never_overwrites_an_existing_library, copying_the_starter_library_copies_every_file, copy_dir, to, ... |
| `crates/ecad-app/src/main.rs` | cx, load_window_bounds |
| `crates/ecad-app/src/paths.rs` | state_dir |
| `crates/ecad-app/src/recent.rs` | add, list, store, file, clear, ... |
| `crates/ecad-app/src/sheet_view/files.rs` | cx, autosave, import_kicad_footprint, import_kicad_symbols, cx, ... |
| `crates/ecad-app/src/sheet_view/history.rs` | window, save_window_state |
| `crates/ecad-app/src/sheet_view/mod.rs` | ensure_library |
| `crates/ecad-app/src/sheet_view/state.rs` | capture_view, sync_view_state, current_page_view |
| `crates/ecad-core/src/board.rs` | copper_layer_keeps_its_file_value |
| `crates/ecad-core/src/board_copper.rs` | drawing, new, parent, join, a, ... |
| `crates/ecad-core/src/document.rs` | a_drawing_without_a_view_omits_it, path, the_wrong_format_is_refused, envelope, footprint, ... |
| `crates/ecad-core/src/fsutil.rs` | temporary_names_are_hidden_unique_and_beside_the_target, resolve_link, replaces_an_existing_file_and_leaves_no_temporary_file, path, name, ... |
| `crates/ecad-core/src/gzip.rs` | round_trip, decompress, compress, unwrap, data, ... |
| `crates/ecad-core/src/line_style.rs` | styles_serialise_in_snake_case |
| `crates/ecad-core/tests/schematic.rs` | gzip_round_trip |

## Entry Points

- `crates/ecad-core/src/document.rs::upgrade_library_resaves_and_upgrades`
- `crates/ecad-app/src/library_location.rs::copying_the_starter_library_copies_every_file`
- `crates/ecad-core/src/document.rs::drawing_round_trips_through_the_envelope`
- `crates/ecad-core/src/document.rs::the_saved_view_round_trips`
- `crates/ecad-app/src/library_location.rs::copying_never_overwrites_an_existing_library`

## Connected Communities

- **src/sheet_view +6 dirs** (10 cross-edges)
- **ecad-core/src +2 dirs · pt** (6 cross-edges)
- **src/sheet_view +5 dirs** (6 cross-edges)
- **ecad-core/src · manufacturing** (4 cross-edges)
- **src/model +4 dirs** (3 cross-edges)
- **ecad-core/src +6 dirs · new** (3 cross-edges)
- **ecad-core/src · run** (2 cross-edges)
- **src/sheet_view +3 dirs · child** (2 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (2 cross-edges)
- **ecad-app/src · push** (2 cross-edges)
- **ecad-app/src · file_name** (1 cross-edges)
- **ecad-app/src · Platform** (1 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)
- **src/sheet_view +4 dirs** (1 cross-edges)
- **ecad-core/src · snake_case_keys** (1 cross-edges)
- **src/sheet_view · collect_parts** (1 cross-edges)
- **ecad-core/src · new · netlist** (1 cross-edges)
- **ecad-core/src · re_save** (1 cross-edges)
- **ecad-app/src · dir_for** (1 cross-edges)
- **src/sheet_view · fit_zoom** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-43")
explore(operation:"context", task:"understand ecad-core/src +3 dirs · unwrap", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/document.rs::upgrade_library_resaves_and_upgrades"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
