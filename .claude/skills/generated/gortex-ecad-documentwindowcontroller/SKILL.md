---
name: gortex-ecad-documentwindowcontroller
description: "Work in the eCad · DocumentWindowController area — 265 symbols across 8 files (92% cohesion)"
---

# eCad · DocumentWindowController

265 symbols | 8 files | 92% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/AppDelegate.swift`
- `eCad/BoardView.swift`
- `eCad/Document.swift`
- `eCad/DocumentWindowController.swift`
- `eCad/Export.swift`
- `eCad/Model.swift`
- `eCad/SheetView.swift`
- `eCad/ToolbarIcons.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/AppDelegate.swift` | MainMenu, sizeItem, main, result, bar, ... |
| `eCad/BoardView.swift` | togglePlacingVias |
| `eCad/Document.swift` | drawing, isBlank, makeWindowControllers, blank, openDocument, ... |
| `eCad/DocumentWindowController.swift` | inPCB, updateFromLibrary, DocumentWindowController.<init>, zip, f, ... |
| `eCad/Export.swift` | draw, pngData, pdfData |
| `eCad/Model.swift` | standard, text, title, wire, tag, ... |
| `eCad/SheetView.swift` | zoomToFit, zoom |
| `eCad/ToolbarIcons.swift` | symbol, p, ToolbarIcons, attrs, size, ... |

## Entry Points

- `eCad/AppDelegate.swift::MainMenu.make`

## Connected Communities

- **eCad · SheetView** (36 cross-edges)
- **eCad · LibraryViewController** (4 cross-edges)
- **eCad +1 dirs · Netlist** (4 cross-edges)
- **eCad · image** (2 cross-edges)
- **eCad · Document** (2 cross-edges)
- **eCad · show** (1 cross-edges)
- **eCad +1 dirs · Gzip** (1 cross-edges)
- **eCad · KiCadImport** (1 cross-edges)
- **eCad · Board** (1 cross-edges)
- **eCad · q** (1 cross-edges)
- **eCad · PartInspectorViewController** (1 cross-edges)
- **eCad · CheckPanelController** (1 cross-edges)
- **eCad +1 dirs · PinTable** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-61")
explore(operation:"context", task:"understand eCad · DocumentWindowController", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/AppDelegate.swift::MainMenu.make"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
