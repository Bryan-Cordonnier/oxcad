# Writing an Oxcad part

A part is one text file, `name.part`. The whole part is rebuilt from the text: write it all, read the report, fix.
Lengths are in mm, angles in degrees. `//` starts a comment.

```
part "Name" {
    units: mm
    material: PETG        // optional: PLA, PETG or ABS, for the mass
    params { wall = 2 }   // numbers and + - * / ( ); a parameter only uses those above it
    // then sketches and features, built in this order
}
```

No loops, conditions or functions. What is not listed here is not supported and is an error.

## Sketches

`sketch name { plane: P ... }`. P is `XY`, `XZ`, `YZ`, `offset(XY, 5)`, or `face(feature.end)` (any flat face).
On XY, XZ, YZ the sketch x, y are those axes; the normal is +Z, **-Y** for XZ, +X for YZ. On a face, the normal goes
out of the matter, x is level and y goes up (on a level face: x = X, and y = Y seen from above, -Y from below).

Shapes with exact values:

- `rect r { center: (x, y), size: (w, h), corner_radius: c }` (the radius is optional). Sides `r.bottom`, `r.right`,
  `r.top`, `r.left`; rounded corners `r.corner1` to `r.corner4`.
- `circle c { center: (x, y), diameter: d }`
- `path { start (0, 0)  line a to (10, 0)  arc b to (0, 10) center (0, 0) ccw  line c close }`, one statement per line.
  `close` replaces `to (x, y)` on the last one.
- `repeat grid { item circle s { center: (0, 0), diameter: 3 } at: [(0, 0), (20, 0)] }`: `s[0]`, `s[1]` (or `item rect`).

Each closed contour is a surface; a contour inside another is a hole. Contours must not touch or cross.

A sketch can also be drawn roughly and placed by constraints: `point p near (x, y)` (`at` when exact),
`line l from p to q`, `arc a from p to q center m ccw`, `circle c center m radius near 5`, then
`constrain { name: horizontal(l) ... }`. Constraints: `coincident`, `horizontal`, `vertical`, `parallel`,
`perpendicular`, `equal`, `tangent`, `concentric`, `midpoint(point, line)`, `symmetric(point, point, line)`,
`distance(point, point or line, value)`, `length(line, value)`, `radius(c, value)`, `diameter(c, value)`,
`angle(line, line, degrees)`. They do not apply to a `rect`.

## Features

```
extrude name { profile: sketch, distance: d }        // or up_to: face(...) written as feature.end
    // optional: direction: symmetric | reverse, body: new "name"
cut name { profile: sketch, depth: d }               // or through, through_next; goes into the face it is drawn on
    // optional: direction: symmetric | reverse (not with through)
revolve name { profile: sketch, axis: Z }            // X, Y or Z of the part, in the sketch plane; optional angle: 90
hole name { face: f.end, at: [(u, v)], size: M3, fit: clearance, depth: through }
    // fit: clearance, tap (M2 M3 M4 M5 M6 M8) or heat_insert (M3, no depth needed); optional head: countersunk (M3 up)
    // at: also centers_of(f.end), the centres of the circles or rectangles extruded to that face
fillet name { edges: edge_between(f.side(a), f.side(b)), radius: r }
chamfer name { edges: f.edges(start) + f.edges(end), distance: d }
shell name { open_faces: [f.end], thickness: t }     // optional only_bodies_of: feature
combine name { op: union, target: body, tools: [other] }   // union, subtract or intersect
```

Fields go one per line, or separated by commas. A body takes the name of the feature that creates it. By default an
extrusion or a revolution merges with every body it touches; touching along an edge or a point only is an error.
A part to print is one single piece.

## Faces and edges

A face is named by the feature that made it: `f.start` and `f.end` (the two ends, `start` at the low side of the sketch
normal), `f.side(segment)` (`f.side(a)`, `f.side(r.top)`, `f.side(c)` for a circle), `h.bore[0]`, `h.floor[0]` (hole
number 0), `f.inside(face)` (after a shell), `f.face(edge_between(a, b))` (made by a fillet or chamfer).
An edge is `edge_between(face, face)`, all the edges of an end `f.edges(start)` / `f.edges(end)`, or
`intersection_edges(combine_name)`. `build_report` lists the names that exist.

Hole positions `(u, v)`: on `f.start` / `f.end`, the axes of the sketch of `f`; on `f.side(segment)`, u from the middle
of the segment along it, v from the middle of the extrusion.

## Using another part

```text
use "box.part" as box                      // inside `part`: its parameters are box.wall...
export spots = centers_of(bosses.end)      // in box.part: then `at: box.spots` in a hole of the other
```

## Examples

A plate with rounded corners, four countersunk holes and a recess:

```part
part "Plate" {
    units: mm
    material: PETG
    params {
        w = 60
        d = 40
        t = 5
    }
    sketch outline {
        plane: XY
        rect r { center: (0, 0), size: (w, d), corner_radius: 4 }
    }
    extrude plate { profile: outline, distance: t }
    hole screws {
        face: plate.end
        at: [(-(w / 2 - 6), -(d / 2 - 6)), (w / 2 - 6, -(d / 2 - 6)), (-(w / 2 - 6), d / 2 - 6), (w / 2 - 6, d / 2 - 6)]
        size: M3
        fit: clearance
        head: countersunk
        depth: through
    }
    sketch pocket {
        plane: face(plate.end)
        rect p { center: (0, 0), size: (20, 10), corner_radius: 2 }
    }
    cut recess { profile: pocket, depth: 2 }
}
```

An L bracket from a path, with a fillet in its corner and a hole in each leg:

```part
part "Bracket" {
    units: mm
    params {
        t = 4
        leg = 40
    }
    sketch side {
        plane: XZ
        path {
            start (0, 0)
            line a to (leg, 0)
            line b to (leg, t)
            line c to (t, t)
            line d to (t, leg)
            line e to (0, leg)
            line f close
        }
    }
    extrude base { profile: side, distance: 20, direction: symmetric }
    fillet corner { edges: edge_between(base.side(c), base.side(d)), radius: 6 }
    hole foot { face: base.side(c), at: [(0, 0)], size: M4, fit: clearance, depth: through }
    hole back { face: base.side(d), at: [(0, 0)], size: M4, fit: clearance, depth: through }
}
```

A turned knob, then a hole drawn with constraints:

```part
part "Knob" {
    units: mm
    sketch section {
        plane: XZ
        path {
            start (0, 0)
            line a to (15, 0)
            line b to (15, 6)
            line c to (8, 6)
            line d to (8, 16)
            line e to (0, 16)
            line f close
        }
    }
    revolve knob { profile: section, axis: Z }
    sketch bore {
        plane: XY
        point origin at (0, 0)
        circle c center origin radius near 2
        constrain { across: diameter(c, 5) }
    }
    cut axle { profile: bore, depth: through }
    chamfer soft { edges: edge_between(knob.side(a), knob.side(b)), distance: 1 }
}
```
