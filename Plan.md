# eCad feature plan

Nov 24, 2026 · @Whale

> This is the original feature plan (from the Swift era). See
> [docs/rust-port-plan.md](docs/rust-port-plan.md) for the Rust port's phases and
> what is done.

## 1. Finish the schematic side

Small jobs that make every schematic more trustworthy.

- **Electrical rules check:** a **Design ▸ Check** command that marks problems on the sheet and lists them in a panel: unconnected pins, nets with only one pin, two outputs driving one net, power pins with nothing supplying them, duplicate references, and parts still showing "R?".
- **No-connect marker:** an ✕ on a pin to say "left open on purpose", so the check doesn't flag it.
- **Title block:** title, revision, date, author and "page n of m" in the sheet corner, filled in from the document and included when printing.
- **PDF and SVG export:** each page as a picture, for READMEs and for sending to people.
- **Find (⌘F):** jump to a part by reference (U1), or highlight a net by name (SDA).
- **Copy and paste between documents:** check it works, and keep net names when parts move to another drawing.

## 2. Make library parts quicker to build

The nRF54L15 showed the slow part: typing out a pin table by hand.

- **Build an IC from a pin table:** paste a datasheet pin table (number, name, type) and pick which side each group of pins goes on; the app draws the box and pins on the grid. The biggest time saver for ICs.
- **Add a row of pins:** add N pins along one side of a box, numbered as you go.
- **Better library sidebar:** a search field, a small preview of the selected part, and a badge on placed parts whose library file has changed since they were placed (ties into Update from Library).
- **Import KiCad symbols:** read `.kicad_sym` files, which opens up KiCad's very large symbol library.
- **Supplier fields:** LCSC or Mouser part numbers as ordinary fields on each part.

## 3. A bridge to boards before the PCB editor exists

- **KiCad netlist export:** lay out boards in KiCad straight away while eCad's own board editor is built.
- **Better bill of materials:** identical parts grouped onto one line with their supplier part numbers, in the CSV format JLCPCB accepts.
- **Readable diffs:** a `.gitattributes` setting that unzips `.ecad` files before comparing, so `git diff` shows changes even though the files are compressed.

## 4. The PCB editor, on the same sheet

Each step can be checked against the one before it.

1. **Footprints:** copper pads (surface-mount and through-hole), a silkscreen outline and a courtyard. A generator script like the symbol one makes 0402 to 1206, SOT-23, SOD-123, QFN48, pin headers, JST and screw terminals. Each part's Footprint field points to its footprint file.
2. **Placement:** a board page or area where each schematic part appears as its footprint, still the same part with the same reference. Thin ratsnest lines from the netlist show what needs connecting.
3. **Board shape and layers:** a board outline and two copper layers, with a layer switcher.
4. **Routing:** tracks with widths and 45° corners, vias, and snapping to pads, reusing ideas from the wire tool.
5. **Design rules check:** spacing between copper, connections not yet routed, and parts too close to the board edge.
6. **Ground fill:** a filled ground area that keeps clear of other nets by the set spacing.
7. **Manufacturing files:** Gerber and drill files, a pick-and-place file for assembly, and a bill of materials ready for JLCPCB.

## 5. Housekeeping

- **Unit tests:** how nets are worked out, how wires are tidied and merged, how library links move, rotate and flip copies, numbering of new parts, and loading older file versions.
- **Automatic builds:** a GitHub Actions job running `make build`. Free for a public repo; for a private one, macOS minutes count ten times against the free allowance.
- **Finder previews:** a Quick Look and thumbnail extension so `.ecad` files show their schematic in Finder.

## Where to start

Start with three items that make the app usable end to end for a real nRF54L15 board:

1. Electrical rules check, plus the no-connect marker
2. Title block, plus PDF export
3. KiCad netlist export

After that, building ICs from a pin table and footprints, which begin the PCB work.
