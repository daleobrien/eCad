# The parts library

The **Library** sidebar (toggle it from the toolbar) lists the `.ecadpart` files
under the library folder, by their path inside it. Click one to place a **linked,
automatically numbered copy** at the centre of the view — the first `U` is `U1`,
the next `U2`, and so on. A placed copy remembers the library file, its offset,
rotation and flip, so it can be redrawn from the library.

The library folder is found at launch, taking the first of:

1. the folder named by the `ECAD_LIBRARY` environment variable;
2. the folder picked with the pencil at the foot of the library sidebar, or
   **File ▸ Library Folder…** (remembered in `library.txt` in eCad's state
   folder);
3. the repo's `Library/`, when eCad runs from a source checkout (`make run`, or
   the `eCad.app` that `make app` makes);
4. your own library in eCad's data folder:
   `~/Library/Application Support/eCad/Library` on macOS, or
   `~/.local/share/ecad/Library` on Linux (`$XDG_DATA_HOME/ecad/Library` if
   set). The first time it is needed it is filled with a copy of the starter
   library that ships inside the app, so imports have a writable home. A newer
   eCad brings it up to date (below).

It is scanned when the sidebar is first shown, again after a part or
footprint is saved, and whenever another folder is picked.

## The starter library

`Library/` holds a starter set of parts, one `.ecadpart` per part, every pin end
on the 10 mm grid:

| Folder | Parts |
| ------ | ----- |
| Resistors | Any value in 0402, 0603, 0805, 1206 or on legs; a trimmer and a potentiometer |
| Capacitors | Ceramics of any value in 0402 to 1206 or on legs (5 and 2.5 mm); 10µF, 100µF and 470µF electrolytics |
| Inductors, Ferrite Beads, Fuses | 2.2µH to 10µH; 10µH 3.2 A, 22µH 1.5 A and 33µH 3 A for power, 600Ω @ 100 MHz, 500mA and 2A, 5 A on leads for mains |
| Crystals | 32 MHz (2016), 32.768 kHz (2012), 12 and 16 MHz on legs |
| Diodes | 1N4148, 1N4007, 1N5819, SS14 and SS34; 1N4148W, B5819W Schottky, BZT52C3V3 Zener |
| Diodes/LED | red, green, yellow, blue and white in 0603, 3 mm and 5 mm; RGB 5 mm; WS2812B |
| Transistors, FET | 2N3904, 2N3906, BC547, BC557, SS8050, BC817, BC846AB, BC807AB, BC856; 2N7002, BSS138, AO3400A, AO3401A, IRLZ44N, M15N60 |
| Switches | push buttons, key switch (MX, in a hot-swap socket), thumbstick, toggle SPST, slide SPDT, rotary encoder, 5 V relay, 5 V 16 A relay for mains |
| Connectors | 2.54 mm headers, 1x01 to 1x20, 2x02 to 2x10 and 2x20, sockets for them, Cortex SWD 2x05, JST PH, JST XH 2 to 6 pins, JST SH 2 and 3 pins, and 4 for Qwiic and STEMMA QT, screw terminals, one for mains, barrel jack, 3.5 mm audio, microSD, RJ45 |
| Connectors/USB | USB-C with USB 2.0, USB-C for power only, micro-USB |
| ICs/Timers, Op Amps, Comparators | NE555, LM358, MCP6002, TL072H, NE5532, LM393 |
| ICs/Logic, IO Expanders, Memory | 74HC595, 74HC165, 74AHCT125, 74HC4051, TXS0108E, PCF8574, MCP23017, 24LC256 |
| ICs/Microcontrollers, Clocks, Drivers | ATmega328P, ATtiny85, DS3231, ULN2003A, DRV8833, PCA9685 |
| ICs/USB | CH340C (USB to serial), CH224K (asks a USB-C charger for more volts) |
| ICs/Regulators | AP2112K-3.3, AMS1117-3.3 and -5.0, MCP1700-3.3, L7805; LM2596S-ADJ steps down, MT3608 up |
| ICs/Battery Chargers, Protection | TP4056, MCP73831, USBLC6-2 |
| Boards/Seeed XIAO | 14 XIAOs: SAMD21, RP2040, RP2350, RA4M1, MG24, nRF52840 and Plus, nRF54L15, nRF54LM20A, ESP32-C3, C5, C6, S3 and S3 Plus |
| Boards/Raspberry Pi | Pico, Pico W, Pico 2, Pico 2 W, and the Pi's 40-pin header |
| Boards/Arduino | Nano, and an Uno shield |
| Boards/Espressif | ESP32-DevKitC, S3-DevKitC-1, C3-DevKitM-1, C6-DevKitC-1 |
| Boards/ESP32 | ESP32-CAM, Waveshare ESP32-S3-Zero, LOLIN S2 Mini and D1 Mini |
| Boards/Adafruit | Feather and QT Py, for any board of that shape |
| Modules | ESP32-WROOM-32E, ESP32-S3-WROOM-1, ESP32-C3-MINI-1, ESP32-C6-MINI-1; LD2410C radar; HLK-PM01 mains to 5 V; Adafruit's BME280, MPU-6050, microSD and 0.96" OLED breakouts, and MAX98357 amplifier; A4988 stepper driver carrier |
| Battery | LiPo cell on a JST PH connector, CR2032 holder |
| Sensors, Sound | DHT22, DS18B20, TCRT5000, VEML7700, SCD41, SHT45, BMP390, ICS-43434 microphone, photoresistor, thermistor, buzzer |
| Mechanical | mounting holes for M2, M2.5 and M3, test point |

A chip that comes in several packages is a part for each, named for it:
`NE555.DIP-8` goes through holes, `NE555.SOIC-8` is soldered flat. Most chips know what their datasheet asks for (supply
range, capacitors), which Check then looks for. A `/` before a pin's name means it's active low.

### Datasheets

Most parts link to a datasheet: select one and open **Parameters**, where the
button beside the link opens it in your browser. A part
that many makers sell alike (an LED, a pin header, a crystal, a push button)
links to a usual one, to show its sizes and limits: check the sheet of the one
you buy. These have none:

- plain resistors, capacitors, inductors, fuses and ferrite beads, which are
  any maker's;
- the LiPo cell, the white 3 mm LED, the M15N60 MOSFET, and the slide and toggle
  switches, as we found no maker's sheet we could be sure of;
- the mounting holes and test point, which are only copper or a hole.

### Boards and modules

A board's pins are named as it prints them, then for what they're used as
(`D4/SDA`), and are down its sides as on the real one. Its I²C, SPI and UART
are declared, so you can connect them by intent.

- `.DIP` is the board on pin headers. `.SMD` is soldered flat, and has the pads
  underneath too, such as a XIAO's battery pads. A XIAO on headers has only the
  14 pins on its sides. The two Plus boards and the XIAO nRF54LM20A are flat only.
- **3V3** is an output: the board makes it. **VBUS** and **5V** take 5 V or give
  it, so when your board feeds one, put a power symbol on its net.
- On an ESP32 most pins can be I²C or SPI. The names show the usual ones.
- Keep copper away from an antenna. Descriptions say where to; a footprint can't
  stop a pour, so draw a keep-out on the board.
- ESP32-CAMs come from many makers and may differ. Measure yours first.

Check pinouts against the datasheet before ordering boards. The diodes put
the cathode on pin 1. LiPo cells aren't all wired the same way round, so check
yours against the connector: pin 1 is +. Try these with a meter or a real
part first, as their makers' drawings leave room for doubt:

- the **audio jack**: which pin is the tip and which the ring;
- the **DHT22**: how deep its body is, and pin 3, which its datasheet calls
  both unused and ground;
- the **toggle switch**: its footprint is approximate.

The key switch's socket is soldered on the back, so flip the part to the back of
the board: its box is then the switch, on the front. The thumbstick's four switch
legs aren't said to be joined in pairs: use SWA and SWD, corner to corner. The
stepper driver's pin names are the A4988's; others of its size name some
differently.

### USB-C

A USB-C socket gives no power from a C to C cable unless CC1 and CC2 each have
**their own 5.1 kΩ resistor to ground**. Both sockets here need them. The one
with data has each data pin twice: join both D+, and both D-.

### The sample

**File ▸ Examples… ▸ XIAO Weather** is a finished board made only from this
library: a XIAO ESP32-C3, a BME280 sensor, a WS2812B, a button, USB-C power and
four mounting holes. It passes Check, and **File ▸ Export ▸ Manufacturing
Files…** makes the files to order it. It hasn't been made as a real board yet.

### Ordering from JLCPCB

The manufacturing files' parts list has an **LCSC Part #** column, which JLCPCB
reads. eCad fills it in for common resistors and capacitors by their value and
footprint, and for some diodes, transistors and chips by name. An **LCSC**
number of your own, in a part's details, always wins; a part with neither is
left blank, for you to pick at JLCPCB. The numbers were read on 20 November
2026, so check the stock and the price when you order.

Every part's pins and pads are checked by
`crates/ecad-core/tests/it/starter_library.rs`. What came from someone else, and
its licence, is in [`Library/LICENSES.md`](../Library/LICENSES.md); the rest
is eCad's, under its MIT licence.

Most of the parts are made from lists, in
`crates/ecad-library/lists`. To add one, write its pins (and its package's
dimensions, if new) there (chips are in `parts.txt`, boards in `boards.txt`,
the rest in `everyday.txt`) with the datasheet they came from, then run
`cargo run -p ecad-library -- build`.

### Updates

When a newer eCad starts, it adds the starter library's new parts and
footprints to your own library (4 above) and replaces the ones that have
changed, and a message along the bottom says how many. What you've done stays:

- a part you've changed, or one of your own with the same name, is left alone;
- one you've deleted stays deleted. The first update can't tell a deleted part
  from a new one, so it brings those back once: delete them again;
- parts taken out of the starter library stay in yours;
- footprints the starter library now keeps in folders are moved there, with any
  changes you made; one you've put in a folder of your own stays there, and is
  still kept up to date;
- **File ▸ Upgrade Files…** doesn't count as changing them;
- a folder you picked, or a source checkout's, is never touched.

Drawings keep the parts and footprints they have. The Library activity marks
the ones that differ, with **Update** (see Footprints below).

To start again with a fresh copy, quit eCad and move the library folder away.

## Making new parts

Draw the symbol on the sheet (lines, shapes, pins, text), select it and
**Group** it, then press **Make Part** in the Details panel and fill in its
details. **Save Part…** in the toolbar saves it as an `.ecadpart`; see the
user guide.

**Edit ▸ Annotate Parts…** numbers any parts still showing "R?".

## Multi-unit parts

A part such as a dual op amp or a quad logic gate is one `.ecadpart` with a
drawing for each unit. Its row in the sidebar says how many units it has.
Drag it onto the sheet to place one unit at a time: the units fill up in
order — A, B, C… — and share one reference (`U1A`, `U1B`…) and one footprint.
The next drag starts a new reference once every unit is placed. Each unit is
an ordinary part on the sheet: move it, wire it and edit its details on its
own; the reference, value and footprint are shared, so changing one changes
them all. On the PCB the units are one component, with one footprint and one
line in the BOM.

Editing a multi-unit part opens its units side by side; saving puts them back
in one file. Importing a KiCad symbol library keeps a multi-unit symbol
together as one part.

## Footprints

A part's **Footprint** field names a `.ecadfoot` file in the library's
`Footprints/` folder or any folder in it (`0603` →
`Footprints/Passives/0603.ecadfoot`; a KiCad-style `Library:Name` looks up
`Name`). The PCB draws each placement from its
footprint.

The folders are only for finding things, and show in the Library sidebar as
the parts' do. Make your own in Finder, or in the dialog as you save a
footprint, and move files between them as you like: parts name the footprint
alone, so nothing breaks. eCad sees what you've moved in Finder the next time
it starts. That also means each footprint needs a name of its own: of two with
the same name, only one is listed and used, the one in the fewest folders.

A drawing keeps its own copy of each footprint its board uses, saved in the
drawing, so it opens whole, pads and all, on a machine without your library,
or after the library has moved on. Its own copy comes first; the library is
only asked for a footprint the drawing doesn't have yet. Saving a footprint
to the library from the drawing (**Save Footprint**, editing it from the
Footprints list, **Notch pads clear of holes**, importing a KiCad footprint
of the same name) also replaces the drawing's copy, so the board in front of
you changes. Other drawings keep the copy they have.

When the library has moved on, the Library activity says so. A footprint
whose library file differs from the open drawing's copy has **Update** and
**Keep** on its row: **Update** takes the library's and redraws the board
(one undo step); **Keep** leaves the drawing's and hides the mark until the
library is read again. A library part some of whose linked copies its file
would draw differently (their drawing, not where their labels are) has
**Update copies**, which redraws them as editing the part does. A note at
the head of each list names what the drawing keeps that the library
doesn't have: footprints, or the library parts its copies are linked to.
Those go on working from the drawing; nothing is lost.

Pick it in the part's details, or in its placement's details on the PCB:
clicking **Footprint** turns the library sidebar's Footprints list into a
chooser: a strip at the top names the part, with **Cancel** and **Save**, a
None row heads the list, and the part's own footprint starts picked and
scrolled into view. Search narrows the list as ever (every word typed must
appear, so `sot 23` finds SOT-23-5). Click one or use **↑ ↓** to pick it: it is
drawn large at the foot of the sidebar (pads, holes and silkscreen) with its
pad count, size and description. The arrows pass over folders that are closed;
search opens them all. **Save** (or **Enter**, or a double-click)
gives the part the one picked; **Cancel** or **Esc** leaves it as it was.
Either way the sidebar goes back to how it was. Chosen from either side, the
footprint changes both, so the schematic part and its PCB placement always
have the same footprint.

## Importing from KiCad

- **File ▸ Import ▸ KiCad Footprint…** adds `.kicad_mod` files to
  `Library/Footprints/Imported` (or over the one of that name, wherever it is),
  from KiCad 5 or later. Pads stay on their face (B.Cu
  pads on the back), holes, slots and mounting holes keep their drills, and
  the drawing on each face's silkscreen, fab, courtyard and user layers comes
  across with the reference and value text. Footprints imported before
  29 Nov 2026 are missing some of this and need importing again, as do those
  with custom-shaped pads from before 27 Dec 2026, which came in as rectangles.
- **File ▸ Import ▸ KiCad Symbols…** converts `.kicad_sym` symbols to parts in
  `Library/Imported`, one file per symbol; a multi-unit symbol stays one part
  with its units. Libraries imported before multi-unit parts have one file
  per unit: import them again, then delete the old `unit A`, `unit B`… files.
- **File ▸ Import ▸ KiCad Schematic…** opens a `.kicad_sch` as a drawing.
- **File ▸ Import ▸ KiCad Board…** opens a `.kicad_pcb` as a drawing and saves
  its footprints in `Library/Footprints/Imported/<board>`, each named after the board
  (`<board> R_0603`) so they never overwrite your own. The drawing keeps
  its own copy of them too.

## Upgrading files

**File ▸ Upgrade Files…** re-saves every `.ecad` (under the library), every
`.ecadpart` and every `.ecadfoot` at the current format version, and re-saves the
open drawing if its file is older. It's idempotent.

> New parts are made on the sheet (Group, Make Part, Save Part…) or imported
> from KiCad, and changed with the pencil on their row in the library sidebar.
