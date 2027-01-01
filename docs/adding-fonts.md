# The app's fonts (Inter, JetBrains Mono)

The app has its fonts built in, so a drawing and the window look the same on
every machine. A browser has no fonts an app can use, so there it couldn't
draw at all without them.

| Font | Used for | Files |
|---|---|---|
| Inter 4.1 | The window and the drawing | Regular, Medium, SemiBold, Bold |
| JetBrains Mono 2.304 | Pin names and numbers, footprints' names | Regular |

The files are in `crates/ecad-app/assets/fonts`, about 1.9 MB in all, with
their licences. Both are under the SIL Open Font License, which lets an app
bundle them as long as the licence files go with them.

A letter these fonts lack comes from the system's fonts, or the browser's.

## Where they're used

- `crates/ecad-app/src/fonts.rs` has the files and the two family names,
  `fonts::SANS` and `fonts::MONO`. Name a font through these.
- **The window.** GPUI starts every view it draws by itself with the system's
  font. So the sheet, the tooltips and the in-window prompt each set
  `font_family(fonts::SANS)` on their outermost element. **A new kind of
  tooltip or window needs it too**: without it the web version stops with
  "failed to resolve font".
- **The drawing.** `face_font` in `render/primitives.rs`.
- **Turned text** is SVG (`render/text_svg.rs`). GPUI's SVG renderer asks for
  two files by names of its own, and `fonts::for_svg` answers with ours.
- **SVG export** (`ecad-core/src/jobs/svg.rs`) names Inter and JetBrains Mono, then
  Helvetica and Menlo for a machine without them. It doesn't embed them.
- **PDF export** uses the standard PDF fonts, not these.

## Changing them

1. Get the release: [Inter](https://github.com/rsms/inter/releases/latest) or
   [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono/releases/latest).
2. Copy the fixed-weight `.ttf` files (Inter's are in `extras/ttf`), not the
   "Variable" ones, and the licence, over the ones in `assets/fonts`.
3. A new weight also goes in `FILES` in `fonts.rs`. JetBrains Mono stays last.
4. `cargo test -p ecad-app fonts` checks that turned text finds every weight.

## The silkscreen's font

A board's silkscreen text, on screen and in the Gerbers, isn't one of these.
It's NewStroke, a font of pen strokes, from
[`newstroke.bene`](https://github.com/fontobene/fontobene-fonts) (CC0).

NewStroke has only short straight pieces. `ecad-font` (`crates/ecad-font`) fits
smooth arcs to them as it makes `crates/ecad-core/src/data/silk/glyphs.rs`, and
leaves sharp corners sharp. The arcs stay within 2.5% of a capital's height of
the font's own lines, and the spacing is the font's own. To make it again:

```bash
cargo run -p ecad-font -- newstroke.bene crates/ecad-core/src/data/silk/glyphs.rs
```

How round it is comes from the costs at the top of `fit_arcs.rs`. A font
that has arcs of its own keeps them. `--lines` leaves the straight pieces as
they are.
