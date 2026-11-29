---
name: gortex-ecad-app-src-key
description: "Work in the ecad-app/src · key area — 48 symbols across 4 files (75% cohesion)"
---

# ecad-app/src · key

48 symbols | 4 files | 75% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/caret.rs`
- `crates/ecad-app/src/sheet_view/dialogs.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/text_edit.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/caret.rs` | pointer, window, click_in_place_editor, cx |
| `crates/ecad-app/src/sheet_view/dialogs.rs` | window, cx, open_pin_dialog |
| `crates/ecad-app/src/sheet_view/edit.rs` | part, p, cx, start_edit_at, item |
| `crates/ecad-app/src/text_edit.rs` | secondary, caret, next_boundary, i, new, ... |

## Connected Communities

- **src/sheet_view +6 dirs** (8 cross-edges)
- **src/sheet_view +5 dirs** (5 cross-edges)
- **src/sheet_view +3 dirs · child** (4 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)
- **ecad-core/src +6 dirs · new** (1 cross-edges)
- **src/primitive · pin_label_boxes** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-24")
explore(operation:"context", task:"understand ecad-app/src · key", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
