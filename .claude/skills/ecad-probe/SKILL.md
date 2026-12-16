---
name: ecad-probe
description: Query a real eCad drawing from code (its netlist, board copper, pads, swaps, connections, routing) with a throwaway probe program built against ecad-core. Use when a question about a user's drawing (36Keys or another .ecad) needs facts the saved JSON doesn't hold directly, or to try a core change on a real board before or after making it.
---

# Probe a drawing with ecad-core

A probe is a tiny Rust program, outside the repo, that loads a drawing and prints
what you need. The saved file only holds wires, labels and placements; nets, pads
on the board, twins, swaps and ratsnest lengths need `ecad-core`.

## Rules

- **Never touch the user's file.** Copy it to the scratchpad first and probe the
  copy. Never write `~/Documents/36Keys.ecad` (or any user drawing) unless the
  user asks for an edit.
- Take a **fresh copy each time** the user says they changed the drawing.
- The probe lives in the scratchpad, never in the repo.

## Set up (once per session)

```bash
S=<scratchpad>
mkdir -p $S/probe/src
cp .claude/skills/ecad-probe/template/Cargo.toml $S/probe/Cargo.toml
cp .claude/skills/ecad-probe/template/main.rs $S/probe/src/main.rs
cp ~/Documents/36Keys.ecad $S/36Keys-copy.ecad
```

`Cargo.toml` points at `/Users/dale/Code/eCad/crates/ecad-core` and has an empty
`[workspace]` so it builds on its own. Add a dependency (e.g. `uuid = "1"`) only
if you need the type by name; usually `PadSite`, `Part` and friends from
`ecad_core` are enough.

## Run

```bash
cd $S/probe && PATH="/opt/homebrew/opt/rustup/bin:$PATH" \
  CARGO_TARGET_DIR=/Users/dale/Code/eCad/target cargo run -q -- $S/36Keys-copy.ecad
```

- `PATH` puts rustup's toolchain first (Homebrew's cargo can shadow it).
- `CARGO_TARGET_DIR` reuses the repo's build, so only the probe compiles.
- Edit `src/main.rs` with Write or Edit, **at that exact path**. If you `mv` a
  file into place, `touch` it: `mv` keeps the old time and cargo won't rebuild.
- If the output looks like the previous run, check the file is where you think
  and touched.

## What the template has

`template/main.rs` loads the drawing and every library footprint, builds the
netlist and the board's copper, and prints each net with its pins. Common
next steps, all in `ecad_core`:

| Want | Call |
| --- | --- |
| Nets and their pins | `Netlist::new(&d)`, `nl.text(&d, title)` |
| Pads on the board, with nets and layers | `BoardCopper::new(&d, &fps).pads` (`PadSite`: `reference`, `number`, `center`, `net`, `bottom`, `drill`) |
| Crossings, ratsnest length | `Connections::new(&copper).routability()` |
| Twins, swaps | `swaps::twins`, `swaps::suggest`, `swaps::apply`, `swaps::swappable`, `swaps::set_sets`, `swaps::parse_sets` |
| A pin's name | the `Pin` item of the part with that `number`; its `text` |

Changes made by the probe (e.g. `swaps::apply`) live only in memory; they are
never saved.

## Report

Give the user the facts in a short table or list, say it was a copy, and say
when it was taken if they've been editing.
