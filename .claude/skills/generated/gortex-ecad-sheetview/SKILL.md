---
name: gortex-ecad-sheetview
description: "Work in the eCad · SheetView area — 501 symbols across 15 files (86% cohesion)"
---

# eCad · SheetView

501 symbols | 15 files | 86% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/BoardInspector.swift`
- `eCad/BoardRouting.swift`
- `eCad/BoardView.swift`
- `eCad/Document.swift`
- `eCad/DocumentWindowController.swift`
- `eCad/Export.swift`
- `eCad/Footprint.swift`
- `eCad/Geometry.swift`
- `eCad/KiCadNetlist.swift`
- `eCad/LibraryViewController.swift`
- `eCad/Model.swift`
- `eCad/PartInspectorViewController.swift`
- `eCad/Primitive+Geometry.swift`
- `eCad/SheetView.swift`
- `eCad/WireTidy.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/BoardInspector.swift` | makeUpChanged, layerChanged, footprintChanged |
| `eCad/BoardRouting.swift` | BoardCopper.<init>, find, contains, join, stack |
| `eCad/BoardView.swift` | isPlacingVias, cross, content, onPad, routeLayer, ... |
| `eCad/Document.swift` | definition, printOperation, csv, updateLinkedParts, number |
| `eCad/DocumentWindowController.swift` | renamePage |
| `eCad/Export.swift` | printingView |
| `eCad/Footprint.swift` | boardParts, world, updateBoard |
| `eCad/Geometry.swift` | unionOrSelf, snapped |
| `eCad/KiCadNetlist.swift` | kicadFootprint |
| `eCad/LibraryViewController.swift` | url, parts, relativePath, loadDefinition |
| `eCad/Model.swift` | board, link, Page, name, items, ... |
| `eCad/PartInspectorViewController.swift` | extraFieldEdited |
| `eCad/Primitive+Geometry.swift` | move, at, syncLabels, snapsControlPoint, moveControlPoint, ... |
| `eCad/SheetView.swift` | halo, loadDropDefinition, original, hitTest, control, ... |
| `eCad/WireTidy.swift` | draggingSegment, tidyWires, isWire, segmentOffset |

## Entry Points

- `eCad/BoardRouting.swift::BoardCopper.<init>`
- `eCad/BoardView.swift::BoardView.mouseDown`
- `eCad/SheetView.swift::SheetView.mouseUp`

## Connected Communities

- **eCad +1 dirs · Netlist** (12 cross-edges)
- **eCad · image** (11 cross-edges)
- **eCad · LibraryLink** (5 cross-edges)
- **eCad · Document** (2 cross-edges)
- **eCad · BoardInspectorView** (2 cross-edges)
- **eCad +1 dirs · Gzip** (2 cross-edges)
- **eCad · BoardCopper** (2 cross-edges)
- **eCad · KiCadImport** (2 cross-edges)
- **eCad · PartInspectorViewController** (1 cross-edges)
- **eCad +1 dirs · PartInfo** (1 cross-edges)
- **eCad · DocumentWindowController** (1 cross-edges)
- **eCad · LibraryViewController** (1 cross-edges)
- **eCad · distance** (1 cross-edges)
- **eCad · q** (1 cross-edges)
- **eCad +1 dirs · PinTable** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-65")
explore(operation:"context", task:"understand eCad · SheetView", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/BoardRouting.swift::BoardCopper.<init>"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
