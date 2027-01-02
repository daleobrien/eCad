<h1 align="center">eCad</h1>

<p align="center">A schematic and PCB editor for the Mac and the browser, written in Rust with GPUI: parts, wires and nets on one sheet, a board on the same sheet, and routers to lay its tracks.</p>

<p align="center">
  <a href="https://ecad.do.id.au"><b>Open it in your browser</b></a> &nbsp;·&nbsp;
  <a href="#quick-start"><b>Quick start</b></a> &nbsp;·&nbsp;
  <a href="#documents">Documents</a> &nbsp;·&nbsp;
  <a href="#how-it-works">How it works</a>
</p>

<p align="center">
  <img src="docs/cover.png" alt="Part of a schematic: a XIAO nRF54LM20A board wired to a resistor and LED, a push button, a decoupling capacitor and a header" width="100%">
</p>

eCad is a rewrite of Octopus eCad, a schematic editor I wrote in Objective-C
between 2002 and 2006, and later in Swift and AppKit. It is now a Rust program
on [GPUI](https://www.gpui.rs), packaged as a macOS app. The same app runs in a
browser as WebAssembly, at [ecad.do.id.au](https://ecad.do.id.au), and `ecad-server` does its work with no window, over
MCP, HTTP or the command line. The earlier sources
have left the repository; the port's decisions and the progress log are in
[the progress log](docs/rust-port-plan.md), and what's next is in the
[roadmap](docs/roadmap.md).

## Download

The newest build of main, for macOS on Apple silicon and for Linux, is in
[Releases](https://github.com/daleobrien/eCad/releases/latest). How to install it is in
[Using eCad](docs/using.md#on-a-mac).

## Quick start

```bash
make build   # cargo build --workspace
make run     # run the app (make run FILE=drawing.ecad to open one)
make quick   # the same, optimised: slower to build than make run, quicker than a release
             # (CRANELIFT=1 on build or run compiles faster, to slower code)
make test    # unit and integration tests
make check   # fmt, clippy and tests
make app     # build eCad.app in the project folder (ad-hoc signed)
make install # build it and put it in /Applications
make macos   # the same app, on a disk image: build/ecad-macos-<arch>.dmg
make linux   # on Linux: build/ecad-linux-<arch>.tar.gz, with an installer
make cover   # redraw docs/cover.png from the library
make serve-web  # build eCad for the browser and serve it at localhost:8000
make         # list every task
```

It needs macOS 14 or later, or Linux, and the Rust nightly pinned in
`rust-toolchain.toml` (rustup fetches it). To build on Linux, install a C
compiler and the libraries GPUI links to; on Debian and Ubuntu:

```bash
sudo apt install build-essential pkg-config libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig1-dev
```

The Linux app is new, and hasn't been tried on a real desktop yet. The parts library is in `Library/`. Draw a symbol and
save it to the library, then drag a part from the sidebar onto the sheet to
place a numbered, linked copy.

## Documents

| Document | What's in it |
| -------- | ------------ |
| [Using eCad](docs/using.md) | Drawing, selecting, wiring, the panels, the PCB, exports |
| [The parts library](docs/library.md) | `Library/`, making and saving parts, KiCad import, upgrading files |
| [The server](docs/server.md) | eCad with no window: MCP, HTTP and `call` |
| [The KiCad plugin](docs/kicad-plugin.md) | eCad's router as a button in KiCad's PCB editor |
| [The web version](docs/using.md#in-a-browser) | [ecad.do.id.au](https://ecad.do.id.au): what it needs, where drawings are kept, and what's different |
| [Routing evals](docs/evals.md) | How changes to the routers are measured |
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
{"format": "ecad.drawing", "version": 3, "body": { "...": "..." }}
```

Keys are snake_case. Each kind of file has its own version: older (v1, the old
Swift camelCase format) files are migrated on load, and newer ones are refused
with a message. Adding an optional field does not change the version: a file
without it opens with the default, and older builds ignore keys they do not
know. That is how a drawing can also remember how it was last viewed (page,
open panels, folded library folders and the selected parts), so reopening it
looks as it was left, fitted to the window. Undo restores whole snapshots. Nets are
found by joining every
pin, wire corner and net label that share a point. A library part is stored once
and placed by a link (file, offset, rotation, flip), so a copy can be redrawn
when the library changes. The PCB is drawn as a box on a sheet page, at the
board's own scale. Its connections can be drawn by hand or laid by several
routers, which are tried against each other, and the result improved by
swapping pins and laying routes again.

## Licence

MIT: see [LICENSE](LICENSE).

---

<p align="center"><sub>Part of <a href="https://daleobrien.github.io/#engineering">Engineering</a> &nbsp;·&nbsp; more at <a href="https://daleobrien.github.io">daleobrien.github.io</a></sub></p>
