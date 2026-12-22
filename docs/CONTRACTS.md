# Contracts between crates

Read this before changing anything another agent uses. The architecture study explains why; this file says what holds.

```
text --oxcad-lang--> Part --oxcad-engine--> Build { shape, bodies, mesh, face_names, report } --> STL, 3MF
                               |
                               +--> oxcad-occt (C++ facade, OpenCascade)
oxcad-model: the types all of them share        oxcad-cli: the `oxcad` command
```

## Shared types (`oxcad-model`)

| Type | Rule |
|---|---|
| `Values` | The parameters, evaluated. `eval`, `positive` and `point` turn an `Expr` into numbers. |
| `Part`, `Feature`, `FeatureKind`, `Expr` | What the text means. One `Feature` = one block = one line of the tree. Values stay expressions. |
| `Sketch` | Points, curves and constraints, each with a name of its own in the sketch. They refer to each other by index. `Sketch<Expr>` comes from the text, `Sketch<f64>` is evaluated then solved. Its `rects` become points and curves, after the others, when it is evaluated. |
| `SketchPlane` | `Named(Plane)`, `Face(FaceQuery)` or `Offset(plane, distance)`. Only the engine can turn it into a `Frame`. |
| `FaceName` | The only way to designate a face: feature + role. Same type for a query and for a face. Never a number. |
| `Profile`, `Segment`, `Frame` | Output of the sketch code, input of the kernel. Closed, each segment starts where the previous ends. See below. |
| `FaceOrigin` | Every kernel operation returns one per output face, in face order. Without it an operation is not accepted. |
| `Mesh` | Shared vertices, triangles counter-clockwise from outside. `triangle_faces` indexes `Build::face_names`, `edge_lines` follows `Build::edges`. |
| `Diagnostic` | Code, English message, byte range, hint, and `limit`: the largest value accepted there, when the engine knows it. |

### Segments: lines and arcs

`Segment { name, start, end, curve }`, always made with one of the two constructors:

- `Segment::line(name, start, end)`
- `Segment::arc(name, start, center, sweep)`: turns around `center` from `start`, by `sweep` radians, positive
  counter-clockwise seen from the tip of the frame normal. `end` is computed.

This form has a single reading: no choice between the short and the long arc, and a full circle is one arc of 2 pi (its
start is any point of it). The kernel refuses a gap over 1e-7 mm, an `end` that is not on the arc, and a contour without
surface. A contour may turn either way. An arc gives one curved face, named `feature.side(segment)` like a flat one, and
that name survives drilling, fillets and chamfers.

A `Profile` is one piece of surface: an outer contour (`segments`) and the holes in it. A sketch gives a list of them in
one frame, by `sketch::profiles`. `FaceOrigin::Segment(i)` counts through `Profile::contours()`: outer contour, then
holes. Name the sides of a rectangle `r.bottom`: the language reads `side(r.bottom)`.

### What the interface reads in `Build`

| To | Read |
|---|---|
| draw the solid | `mesh.positions`, `mesh.triangles` |
| pick a face | triangle `t` -> `mesh.triangle_faces[t]` = `f` -> `face_names[f]` |
| draw the edges | `mesh.edge_lines[e]`: line through these `positions`, on the triangles of both faces |
| pick an edge | nearest line `e` -> `edges[e]` = its two faces |
| write the choice | `face_names[f].to_string()`; `edge_query(e)` then `to_string()` |

- `edges[e]` with twice the same face is the seam of a cylinder: neither drawn nor picked.
- `edge_query(e)` is `None` when the text could not find that edge again without a doubt. A face name present twice in
  `face_names`, or `unnamed`, is in the same case: refuse the choice, say why.
- `bodies`: one entry per body, with its name and its triangles. A finished part has `report.pieces == 1`; otherwise ask
  before an export (decision of 20/12).
- `report.features[i].sketch`: for a sketch, the degrees of freedom left, the names of the constraints in excess or in
  conflict, and `unfinished`, why no feature can use it yet.
- `sketches`: each sketch solved, with the frame of its plane in the part. Points, curves and constraints written in the
  text keep their index of `Part`; those of a `rect` come after.
- `hole_frames[f]`: for a flat face, the origin and the axes of the positions of a `hole` on it.
- A parameter whose name has a dot (`box.wall`) comes from a `use`: show it, never edit it.
- **A part being made is not an error.** An empty sketch loads. An open contour or a conflict is only an error for the
  feature that uses the sketch. Without a volume, `shape` is `None` and the mesh is empty: refuse to export it.
- Face and edge numbers change at each rebuild: keep names, never numbers.
- The language reads back every name of `face_names` but `unnamed`: `start`, `end`, `side(...)`, `inside(...)` (shell),
  `bore[0]`, `floor[0]` (bottom of a blind hole) and `face(edge_between(...))` (fillet, chamfer, countersink).

## Entry points

- `oxcad_lang::parse(text)`: lossless tree, never fails. `load(text) -> Result<Part, Vec<Diagnostic>>`.
- `oxcad_lang::load_with(text, read)`: the same for a part with `use`; `read` returns the text of another file, from its
  path relative to the folder of the part. For a part saved on disk, `read` is `&files_beside(path_of_the_part)`.
- `oxcad_lang::set_value(text, block, name, value)`: replaces one value. The text is the only truth: the interface
  edits text, then reloads and rebuilds. It never edits a `Part`.
- `oxcad_lang::save_over(path, known, text)`: the only way to write a part on disk, by the window or by the AI access. It
  refuses when the file is no longer `known`, the text last read or written.
- `oxcad_engine::build(&Part) -> Result<Build, Diagnostic>`: full rebuild, stops at the first error. `Shape` cannot
  change thread, so run `build` on a worker thread and send `mesh`, `face_names`, `edges` and `report` back.
- `oxcad_sketch::{evaluate, solve, drag, regions, centroid}`: `regions(sketch, frame)` puts the profiles in that frame.
- `oxcad_engine::sketch::surfaces` (internal): the only door between sketch code and the engine.
- `oxcad_engine::write_stl(&Mesh, out)`, `write_3mf(&Build, out)`: the 3MF has one object per body.
- `oxcad_occt`: `extrude`, `revolve`, `Shape::{fillet, chamfer, shell, drill, fuse, cut, common, first_wall, group,
  solids, edges, plane, volume, bounds, tessellate}`.

### Writing in the text

Functions of `oxcad_lang` (`edit.rs`), each from a text to a new text. Things are designated by name, never by a position
in the text.

- `block`: `params`, a feature (`extrude1`), or something in a sketch (`sketch1.c1`: point, curve, `rect`, `circle`,
  constraint, `repeat`).
- `name` in a block: a field, then if needed `[2]` for a value of a list and `.x` or `.y` for a coordinate: `radius`,
  `at[2]`, `at[2].x`, `size.y`. In the statements of a sketch: `near` or `at` of a point (whole or `.x`), `radius` of
  `circle c center p radius near 5`. As before, `("sketch1", "width")` is the dimension of the constraint `width`.
- `new_part(name)`, `fresh_name(text, sketch, stem)`, `add_feature(text, keyword, name, fields, after)`,
  `add_to_sketch(text, sketch, entries, constraints)`, `set_value`, `set_field(.., Some or None)`, `add_item`,
  `remove_item`, `remove(text, names)`, `users(text, feature)`.
- **What is not concerned keeps every byte**: comments, blank lines, spaces, `\r\n`, the mark at the start. What is added
  copies the indentation and the line ends of its neighbours. Adding then removing gives back the same bytes, on the four
  examples too. A block written on one line may be opened on several.
- `remove` takes the comment at the end of the line, and the comment lines just above with no blank line between. In a
  sketch, removing a point removes the curves that use it; removing a point or a curve removes the constraints that use it;
  removing a curve removes its points unless something else uses them or they are `at`. A `constrain` left empty goes too.
  A feature goes alone: ask `users` first.
- The result is only checked for syntax: `load` it next. Several changes in a row are one step to undo when only the last
  text is given to `Session::apply`.

### What the mouse writes in a sketch

`near` positions and constraints, so that everything drawn can be dragged and dimensioned. Never `path`, `rect` or
`circle { .. }`, whose points are exact and cannot move: they are read, drawn, and their numbers change, but the mouse does
not move them.

| Drawn | Written |
|---|---|
| point | `point p1 near (x, y)`; `point origin at (0, 0)` the first time something is attached to the origin |
| line | `line l1 from p1 to p2`; attached to an existing point: the same point, no `coincident` |
| arc | `arc a1 from p1 to p2 center p3 ccw` |
| circle | `circle c1 center p1 radius near r` |
| rectangle | four points, four lines, two `horizontal` and two `vertical`; its faces are `side(l1)`... |
| dimension | `d1: length(l1, 40)`, `distance(p1, p2, v)`, `distance(p1, l1, v)`, `diameter(c1, v)`, `radius(a1, v)`, `angle(l1, l2, v)` |

Positions are written with at most 4 decimals. A drag writes once, when the button is released.

### The window: who does what

`App` is in one state at a time: `sketching` (a sketch is drawn), `creating` (a new function is set up), or
`session.editing` (an existing function), else the list of tools.

- `Session::apply(text)`: one change, one step to undo, saved, rebuilt. `try_text(Some(text))`: shown, not saved, not in
  the undo list; `None` drops it. `show_until(feature)`: hides what comes later. `shown()`: the text the view is about.
- A sketch is drawn live in the part, one element = one step to undo. A new function is only tried until ✔.
- A new sketch: the tools choose the plane, write `sketch sketch1 { plane: .. }`, then call `sketching::start`.
- `can_export` is false for an empty part, while something is tried, and in a sketch.
- Tests of the window: `tests/common/mod.rs` has the helper, each agent its own test file.

## Rules of the language

- Lengths in mm, at most 100 m from the origin: beyond, the kernel gives open meshes or never ends. A parameter only uses parameters above it. No loops, no conditions.
- Sketch planes: x, y are the axes named by the plane, so the normal is +Z for XY, -Y for XZ, +X for YZ.
- `plane: offset(XY, 5)`: parallel, 5 mm along the normal; negative goes the other way.
- `plane: face(name.end)`: any flat face the language can name, seen from outside: its normal goes out of the matter, so
  an `extrude` adds on it and a `cut` goes into it. The origin is the point of its plane nearest to the origin of the
  part, whatever the outline of the face. x is level and y goes up; on a level face, x is X, and y is Y from above, -Y
  from below. Beware: seen from behind (side facing +Y or -X), x is therefore the opposite of the u of holes.
- `rect r { center: (x, y), size: (w, h), corner_radius: c }`: sides `r.bottom`, `r.right`, `r.top`, `r.left`; rounded
  corners `r.corner1` (bottom right) to `r.corner4`, counter-clockwise. A corner of radius 0, or a side that the corners
  use up, has no face. Constraints cannot hold a `rect` yet.
- `repeat grid { item circle s { .. } at: [(x, y), ..] }`, or `item rect`: one shape per position, moved by it, named
  `s[0]`, `s[1]`... in the order of the list: `bosses.side(s[3])`, `bosses.side(r[0].top)`.
- `export name = centers_of(face)` or `= [(x, y), ..]`: positions that other parts read, in the axes of that face. The
  parameters need no `export`.
- `use "box.part" as box`: gives `box.wall` (a parameter) and `box.name` (exported positions, where a list of points is
  expected). Only `.part` files of the folder of the part or below, each path relative to the file that has it. What
  `box.part` itself uses is not passed on. Parts that use each other are `E0108`.
- `start` is the extrusion end at the low side along that normal, `end` the high side.
- Holes go on any flat face the language can name. Later features do not move them. `depth: through` crosses the whole
  body. Positions `(u, v)`:
  - on `name.side(segment)`: u from the **middle** of the sketch segment, in its direction; v from the middle of the
    extrusion, along the sketch normal;
  - on `name.start` and `name.end` of an extrusion or a cut: the axes of its sketch;
  - elsewhere: from the point of the plane nearest to the origin of the part, u level and v upwards (X and Y when the
    face is level).
- A body is named after the feature that created it, or by `body: new "name"`. By default an extrusion or a revolution
  merges with every body it touches; the first one keeps its name. `combine` (`union`, `subtract`, `intersect`) uses up
  its tools. A contact along an edge or at a point is `E0412`.
- `cut` goes against the normal of its sketch, into the matter when the sketch is on a face; `direction: reverse` turns
  it around, `depth: through` cuts on both sides, `through_next` stops behind the first wall. Its faces are named like
  those of the extrusion that would fill it.
- `revolve name { profile: s, axis: Z, angle: 90 }`: `X`, `Y` or `Z` of the part, in the sketch plane; degrees,
  counter-clockwise around the axis; a full turn without `angle`.
- `shell ... only_bodies_of: name` hollows that extrusion as if it was alone: it keeps a wall against its neighbours.
- A query that finds no face, or several, is an error. The engine never picks one. `up_to` and `hole` accept a face
  that was cut in several parts: they only need its plane.
- A cut through several bodies leaves the same face name on each: `hole`, `fillet`, `shell`... on that name alone is
  `E0402`. An edge between two faces that only one body has is found, and a sketch plane or `up_to` only needs the plane.
- Faces of different features stay apart even when they are in the same plane: each keeps its name.
- What is not implemented is error `E0103`, never ignored.

## Error codes (stable, never reused)

`E01xx` language, `E02xx` values and references, `E03xx` sketch (`E0304` more than two curves at a corner, `E0305` curves cross or touch, `E0306` arc not round, `E0307` constraints in conflict), `E04xx` faces, edges and bodies, `E05xx` geometry.

`E0107` file of a `use`, `E0108` parts that use each other, `E0405` face not flat, `E0406` face that cannot stop an extrusion, `E0410` unknown body,
`E0411` bodies apart, `E0412` contact along an edge or at a point, `E0506` shell too thick, `E0507` solids of one sketch
that touch, `E0508` axis outside of the sketch plane.

## Who owns what

| Agent | Owns |
|---|---|
| Text | `crates/oxcad-lang/src/edit.rs` and what it needs in `tests/edit*.rs`; `crates/oxcad-ui/src/document.rs` |
| Sketch | `crates/oxcad-sketch/`; in `crates/oxcad-ui/src/`: `sketching.rs`, `panels/sketch_bar.rs`, `panels/sketch_view.rs`, `camera.rs` |
| Tools | the rest of `crates/oxcad-ui/`: `creating.rs`, `session.rs`, `app.rs`, the other panels, `scene.rs`, `words.rs` |
| AI access | new `crates/oxcad-mcp/`, `crates/oxcad-cli/` |

The orchestrator owns the rest: `crates/oxcad-engine/`, `crates/oxcad-occt/`, `tools/vm/`, `examples/`, the `lib.rs` of
the language, the rest of `oxcad-lang`, and the root `Cargo.toml` (adding one's own crate or dependency is fine). A small
change in a file of someone else (one line in `app.rs`, a word in `words.rs`) is fine; say it in the commit.

Tests: each agent adds its own test files. The existing ones quote lines and columns of `examples/`; whoever makes a
construct supported updates `unsupported_constructs_are_named_with_their_position` in the same commit.

## Never change alone

Everybody: `crates/oxcad-model/` (new `FeatureKind` variants included), the signatures listed above, the
grammar (`parser.rs`, `syntax.rs`), this file. Propose
the change to the orchestrator; it lands first, in its own commit, and the others rebase.

- **Kernel and engine**: not `FaceOrigin` nor `FaceName`, whose meaning is written in saved files. No OpenCascade type outside
  `oxcad-occt`.
- **Sketch**: not `Profile`, `Segment` nor `Curve`: the kernel reads them. Another curve needs geometry's agreement.
- **Interface** (sketch and tools): not the engine. No code, reference or internal name shown on screen (decision of 21/12); something
  missing in `Build` is a request, not a workaround.

## Build and test

`python3 tools/vm/compil.py cargo test --workspace`, on the VM only, one Oxcad build at a time. New files must be `git add`ed or they are not sent. Prefer `-p <crate>`. Give each new worktree
a name starting with `oxcad` and its own `<name> fond` line in the VM's `/var/mnt/travail/file/priorites`.
