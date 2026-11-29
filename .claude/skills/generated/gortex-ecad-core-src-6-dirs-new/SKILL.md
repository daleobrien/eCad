---
name: gortex-ecad-core-src-6-dirs-new
description: "Work in the ecad-core/src +6 dirs · new area — 271 symbols across 28 files (68% cohesion)"
---

# ecad-core/src +6 dirs · new

271 symbols | 28 files | 68% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/board.rs`
- `crates/ecad-app/src/render/icons_net.rs`
- `crates/ecad-app/src/render/mod.rs`
- `crates/ecad-app/src/render/primitives.rs`
- `crates/ecad-app/src/render/title.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/input.rs`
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
- `crates/ecad-core/src/model/part.rs`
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
| `crates/ecad-app/src/render/board.rs` | from_below, board, board_to_sheet, p |
| `crates/ecad-app/src/render/icons_net.rs` | style, bounds, color, paint_net_style_icon, cx, ... |
| `crates/ecad-app/src/render/mod.rs` | model_at, screen |
| `crates/ecad-app/src/render/primitives.rs` | color, view, draw_border, window, v, ... |
| `crates/ecad-app/src/render/title.rs` | context, cx, sheet, view, draw_title_block, ... |
| `crates/ecad-app/src/sheet_view/edit.rs` | rotate_selection, angle, copy, flip_selection, cx, ... |
| `crates/ecad-app/src/sheet_view/input.rs` | on_key, cx, ev, _window |
| `crates/ecad-app/src/sheet_view/library.rs` | landing_point, pointer, sheet, a_drop_lands_on_the_grid_point_nearest_the_pointer |
| `crates/ecad-app/src/sheet_view/mod.rs` | selection, points, only_net_labels, to, selection_center, ... |
| `crates/ecad-core/src/board.rs` | size, seen_from_below_the_board_mirrors_about_its_middle, placement_world_turns_and_mirrors, p, seen_from_below, ... |
| `crates/ecad-core/src/board_copper.rs` | layer_bit, polygon_and_segment_helpers, poly, references, pad_site, ... |
| `crates/ecad-core/src/design_check.rs` | x, pt, y |
| `crates/ecad-core/src/geometry.rs` | y, x, p, Output, about, ... |
| `crates/ecad-core/src/gerber/font.rs` | glyph, text, mirrored, c, ref_polylines, ... |
| `crates/ecad-core/src/gerber/manufacturing.rs` | p2, steps, steps, p1, a, ... |
| `crates/ecad-core/src/gerber/mod.rs` | sample_drawing, reference_strokes_are_lines |
| `crates/ecad-core/src/gerber/writer.rs` | width, center, radius, rounded_rectangle, height, ... |
| `crates/ecad-core/src/kicad/mod.rs` | round, p |
| `crates/ecad-core/src/model/part.rs` | transform, q |
| `crates/ecad-core/src/primitive/edit.rs` | control_points, pin_end, text_anchor |
| `crates/ecad-core/src/primitive/extent.rs` | text_and_net_labels_are_hit_anywhere_on_their_words |
| `crates/ecad-core/src/primitive/labels.rs` | pin_segments |
| `crates/ecad-core/src/primitive/part.rs` | a_net_label_turns_about_where_it_joins_the_wire, net_label_point |
| `crates/ecad-core/src/primitive/transform.rs` | rotate, about, mirror, about_x, about, ... |
| `crates/ecad-core/src/shape_edit.rs` | set_rect, r, item |
| `crates/ecad-core/src/svg.rs` | sample_arc, steps, a |
| `crates/ecad-core/src/text_layout.rs` | rotation, net_label_piece, text, number, angle, ... |
| `crates/ecad-core/src/wiretidy.rs` | join_ends, a, wires_end_to_end_merge, b, wire, ... |

## Entry Points

- `crates/ecad-core/src/text_layout.rs::pin_labels_follow_the_pin_and_stay_readable`
- `crates/ecad-core/src/text_layout.rs::straight_text_is_centred_and_never_upside_down`
- `crates/ecad-core/src/text_layout.rs::plain_net_label_sits_above_the_wire`
- `crates/ecad-core/src/primitive/part.rs::a_net_label_turns_about_where_it_joins_the_wire`
- `crates/ecad-core/src/board_copper.rs::round_pad_contains_and_distance`

## Connected Communities

- **src/sheet_view +6 dirs** (22 cross-edges)
- **src/sheet_view +5 dirs** (22 cross-edges)
- **ecad-core/src +2 dirs · Rect** (9 cross-edges)
- **ecad-core/src +2 dirs · distance** (8 cross-edges)
- **src/sheet_view +2 dirs** (6 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (5 cross-edges)
- **src/sheet_view +4 dirs** (5 cross-edges)
- **ecad-core/src · new · mod** (3 cross-edges)
- **ecad-core/src +2 dirs · pt** (2 cross-edges)
- **ecad-core/src · manufacturing** (2 cross-edges)
- **ecad-core/src · CopperLayer** (2 cross-edges)
- **src/model +4 dirs** (2 cross-edges)
- **ecad-core/src · run** (2 cross-edges)
- **ecad-core/src · pt · geometry** (2 cross-edges)
- **ecad-app/src · paint_icon** (1 cross-edges)
- **ecad-app/src · TitleField** (1 cross-edges)
- **src/sheet_view +3 dirs · child** (1 cross-edges)
- **src/sheet_view · fit_zoom** (1 cross-edges)
- **src/render · draw_text_left** (1 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (1 cross-edges)
- **src/primitive · pin_label_boxes** (1 cross-edges)
- **src/sheet_view · DialogField** (1 cross-edges)
- **ecad-app/src · key** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-38")
explore(operation:"context", task:"understand ecad-core/src +6 dirs · new", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/text_layout.rs::pin_labels_follow_the_pin_and_stay_readable"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
