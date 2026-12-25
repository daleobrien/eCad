<h1 align="center">eCad</h1>

<p align="center">A schematic editor for the Mac, written in Rust with GPUI: parts, wires and nets on one sheet, a parts library, and a PCB on the same sheet.</p>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> &nbsp;·&nbsp;
  <a href="#documents">Documents</a> &nbsp;·&nbsp;
  <a href="#how-it-works">How it works</a>
</p>

<p align="center">
  <img src="docs/cover.png" alt="Part of a schematic: an nRF54L15 wired to a resistor and LED, a push button, a decoupling capacitor and a header" width="100%">
</p>

eCad is a rewrite of Octopus eCad, a schematic editor I wrote in Objective-C
between 2002 and 2006, and later in Swift and AppKit. It is now a Rust program
on [GPUI](https://www.gpui.rs), packaged as a macOS app. The earlier sources
have left the repository; the port's decisions and the progress log are in
[the progress log](docs/rust-port-plan.md), and what's next is in the
[roadmap](docs/roadmap.md).

## Quick start

```bash
make build   # cargo build --workspace
make run     # run the app (make run FILE=drawing.ecad to open one)
make test    # unit and integration tests
make check   # fmt, clippy and tests
make app     # build eCad.app in the project folder (ad-hoc signed)
make cover   # redraw docs/cover.png from the library (needs Pillow)
make         # list every task
```

It needs macOS 14 or later and the Rust nightly pinned in
`rust-toolchain.toml` (rustup fetches it). The parts library is in `Library/`. Draw a symbol and
save it to the library, then drag a part from the sidebar onto the sheet to
place a numbered, linked copy.

## Documents

| Document | What's in it |
| -------- | ------------ |
| [Using eCad](docs/using.md) | Drawing, selecting, wiring, the panels, the PCB, exports |
| [The parts library](docs/library.md) | `Library/`, making and saving parts, KiCad import, upgrading files |
| [File formats](docs/file-formats.md) | `.ecad`, `.ecadpart`, `.ecadfoot`, eCad's own files, exports and imports |
| [History](docs/history.md) | Octopus eCad, the ports, and how the cover is drawn |
| [Roadmap](docs/roadmap.md) | What was built in what order, and what's left for later |
| [Progress log](docs/rust-port-plan.md) | The Rust port's decisions, and each step since |

## How it works

A drawing is a list of pages of parts, and a part is a list of primitives
(lines, arcs, text, pins, wires, net labels) with optional details such as its
reference and footprint. Everything is a serde value type, saved inside a small
versioned envelope as gzip-compressed JSON:

```json
{"format": "ecad.drawing", "version": 2, "body": { "...": "..." }}
```

Keys are snake_case. Each kind of file has its own version: older (v1, the old
Swift camelCase format) files are migrated on load, and newer ones are refused
with a message. Adding an optional field does not change the version: a file
without it opens with the default, and older builds ignore keys they do not
know. That is how a drawing can also remember how it was last viewed (page,
zoom and pan, open panels, folded library folders and the selected parts), so
reopening it looks as it was left. Undo restores whole snapshots. Nets are
found by joining every
pin, wire corner and net label that share a point. A library part is stored once
and placed by a link (file, offset, rotation, flip), so a copy can be redrawn
when the library changes. The PCB is drawn as a box on a sheet page, at the
board's own scale.

---

<p align="center"><sub>Part of <a href="https://daleobrien.github.io/#engineering">Engineering</a> &nbsp;·&nbsp; more at <a href="https://daleobrien.github.io">daleobrien.github.io</a></sub></p>
