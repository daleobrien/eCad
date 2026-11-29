---
name: gortex-1-dirs-draw
description: "Work in the . +1 dirs · draw area — 48 symbols across 4 files (89% cohesion)"
---

# . +1 dirs · draw

48 symbols | 4 files | 89% cohesion

## When to Use

Use this skill when working on files in:
- ``
- `docs/cover.py`
- `external-call::dep:PIL.Image`
- `external-call::dep:PIL.ImageFont`

## Key Files

| File | Symbols |
|------|---------|
| `` | math, atan2, cos, degrees, sin, ... |
| `docs/cover.py` | m, a, extra, font, P, ... |
| `external-call::dep:PIL.Image` | PIL.Image |
| `external-call::dep:PIL.ImageFont` | PIL.ImageFont |

## Connected Communities

- **. +1 dirs · main** (5 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-70")
explore(operation:"context", task:"understand . +1 dirs · draw", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
