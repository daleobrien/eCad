# Starter library plan (M1–M6)

M1 to M5 are done (2026-12-28); M6 is next.

Make the library eCad ships with enough for a typical home project: a
maker's board (XIAO, Pico, ESP32) or a small chip, power, a few passives,
connectors and sensors, soldered by hand or assembled by JLCPCB, without
drawing or importing a part first.

## Where it stood (2026-12-27)

54 parts and 41 footprints. What was in the way for a home user:

| Gap | Now |
|---|---|
| Passives | One resistor value (100kΩ) in four sizes, six ceramics, no through-hole resistor or disc capacitor |
| Maker boards | One, a XIAO nRF54LM20A |
| Power | No regulator, charger or USB connector |
| Everyday chips | None: no op amp, 555, logic, shift register, level shifter |
| Through-hole | No DIP, TO-92 or axial footprints |
| Ordering | No part has an `LCSC` number; one has a datasheet link |
| Search | Matches folder and file names only, not descriptions: "NPN" works because of the folder, "Bluetooth" finds nothing |

And what was wrong (M1 has fixed the first four):

- **The XIAO nRF54LM20A made a bad board.** Its symbol has 46 pins; its
  footprint was the nRF54L15's, with 34 pads. Pins 35–46 (VBAT, NFC, GND…)
  had no pad, and most of 23–34 are somewhere else on the nRF54LM20A.
- **Both push buttons were always pressed.** The two pins on each long side
  are joined inside the switch, and the footprints numbered them 1 and 2.
- **LiPo had no footprint**, and the M15N60 (a TO-220 switch for mains
  voltages) is the only MOSFET, an odd one for a home board.
- **Some weren't ours to give.** The 7 mm QFN-48 was KiCad's, the Kailh
  socket's drawing came from a CC-BY-SA library, and so probably did the
  LiPo's symbol.
- **Desktop users never get library updates.** The starter library is copied
  once, on first launch. The web version already updates it without undoing
  the user's changes (`starter_library.rs`); the desktop app doesn't.

## Decisions

- **Everything shipped is MIT-compatible.** KiCad's licence lets people use
  its parts in designs freely, but a *collection* passed on must stay
  CC-BY-SA. So we ship nothing converted from KiCad's or Espressif's
  libraries. KiCad import stays the way to use those.

  | Source | Licence | Use |
  |---|---|---|
  | [Seeed OSHW-XIAO-Series](https://github.com/Seeed-Studio/OSHW-XIAO-Series) | MIT | XIAO footprints and pin names |
  | [Ki-Lime Pi Pico](https://github.com/recursivenomad/ki-lime-pi-pico) | MIT-0 | Pico footprints |
  | [Seeed OPL](https://github.com/Seeed-Studio/OPL_Kicad_Library) | CC-BY-SA, no exception | No: use the MIT repo above |
  | [Espressif](https://github.com/espressif/kicad-libraries), [KiCad](https://www.kicad.org/libraries/license/) | CC-BY-SA with exception | No: draw from the datasheet |
  | [SparkFun](https://github.com/sparkfun/SparkFun-KiCad-Libraries) | CC-BY | No: draw from the datasheet |

  Each source's notice goes in `Library/LICENSES.md`, which ships too.
- **Parts are made from a list, not by hand.** A tool reads pin tables and
  package dimensions and writes the files, so symbols all look alike and a
  mistake is fixed in one place. The list keeps the datasheet each part was
  checked against.
- **Passives are values you type, not hundreds of files.** One part per size,
  and the search box understands `4.7k 0603`. A file for every value would be
  over a thousand and bury everything else.
- **Existing paths never move.** Drawings link to a part by its path, so a
  rename breaks the link. New folders are for new parts only.
- **Hand soldering first.** 0805 and through-hole are listed ahead of 0402,
  and modules ahead of bare chips.
- **No file format change.** Details, `LCSC` and datasheet facts all have
  fields already.

## What goes in (about 150 parts)

| Folder | Parts |
|---|---|
| Resistors, Capacitors, Inductors | One any-value part per size, 0402 to 1206; axial ¼ W resistor; disc and radial capacitors; potentiometers and trimmers |
| Boards/Seeed XIAO | SAMD21, RP2040, RP2350, nRF52840 (and Plus), nRF54L15, nRF54LM20A, ESP32-C3, C5, C6, S3 (and Plus), MG24, RA4M1. Each surface-mounted, and on headers where Seeed has a footprint |
| Boards/Raspberry Pi | Pico, Pico W, Pico 2, Pico 2 W; the Pi's 40-pin header |
| Boards/Arduino | Uno shield, Nano, Pro Mini |
| Boards/Espressif | ESP32-DevKitC, ESP32-S3-DevKitC-1, ESP32-C3-DevKitM-1, ESP32-C6-DevKitC-1 |
| Boards/ESP32, other makers | The 30-pin "DevKit V1", NodeMCU-32S (38 pins), ESP32-CAM, ESP32-C3 SuperMini, ESP32-S3-Zero, LOLIN S2 Mini, LOLIN D1 Mini (ESP8266) |
| Boards/Adafruit | Feather, QT Py outlines |
| Modules | ESP32-WROOM-32E, ESP32-S3-WROOM-1, ESP32-C3-MINI-1; OLED 0.96" I²C; BME280, MPU-6050 and microSD breakouts; relay module |
| Power | AMS1117-3.3 and -5, AP2112K-3.3, MCP1700, L7805, MP1584 module, TP4056, MCP73831, USBLC6-2 |
| Connectors | USB-C (power only, and USB 2.0), micro-USB, barrel jack, JST XH, JST SH (Qwiic/STEMMA QT), Grove, female headers, 1x07 to 1x20 headers, microSD, 3.5 mm audio |
| ICs | NE555, LM358, MCP6002, LM393, 74HC595, 74HC165, 74AHCT125, PCF8574, MCP23017, ATmega328P, ATtiny85, ULN2003, DRV8833, TXS0108E, DS3231, 24LC256 (DIP where made, and SOIC) |
| Transistors, FET | 2N3904, 2N3906, BC547, BC557, S8050; 2N7002, BSS138, AO3400A, AO3401A, IRLZ44N |
| Diodes, LEDs | 1N4148, 1N4007, 1N5819, SS14, 5 mm and 3 mm LEDs, blue and white 0603, RGB, WS2812B |
| Sensors, sound, other | DHT22, DS18B20, photoresistor, thermistor, buzzer, rotary encoder, relay, 16 MHz and 12 MHz crystals, mounting holes, test points |

Kits come and go, so a board is added only when its maker publishes a
footprint or a dimensioned drawing. The unbranded ESP32 boards vary between sellers,
mostly in the distance between their rows of pins, so each says in its
description which width it is and to measure yours first.

## Steps

| Step | What | Done when | Model, effort |
|---|---|---|---|
| M1 | Fix what's wrong, and a test that keeps it right | Every part passes the library test | Sonnet, medium |
| M2 | Library updates reach desktop users | An old library gains new parts and keeps the user's edits | Opus, medium |
| M3 | The tool that makes parts from a list | It makes the DIP, SOIC, SOT and header families, and they pass M1's test | Opus, high |
| M4 | Passives by value; search by description | `4.7k 0603` and `bluetooth` both find something to drag out | Opus, medium |
| M5 | Boards and modules | A XIAO and a Pico carrier board pass Check, and print 1:1 to fit the real thing | Opus, medium |
| M6 | Everything else, `LCSC` numbers, a sample project | The sample goes from empty sheet to order files using only the starter library | Sonnet, medium |

M1 and M2 come first: M1 because a bad footprint costs someone a board, M2
because without it nobody who already has eCad sees the rest.

### M1: right before more (done)

- The XIAO nRF54LM20A has Seeed's own footprint, with all 46 pads; its pin
  names were compared with Seeed's symbol.
- The push buttons' pads are numbered as the switches are joined, and the
  small one has the Alps SKRP's land pattern.
- LiPo is drawn again and has a JST PH footprint. The Kailh socket keeps its
  pads and has a new drawing. The 7 mm QFN-48 is gone.
- The bare nRF54L15 chip and its QFN-48 are gone too: the Seeed boards do for now.
- `crates/ecad-core/tests/starter_library.rs` checks every part: a footprint,
  a pad for each pin and a pin for each pad, pins on the grid, a prefix and a
  description, no touching pads, the current format version.
- `Library/LICENSES.md` says what is Seeed's; the app and the web version
  carry it.
- Left: the toggle switch is still approximate (M6; the datasheet looked for
  in M3 is off the web), and it isn't known where `KiCadAntenna` came from. No part uses
  it.

### M2: updates that reach people (done)

- `library_update.rs` runs `starter_library::update` as the app starts, on the
  desktop and the web alike, for the user's own library only.
- A library with no record is checked against `starter_library/past.txt`,
  every version of every file shipped so far, so an untouched one is replaced
  and an edited one isn't. Parts deleted before now come back once.
- Files are written whole or not at all, and Upgrade Files keeps the record
  right, so neither passes for the user's own change.
- The message bar says what was added and changed.
- The XIAO nRF54L15, wanted for 36Keys, was added here ahead of M5.

### M3: the tool (done)

- `crates/ecad-library`, with `build` and `check`. Its lists are plain text,
  each saying at its top how it's written: `parts.txt` (pins, details, facts,
  and the datasheet page they're from) and `packages.txt` (dimensions).
- Symbols come from the pin table code (`pin_table`): power on top, ground
  below, outputs on the right. Or `like` another part, as the MOSFETs are.
- Packages with two sides of pins: DIP, SOIC, TSSOP and SOT, a tab too; and
  pin headers. The other families come with the first part that needs them:
  chip, TO, axial and radial in M4 and M6, castellated modules and the
  two MIT sources in M5, QFN when a bare chip wants one. So do swaps.
- Its output is committed, and a test fails if the lists and files disagree.
  A part's id comes from its path, so making it again changes nothing.
- Parts drawn by hand stay as they are; the tool only touches its own. The
  headers it makes match the 13 made by hand.
- Made: NE555, LM358, MCP6002, 74HC595, AP2112K-3.3, AMS1117-3.3 and -5.0,
  2N7002, BSS138, AO3400A, and headers 1x07 to 1x20: 27 parts, 19 footprints.

### M4: finding things (done)

- **Values:** a query with a value (`4.7k`, `4k7`, `100n`, `10uF`) puts the
  matching any-value part first, with that value filled in as it's dragged
  out. A size in the query picks the size; without one, 0805 comes first.
  Values are read with `knowledge::parse_value`, taught any of these forms it
  doesn't know.
- **Descriptions:** search also looks at each part's description, name,
  manufacturer and value. They're read once per scan, when a search is first
  typed. 300 files would take about 20 ms (80 ms the first time), so it's
  not off the main thread; measure again once the library is that big.
- Rows show the description quietly after the name, following
  `panel-design.md`.
- The parts there already serve as the any-value ones: any plain resistor,
  capacitor or inductor in a chip size. The through-hole ones M6 adds need
  their packages in `part_search::SIZES` to be offered too.

### M5: boards and modules (done)

Left out, for want of a maker's drawing or pinout that could be read: the
30-pin ESP32 DevKit V1, the ESP32-C3 SuperMini, the NodeMCU-32S, the Arduino
Pro Mini and the relay module. The sensor, card and display breakouts are
Adafruit's, as the unbranded ones vary. A XIAO on headers has its 14 side pins
only; the nRF54LM20A and the two Plus boards stay flat only, as Seeed has no
side holes for them. A footprint can't hold a keep-out, so the antenna's is in the
description. eCad can't print a board itself: the 1:1 print was made from its
Gerbers, and is still to be tried against real boards.

- Pins named as printed on the board, with the chip's own name after it
  (`D4/SDA`), and interfaces declared (I²C, SPI, UART), so connecting by
  intent works.
- Facts for power pins: what each accepts, and which are outputs.
- The outline, USB connector and antenna drawn on the footprint. Where the
  maker asks for a keep-out under the antenna, include it if a footprint can
  hold one, and otherwise note it in the description.
- Check each pin against the maker's pinout by a second pass, separate from
  making it: from the finished file back to the datasheet.

### M6: the rest, and ordering

- The remaining folders in the table above, a folder per commit.
- `LCSC` numbers for the parts JLCPCB stocks, and for common passive values
  from one table, dated. JLCPCB changes which parts avoid its loading fee (it
  moved chip resistors and capacitors to "Preferred Extended" in 2026), so
  descriptions don't promise a price.
- A sample drawing: a XIAO, a sensor, a WS2812B, a button and USB-C power.
- `library.md`, `using.md` and the folder table brought up to date.

## Risks

- **A wrong pinout.** The worst mistake here, as it's only found once a board
  is made. The test catches missing pads, not swapped names; that's what the
  second pass in M5 is for, and M6 does it too.
- **Too much to look through.** Folders start closed, and M4 comes before the
  bulk of the parts.
- **Upkeep.** 150 parts we stand behind is better than KiCad's thousands that
  we can't. Anything rarer is an import.

## Left out

An online parts search, 3D models, a symbol for every chip in a family, and
KiCad's whole library as an optional download (possible later, kept apart
under its own licence).
