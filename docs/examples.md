# Examples

File ▸ Examples… shows finished boards. They're kept in a repo of their own,
[ecad-examples](https://github.com/daleobrien/ecad-examples), so that one can be
added without a new eCad.

## The repo

- `index.json` is the list the app reads, written by `ecad-examples build`.
- `order.txt` has the examples' folders, in the order they're listed.
- Each folder has the drawing (`<id>.ecad`), its picture (`<id>.svg`, made by
  `build`), what's said of it (`example.json`) and a `README.md`.

Its `README.md` says how to add one. Its CI runs `ecad-examples check` with
eCad's `main`: every board passes Check with nothing left to route, makes its
manufacturing files, has no swapped pins left marked, and has the picture and
list `build` would write. A picture's numbers may differ in
their last digit, as computers round a halfway point differently.

## The list

`ecad_core::examples` reads it. An entry that's wrong is skipped, and so is a
path that leads out of the repo. An example whose drawing was saved by a newer
eCad is listed but can't be opened. A list of a newer `version` is refused, and
the app shows those built in: raise it only if old apps couldn't read the list.

## The app

- `ecad-app/src/examples.rs` gets the files from `raw.githubusercontent.com`,
  which lets any web page read them: with `curl` on a desktop, and `fetch` in a
  browser. GitHub keeps a copy for about five minutes.
- `Samples/` has copies of the ones built in. After changing one in the repo,
  copy its `.ecad` and `.svg`, and its entry in `index.json`; a test in `ecad-examples`
  fails if a picture isn't its drawing's. The built-in list must name only what's
  built in (a test in `examples.rs`).
- To try a list that isn't pushed, on a desktop:

  ```bash
  ECAD_EXAMPLES=/full/path/to/ecad-examples cargo run -p ecad-app
  ```

  It can be a web address too. For the web version it's read when eCad is built,
  and must be an address that allows other sites to read it.

## Recipes

All but XIAO Weather are drawn from text, a file each in
`ecad-examples/recipes/`: the board's size, then its parts in groups, each with
its nets.

```
group Charger
note 0.6 A: use a cell of 600 mAh or more.
U1 ICs/Battery Chargers/TP4056.SOIC-8-EP : VCC=VBUS GND=GND PROG=PROG
R3 r0603 = 2kΩ near U1.PROG : PROG GND
J2 Connectors/JST PH/JST PH 2P @ 30 T : BAT GND
```

What can be said, and the short names for common parts, are at the top of
`src/recipe.rs`. A part with no `@` is placed by what it connects to.

```bash
cargo run --release -p ecad-examples -- place ../ecad-examples lipo-power
cargo run --release -p ecad-examples -- draw ../ecad-examples lipo-power
```

What Check says of a footprint that's as its maker draws it is accepted for every
recipe, in `AS_DRAWN` in `src/draw.rs`, with the reason.

Where the routers can't find a way, `via NET x y` and `track NET top x y x y`
lay some copper first, and they work round it.

A board too big for one sheet has `sheet Name` before the groups that go on
the next. A mains board says which nets are mains, and how far everything else
keeps from them:

```
ground 45 0 45 50
apart 8 L LF LOAD N
```

Check knows nothing of this, only the much smaller gap that stops a spark. So
`draw`, `build` and `check` measure it themselves (`src/barrier.rs`) and fail if
any copper on either layer is nearer. It says nothing of the parts that go
across, which must be made for it, and is no substitute for someone who knows
mains design looking at the board.

`place` shows where the parts go, in a second or two. `draw` routes it as well,
over what's there, trying other placements until Check has nothing to say; it
prints what's wrong with each, and what's still wrong if none will do. With no name after the folder it
does them all, which takes several minutes. Then run `build`.

A new example can as well be drawn by hand in eCad.
