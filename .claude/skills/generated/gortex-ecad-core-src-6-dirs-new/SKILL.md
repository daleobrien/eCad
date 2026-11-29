---
name: gortex-ecad-core-src-6-dirs-new
description: "Work in the ecad-core/src +6 dirs · new area — 305 symbols across 28 files (71% cohesion)"
---

# ecad-core/src +6 dirs · new

305 symbols | 28 files | 71% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/board.rs`
- `crates/ecad-app/src/render/icons_net.rs`
- `crates/ecad-app/src/render/mod.rs`
- `crates/ecad-app/src/render/primitives.rs`
- `crates/ecad-app/src/render/title.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/design_check.rs`
- `crates/ecad-core/src/geometry.rs`
- `crates/ecad-core/src/gerber/font.rs`
- `crates/ecad-core/src/gerber/manufacturing.rs`
- `crates/ecad-core/src/gerber/mod.rs`
- `crates/ecad-core/src/gerber/writer.rs`
- `crates/ecad-core/src/kicad/mod.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/pintable.rs`
- `crates/ecad-core/src/primitive/edit.rs`
- `crates/ecad-core/src/primitive/extent.rs`
- `crates/ecad-core/src/primitive/labels.rs`
- `crates/ecad-core/src/primitive/part.rs`
- `crates/ecad-core/src/primitive/transform.rs`
- `crates/ecad-core/src/shape_edit.rs`
- `crates/ecad-core/src/svg.rs`
- `crates/ecad-core/src/text_layout.rs`
- `crates/ecad-core/src/wiretidy.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/board.rs` | board, from_below, board_to_sheet, p |
| `crates/ecad-app/src/render/icons_net.rs` | color, angle, style, paint_net_style_icon, bounds, ... |
| `crates/ecad-app/src/render/mod.rs` | model_at, screen |
| `crates/ecad-app/src/render/primitives.rs` | sheet, color, r, r, window, ... |
| `crates/ecad-app/src/render/title.rs` | window, view, context, title_origin, cx, ... |
| `crates/ecad-app/src/sheet_view/library.rs` | a_drop_lands_on_the_grid_point_nearest_the_pointer, sheet, landing_point, pointer |
| `crates/ecad-app/src/sheet_view/mod.rs` | rect_intersects, a, append_route, b, to, ... |
| `crates/ecad-core/src/board.rs` | placement_world_turns_and_mirrors, rectangle, steps, ry, world, ... |
| `crates/ecad-core/src/board_copper.rs` | board, round_pad_contains_and_distance, polygon_contains, p, references, ... |
| `crates/ecad-core/src/design_check.rs` | pt, x, y |
| `crates/ecad-core/src/geometry.rs` | other, snapping_to_the_grid, readable, y, s, ... |
| `crates/ecad-core/src/gerber/font.rs` | glyph, size, center, c, ref_polylines, ... |
| `crates/ecad-core/src/gerber/manufacturing.rs` | sample_arc, p2, p3, steps, a, ... |
| `crates/ecad-core/src/gerber/mod.rs` | sample_drawing, reference_strokes_are_lines |
| `crates/ecad-core/src/gerber/writer.rs` | rounded_rectangle, height, width, rotation, radius, ... |
| `crates/ecad-core/src/kicad/mod.rs` | round, p |
| `crates/ecad-core/src/line_style.rs` | points, steps, bezier_points |
| `crates/ecad-core/src/model/part.rs` | transform, q |
| `crates/ecad-core/src/pintable.rs` | footprint, name, PinRow, layout, name, ... |
| `crates/ecad-core/src/primitive/edit.rs` | simplify_wire, pin_end, simplify_drops_collinear_corners, text_anchor, move_rectangle_corner, ... |
| `crates/ecad-core/src/primitive/extent.rs` | text_and_net_labels_are_hit_anywhere_on_their_words |
| `crates/ecad-core/src/primitive/labels.rs` | pin_segments |
| `crates/ecad-core/src/primitive/part.rs` | net_label_point, a_net_label_turns_about_where_it_joins_the_wire |
| `crates/ecad-core/src/primitive/transform.rs` | about, move_by, rotating_a_pin_turns_its_direction, d, rotate, ... |
| `crates/ecad-core/src/shape_edit.rs` | set_rect, r, item |
| `crates/ecad-core/src/svg.rs` | steps, a, sample_arc |
| `crates/ecad-core/src/text_layout.rs` | origin, width, width, angle, origin, ... |
| `crates/ecad-core/src/wiretidy.rs` | b, keep_start, collinear_union, keep_end, i, ... |

## Entry Points

- `crates/ecad-core/src/text_layout.rs::pin_labels_follow_the_pin_and_stay_readable`
- `crates/ecad-core/src/text_layout.rs::straight_text_is_centred_and_never_upside_down`
- `crates/ecad-core/src/text_layout.rs::plain_net_label_sits_above_the_wire`

## Connected Communities

- **ecad-core/src +6 dirs · len** (29 cross-edges)
- **ecad-core/src +2 dirs · Rect** (11 cross-edges)
- **ecad-core/src +2 dirs · distance** (9 cross-edges)
- **src/primitive +3 dirs** (7 cross-edges)
- **src/sheet_view +5 dirs · clear** (6 cross-edges)
- **ecad-core/src +2 dirs · run** (4 cross-edges)
- **ecad-core/src +4 dirs** (3 cross-edges)
- **src/sheet_view +5 dirs · child** (3 cross-edges)
- **ecad-core/src · new** (3 cross-edges)
- **ecad-core/src · manufacturing** (2 cross-edges)
- **ecad-core/src · CopperLayer** (2 cross-edges)
- **ecad-core/src +3 dirs** (2 cross-edges)
- **src/sheet_view +2 dirs · ToolbarItem** (1 cross-edges)
- **ecad-app/src · TitleField** (1 cross-edges)
- **src/primitive · pin_label_boxes** (1 cross-edges)
- **ecad-app/src · paint_icon** (1 cross-edges)
- **ecad-core · resistor** (1 cross-edges)
- **src/sheet_view +2 dirs · csv** (1 cross-edges)
- **ecad-core/src · NetStyle** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-29")
explore(operation:"context", task:"understand ecad-core/src +6 dirs · new", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/text_layout.rs::pin_labels_follow_the_pin_and_stay_readable"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
