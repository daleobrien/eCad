---
name: gortex-ecad-libraryviewcontroller
description: "Work in the eCad · LibraryViewController area — 87 symbols across 3 files (82% cohesion)"
---

# eCad · LibraryViewController

87 symbols | 3 files | 82% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/AppDelegate.swift`
- `eCad/DocumentWindowController.swift`
- `eCad/LibraryViewController.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/AppDelegate.swift` | importKiCadSymbols |
| `eCad/DocumentWindowController.swift` | offerToUpdateOtherCopies, saveSelectionAsLibraryPart |
| `eCad/LibraryViewController.swift` | choose, outlineViewSelectionDidChange, file, text, partType, ... |

## Entry Points

- `eCad/LibraryViewController.swift::LibraryViewController.loadView`

## Connected Communities

- **eCad · SheetView** (11 cross-edges)
- **eCad · KiCadImport** (2 cross-edges)
- **eCad +1 dirs · Gzip** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-72")
explore(operation:"context", task:"understand eCad · LibraryViewController", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/LibraryViewController.swift::LibraryViewController.loadView"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
