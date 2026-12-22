# Contracts between crates

Read this before changing anything another agent uses. The architecture study explains why; this file says what holds.

```
text --oxcad-lang--> Part --oxcad-engine--> Build { shape, mesh, face_names, report } --> STL
                               |
                               +--> oxcad-occt (C++ facade, OpenCascade)
oxcad-model: the types all of them share        oxcad-cli: the `oxcad` command
```

## Shared types (`oxcad-model`)

| Type | Rule |
|---|---|
| `Part`, `Feature`, `FeatureKind`, `Expr` | What the text means. One `Feature` = one block = one line of the tree. Values stay expressions. |
| `FaceName` | The only way to designate a face: feature + role. Same type for a query and for a face. Never a number. |
| `Profile`, `Segment`, `Frame` | Output of the sketch code, input of the kernel. Closed, each segment starts where the previous ends. |
| `FaceOrigin` | Every kernel operation returns one per output face, in face order. Without it an operation is not accepted. |
| `Mesh` | Shared vertices, triangles counter-clockwise from outside. `triangle_faces` indexes `Build::face_names`. |
| `Diagnostic` | Code, English message, byte range, hint. |

## Entry points

- `oxcad_lang::parse(text)`: lossless tree, never fails. `load(text) -> Result<Part, Vec<Diagnostic>>`.
- `oxcad_lang::set_value(text, block, name, value)`: replaces one value. The text is the only truth: the interface
  edits text, then reloads and rebuilds. It never edits a `Part`.
- `oxcad_engine::build(&Part) -> Result<Build, Diagnostic>`: full rebuild, stops at the first error. `Shape` cannot
  change thread, so run `build` on a worker thread and send `mesh`, `face_names` and `report` back.
- `oxcad_engine::sketch::profile` (internal): the only door between sketch code and the engine.
- `oxcad_occt`: `extrude`, `Shape::{fillet, chamfer, drill, edges, volume, bounds, tessellate}`.

## Rules of the language

- Lengths in mm. A parameter only uses parameters above it. No loops, no conditions.
- Sketch planes: x, y are the axes named by the plane, so the normal is +Z for XY, -Y for XZ, +X for YZ.
- `start` is the extrusion end at the low side along that normal, `end` the high side.
- Holes on `name.side(segment)`: u from the **middle** of the sketch segment, in its direction; v from the middle of
  the extrusion, along the sketch normal. Later fillets do not move them. `depth: through` crosses the whole body.
- A query that finds no face, or several, is an error. The engine never picks one.
- What is not implemented is error `E0103`, never ignored.

## Error codes (stable, never reused)

`E01xx` language, `E02xx` values and references, `E03xx` sketch, `E04xx` faces and edges, `E05xx` geometry.

## Who owns what

| Agent | Owns |
|---|---|
| Geometry | `crates/oxcad-occt/`, and in `crates/oxcad-engine/`: `rebuild.rs`, `names.rs`, `report.rs`, `stl.rs`; `crates/oxcad-lang/src/lower.rs` |
| Sketch | `crates/oxcad-engine/src/sketch.rs` (to move to a new `crates/oxcad-sketch/`), `crates/oxcad-lang/src/lower_sketch.rs` |
| Interface | new `crates/oxcad-ui/` (and `oxcad-render/`), `crates/oxcad-lang/src/edit.rs` |

The orchestrator owns the rest: `tools/vm/`, `crates/oxcad-cli/`, `examples/`, both `lib.rs` of the engine and the
language, `expr.rs`, and the root `Cargo.toml` (adding one's own crate or dependency is fine).

Tests: each agent adds its own test files. The existing ones quote lines and columns of `examples/`; whoever makes a
construct supported updates `unsupported_constructs_are_named_with_their_position` in the same commit.

`sketch::profile` uses `expr::Values`, private to the engine: `expr.rs` must move to `oxcad-model` before
`oxcad-sketch` can exist. The sketch agent asks the orchestrator for that first.

## Never change alone

Everybody: `crates/oxcad-model/` (new `FeatureKind` variants included), the signatures listed above, the
grammar (`parser.rs`, `syntax.rs`), this file. Propose
the change to the orchestrator; it lands first, in its own commit, and the others rebase.

- **Geometry**: not `FaceOrigin` nor `FaceName`, whose meaning is written in saved files. No OpenCascade type outside
  `oxcad-occt`.
- **Sketch**: not `Profile` nor `Segment` alone. Arcs need a new segment form, which the kernel must accept too: agree
  with geometry first.
- **Interface**: not the engine. No code, reference or internal name shown on screen (decision of 21/12); something
  missing in `Build` is a request, not a workaround.

## Build and test

`python3 tools/vm/compil.py cargo test --workspace`, on the VM only, one Oxcad build at a time. Give each new worktree
a name starting with `oxcad` and its own `<name> fond` line in the VM's `/var/mnt/travail/file/priorites`.
