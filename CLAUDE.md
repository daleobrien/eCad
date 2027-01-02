# eCad

Rust/GPUI schematic + PCB editor (port of a removed Swift app). `make check`
must pass with no warnings: `cargo fmt`, `clippy -D warnings`, tests.

## Rules

- Follow the stage order in `docs/roadmap.md`. No plan is open.
  Finished plans are deleted; leftovers go in the roadmap's Later list.
- Routing changes are measured with the eval, as `docs/evals.md` says.
- Add an entry per step to the progress log in `docs/rust-port-plan.md`.
- A new saved field: update `docs/file-formats.md`, bump the format revision,
  add a fixture in `crates/ecad-core/tests/fixtures` and a test in `tests/it/format.rs`.
- Panels follow `docs/panel-design.md`.
- User-facing changes go in `docs/using.md` (parts library: `docs/library.md`).
- Every module starts with a `//!` doc saying what it holds; keep it accurate
  and write one for new files. That is the source map, not this file.
- Ignore `build/`, `eCad.app` (from `make app`).

## Finding things

The `//!` docs are the map. This file only changes for a new crate, layer or rule.

- `git grep -in '//!.*rubber band'` finds the module for a word used in the app.
- `git grep -m1 '^//!' -- '*.rs'` lists the modules, each with its doc's first line.

## Core's layers

`crates/ecad-core/src` has a folder per layer. A module uses its own layer and
those before it, never those after (`tests/it/layers.rs` fails if one does):
`base`, `data`, `reading`, `finish`, `routing`, `checking`, `jobs`. Code names a
module without the folder (`crate::pour`).

## The editor's state

`SheetView` (`ecad-app/src/sheet_view/`) keeps its state in groups, a file each in
`sheet_view/state/`, with fields private to that file: change them through the
group's methods. What one card alone keeps is in that card's file. Make a change
to the drawing as one undo step with `edit` (`sheet_view/history.rs`).

## Layout

- `crates/ecad-core/` — UI-free: model, geometry, file formats, netlist, board, routing, checks, exports.
- `crates/ecad-app/` — the GPUI app (binary `ecad`).
- `crates/ecad-api/`, `crates/ecad-server/` — eCad with no window, and its MCP, HTTP and command
  line (`docs/server.md`). After changing a command or reply: `cargo run -p ecad-server -- spec`
  (a test fails otherwise). An edit the app and the server both make goes in core.
- `crates/ecad-eval/` — the routing eval (binary `ecad-eval`, `docs/evals.md`).
- `crates/ecad-kicad/` — routes a KiCad board for the KiCad plugin in its `plugin/` (`docs/kicad-plugin.md`).
- `crates/ecad-library/` — makes most of `Library/` from its `lists/`. After changing a list:
  `cargo run -p ecad-library -- build` (a test fails otherwise). Never edit a file it makes.
- `Library/` — parts and footprints. A footprint is found by name alone, so no two share one;
  what isn't ours is listed in `LICENSES.md`.
- `crates/ecad-examples/` — makes and checks the example boards, kept in a repo of their own
  (`docs/examples.md`); `Samples/` has copies built into the app.
- `crates/ecad-font/` — makes the silkscreen's stroke font.
- `crates/ecad-package/` — packs for `make linux` and for the web.
- `web/` — the page eCad runs in as WebAssembly (`make web`, `make serve-web`). On the web:
  - use `web_time::Instant`, not `std`'s;
  - share work out with `threads::Team` (`ecad-core`), never `std::thread`, and take a lock
    the page's thread also takes with `threads::lock`;
  - read and write files with `ecad_core::disk`, and ask for them with `file_dialogs.rs`,
    never `std::fs` or GPUI's prompts: a browser has neither.
- `.pipe/` — the Linux jobs on our own AWS machines; its own workspace, on stable Rust.
  `.github/workflows/build.yml` runs as well, and releases and publishes what's pushed to main.
- `scripts/` — films the app (`make record-routing`), runs the eval on EC2, judges with KiCad.
- `Resources/` — macOS `Info.plist`, Linux desktop files and the icon (`eCad.icns`, drawn from
  `eCad-icon.svg`, and `eCad-icon-small.svg` for 16 and 32 px).
