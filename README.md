# Oxcad

A free, simple and stable CAD program for hobbyists and independent makers: real parts, no licence fee.
Written in Rust, GPL-3.0, Linux first.

**Early development.** You can already sketch, extrude, cut, drill, fillet and chamfer a simple part with the mouse,
then export it to STL or 3MF. File formats can still change: do not rely on it for real work yet.

## Ideas behind it

- One thing at a time on screen, and as few clicks as possible.
- An AI agent has the same powers as a person, with its own tools (MCP server and command line).
- A part is saved as a readable text file (`.part`), which the interface never forces you to look at.

## First version

Sketching, solids, holes, fillets, shells, patterns, assemblies, materials, standard screws and nuts, imports,
in English and French. Sheet metal, profiles and welds come next.

## Build

You need a recent stable Rust toolchain and OpenCascade 7.8. On Debian 13:

    sudo apt install g++ libocct-visualization-dev libocct-foundation-dev libocct-modeling-data-dev libocct-modeling-algorithms-dev
    cargo run --release -p oxcad-ui
    cargo run --release -p oxcad-cli -- build examples/equerre.part --stl equerre.stl

`tools/vm/` only serves the maintainer's own build machine.

## Documents

Rules between crates: `docs/CONTRACTS.md`. AI access: `docs/MCP.md`. The design studies and the web mock-up
(`ETUDE-ARCHITECTURE.md`, `maquette/`) are working notes, in French.

## Licence

GPL-3.0-only, see `LICENSE`. Oxcad uses [OpenCascade](https://dev.opencascade.org/) (LGPL-2.1 with exception).
