//! Sketches with holes and with several surfaces.

mod common;
use common::*;
use std::f64::consts::PI;

fn sketch(name: &str, inside: &str) -> String {
    format!("sketch {name} {{\n plane: XY\n {inside}\n}}\n")
}

fn square(side: &str, [x0, y0, x1, y1]: [f64; 4]) -> String {
    format!(
        "path {{\n start ({x0}, {y0})\n line {side}1 to ({x1}, {y0})\n line {side}2 to ({x1}, {y1})\n \
         line {side}3 to ({x0}, {y1})\n line {side}4 close\n }}\n"
    )
}

#[test]
fn a_frame_with_an_island() {
    let inside = square("o", [0., 0., 40., 30.])
        + &square("i", [5., 5., 25., 25.])
        + "circle island { center: (15, 15), diameter: 6 }\n circle hole { center: (32, 15), diameter: 4 }\n";
    let b = built(&(sketch("s", &inside) + "extrude e { profile: s, distance: 10 }\n"));
    close(b.report.volume, 10. * (1200. - 400. - 4. * PI + 9. * PI));
    assert_eq!((b.report.bodies.len(), b.report.pieces), (1, 2));
    assert_middle(&b, "e.side(i4)", [5., 15., 5.]);
    assert_middle(&b, "e.side(hole)", [32., 15., 5.]);
    assert_middle(&b, "e.side(island)", [15., 15., 5.]);
    assert!(b.report.features[0].detail.starts_with("4 closed contours, 10 segments"));
}

#[test]
fn a_cut_makes_all_its_pockets() {
    let spots = "circle a { center: (10, 10), diameter: 4 }\n circle b { center: (30, 20), diameter: 6 }\n";
    let text = block("plate", [0., 0., 40., 30.], 10., "") + &sketch("s", spots);
    let b = built(&(text + "cut c { profile: s, depth: through }\n"));
    close(b.report.volume, 12_000. - 10. * PI * (4. + 9.));
    assert_middle(&b, "c.side(b)", [30., 20., 5.]);
}

#[test]
fn centers_are_those_of_the_surface() {
    // A half disc, whose centre is 4 r / 3 pi from its flat side, and a square with an off-centre hole.
    let inside = "path {\n start (0, 0)\n line flat to (24, 0)\n arc round close center (12, 0) ccw\n }\n".to_string()
        + &square("q", [40., 0., 60., 20.])
        + "circle h { center: (45, 10), diameter: 6 }\n";
    let text = sketch("s", &inside)
        + "extrude e { profile: s, distance: 10 }\n"
        + "hole t { face: e.end, at: centers_of(e.end), size: M3, fit: tap, depth: 2 }\n";
    let b = built(&text);
    assert_middle(&b, "t.floor[0]", [12., 4. * 12. / (3. * PI), 8.]);
    let hole = 9. * PI;
    assert_middle(&b, "t.floor[1]", [(400. * 50. - hole * 45.) / (400. - hole), 10., 8.]);
}

#[test]
fn surfaces_that_meet_when_turned_are_refused() {
    let sides = "circle a { center: (10, 0), diameter: 4 }\n circle b { center: (-11, 0), diameter: 4 }\n";
    fails(&(sketch("s", sides) + "revolve r { profile: s, axis: Y }\n"), "E0507", "revolve r");
}
