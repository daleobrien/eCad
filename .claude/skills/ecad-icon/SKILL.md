---
name: ecad-icon
description: Add a new icon to the eCad app (toolbar, segmented choices, icon buttons in cards) - drawn in code on a 24x24 grid, wired in three places. Use when a change needs an icon that doesn't exist yet, or to change how an icon looks.
---

# Add an icon

Icons are drawn in code, not loaded from files: strokes and fills on a
**24 × 24 grid with y pointing up** (0,0 is the bottom left; a tick is
`(5, 12.5) → (10, 7) → (19, 18)`).

## Check first

Look at the `Icon` enum in `crates/ecad-app/src/render/icons.rs`; reuse an
existing icon when one fits (e.g. `Icon::Check` for "done/reviewed").

## Wire a new one (three places in `icons.rs`, one in `icons_actions.rs`)

1. **The variant**, in `pub enum Icon`, with a one-line doc comment saying what
   it shows: `/// Two arrows, one each way: make a pin swap.` `SwapPins,`
2. **Its label**, in the match that names icons (the tooltip/accessible name):
   `Icon::SwapPins => "Swap",`
3. **Its drawing route**: add it to the `| Icon::… =>` arm that calls
   `super::icons_actions::action_shape(icon, &mut stroke_pb, &mut fill_pb, &sp)`.
4. **Its shape**, as an arm in `action_shape` in `render/icons_actions.rs`:

```rust
Icon::SwapPins => {
    // An arrow to the right above one to the left.
    icon_line(stroke, sp, (4.0, 16.0), (20.0, 16.0));
    icon_poly(stroke, sp, &[(16.0, 20.0), (20.0, 16.0), (16.0, 12.0)], false);
    icon_line(stroke, sp, (20.0, 8.0), (4.0, 8.0));
    icon_poly(stroke, sp, &[(8.0, 12.0), (4.0, 8.0), (8.0, 4.0)], false);
}
```

Helpers there: `icon_line(stroke, sp, a, b)`, `icon_poly(stroke, sp, &pts,
closed)`, `icon_dot(fill, sp.pt(x, y), r * sp_scale(sp))` for filled dots,
`dashed(stroke, sp, a, b, dash)`. Keep a 3-unit margin; strokes are drawn at
the icon's line width, so keep details 2+ units apart.

## Use it

- In a card: `icon_button(id, Icon::X, on, "Tooltip", cx, |this, cx| …)` from
  `sheet_view/cards.rs` (a 24 × 22 square button, tooltip required).
- In a segmented row: `Choice::shown(choice_icon(Icon::X), value).tip("Name: what it does")`
  from `sheet_view/segmented.rs`.
- Anywhere else: `small_icon(Icon::X, size, color)`.

## Check

`cargo build -p ecad-app`, then look at it (skill `ecad-run`): small icons
that read well on the grid can blur at 16 px.
