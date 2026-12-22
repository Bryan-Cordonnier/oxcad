use oxcad_model::{Curve, Cylinder, FaceOrigin, Frame, Plane, Profile, Segment, signed_area};
use oxcad_occt::{Contact, OpResult, extrude, revolve};
use std::f64::consts::{PI, TAU};

/// 40 x 30 x 50 box, faces from the segments: 0 is y=0, 1 is x=40, 2 is y=30, 3 is x=0.
fn cuboid() -> OpResult {
    let corners = [[0., 0.], [40., 0.], [40., 30.], [0., 30.]];
    let segments = (0..4).map(|i| Segment::line(i.to_string(), corners[i], corners[(i + 1) % 4])).collect();
    extrude(&Profile { frame: Frame::from(Plane::XY), segments, holes: vec![] }, 0., 50.).unwrap()
}

fn face(op: &OpResult, origin: FaceOrigin) -> usize {
    op.history.iter().position(|o| *o == origin).unwrap()
}

fn edge_between(op: &OpResult, a: FaceOrigin, b: FaceOrigin) -> usize {
    let (a, b) = (face(op, a), face(op, b));
    op.shape.edges().unwrap().iter().position(|e| *e == [a, b] || *e == [b, a]).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6 * expected, "{actual} instead of {expected}");
}

#[test]
fn extrusion_volume_bounds_and_history() {
    let op = cuboid();
    close(op.shape.volume().unwrap(), 60_000.);
    let bounds = op.shape.bounds().unwrap();
    for (actual, expected) in bounds.iter().flatten().zip([0., 0., 0., 40., 30., 50.]) {
        assert!((actual - expected).abs() < 1e-6, "{bounds:?}");
    }
    assert_eq!(op.history.len(), 6);
    for i in 0..4 {
        face(&op, FaceOrigin::Segment(i));
    }
    // Start and end are not swapped: the mesh triangles of the start face are at z = 0.
    let mesh = op.shape.tessellate(0.1, 0.2).unwrap();
    for (origin, z) in [(FaceOrigin::Start, 0.), (FaceOrigin::End, 50.)] {
        let f = face(&op, origin) as u32;
        let t = mesh.triangle_faces.iter().position(|x| *x == f).unwrap();
        assert!(mesh.triangles[t].iter().all(|p| mesh.positions[*p as usize][2] == z));
    }
}

#[test]
fn clockwise_profile_gives_the_same_solid() {
    let corners = [[0., 0.], [0., 30.], [40., 30.], [40., 0.]];
    let segments = (0..4).map(|i| Segment::line(i.to_string(), corners[i], corners[(i + 1) % 4])).collect();
    let op = extrude(&Profile { frame: Frame::from(Plane::XY), segments, holes: vec![] }, 0., 50.).unwrap();
    close(op.shape.volume().unwrap(), 60_000.);
    let mesh = op.shape.tessellate(0.1, 0.2).unwrap();
    assert!(mesh.is_watertight());
    close(mesh.volume(), 60_000.);
}

#[test]
fn fillet_and_chamfer_replace_an_edge() {
    let op = cuboid();
    let edge = edge_between(&op, FaceOrigin::Segment(0), FaceOrigin::Segment(1));
    for (result, removed) in [
        (op.shape.fillet(&[edge], 5.).unwrap(), (1. - PI / 4.) * 25. * 50.),
        (op.shape.chamfer(&[edge], 5.).unwrap(), 12.5 * 50.),
    ] {
        close(result.shape.volume().unwrap(), 60_000. - removed);
        assert_eq!(result.history.len(), 7);
        face(&result, FaceOrigin::Edge(edge));
        for i in 0..6 {
            face(&result, FaceOrigin::Kept(i));
        }
    }
}

#[test]
fn drill_through() {
    let op = cuboid();
    let down = |x| Cylinder { base: [x, 15., 50.], direction: [0., 0., -1.], radius: 3., height: 100. };
    let result = op.shape.drill(&[down(10.), down(30.)]).unwrap();
    close(result.shape.volume().unwrap(), 60_000. - 2. * PI * 9. * 50.);
    assert_eq!(result.history.len(), 8);
    face(&result, FaceOrigin::Tool(0));
    face(&result, FaceOrigin::Tool(1));
    assert!(result.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
}

#[test]
fn opencascade_failures_are_errors_not_crashes() {
    let op = cuboid();
    let edge = edge_between(&op, FaceOrigin::Segment(0), FaceOrigin::Segment(1));
    assert!(op.shape.fillet(&[edge], 45.).is_err());
    assert!(op.shape.fillet(&[999], 1.).is_err());
    let nothing_left = Cylinder { base: [20., 15., -10.], direction: [0., 0., 1.], radius: 100., height: 100. };
    assert!(op.shape.drill(&[nothing_left]).is_err());
}

fn profile(segments: Vec<Segment>) -> Profile {
    // XZ: its normal is -Y, so a mistake on the direction of arcs would show.
    Profile { frame: Frame::from(Plane::XZ), segments, holes: vec![] }
}

/// The face made from segment `index` is on the cylinder of this radius around (x, z), as high as the extrusion.
fn assert_round(op: &OpResult, index: usize, [x, z]: [f64; 2], radius: f64, side: impl Fn([f64; 2]) -> bool) {
    let mesh = op.shape.tessellate(0.05, 0.2).unwrap();
    assert!(mesh.is_watertight());
    let f = face(op, FaceOrigin::Segment(index)) as u32;
    let mut count = 0;
    for (t, _) in mesh.triangle_faces.iter().enumerate().filter(|(_, face)| **face == f) {
        for p in mesh.triangles[t].map(|p| mesh.positions[p as usize].map(f64::from)) {
            assert!(((p[0] - x).hypot(p[2] - z) - radius).abs() < 1e-4 && side([p[0], p[2]]), "{p:?}");
            count += 1;
        }
    }
    assert!(count > 0);
}

#[test]
fn arcs_bulge_out_or_in() {
    // 40 x 20 plate with a round end, then with a round notch in its top.
    let round_end = profile(vec![
        Segment::line("bottom", [0., 0.], [40., 0.]),
        Segment::arc("nose", [40., 0.], [40., 10.], PI),
        Segment::line("top", [40., 20.], [0., 20.]),
        Segment::line("back", [0., 20.], [0., 0.]),
    ]);
    let notch = profile(vec![
        Segment::line("bottom", [0., 0.], [40., 0.]),
        Segment::line("front", [40., 0.], [40., 20.]),
        Segment::line("top_right", [40., 20.], [30., 20.]),
        Segment::arc("notch", [30., 20.], [20., 20.], -PI),
        Segment::line("top_left", [10., 20.], [0., 20.]),
        Segment::line("back", [0., 20.], [0., 0.]),
    ]);
    for (profile, area) in [(&round_end, 800. + 50. * PI), (&notch, 800. - 50. * PI)] {
        close(signed_area(&profile.segments), area);
        let op = extrude(profile, -5., 5.).unwrap();
        close(op.shape.volume().unwrap(), area * 10.);
        assert_eq!(op.history.len(), profile.segments.len() + 2);
        for i in 0..profile.segments.len() {
            face(&op, FaceOrigin::Segment(i));
        }
    }
    assert_round(&extrude(&round_end, -5., 5.).unwrap(), 1, [40., 10.], 10., |p| p[0] > 40. - 1e-4);
    assert_round(&extrude(&notch, -5., 5.).unwrap(), 3, [20., 20.], 10., |p| p[1] < 20. + 1e-4);
}

#[test]
fn full_circle_is_one_segment_and_one_side_face() {
    for sweep in [TAU, -TAU] {
        let disc = profile(vec![Segment::arc("rim", [13., 4.], [3., 4.], sweep)]);
        close(signed_area(&disc.segments) * sweep.signum(), 100. * PI);
        let op = extrude(&disc, 0., 10.).unwrap();
        close(op.shape.volume().unwrap(), 1000. * PI);
        assert_eq!(op.history.len(), 3);
        face(&op, FaceOrigin::Start);
        face(&op, FaceOrigin::End);
        assert_round(&op, 0, [3., 4.], 10., |_| true);
    }
}

#[test]
fn inconsistent_profiles_are_refused() {
    let half = || Segment::arc("arc", [10., 0.], [0., 0.], PI);
    let flat = || Segment::line("flat", [-10., 0.], [10., 0.]);
    assert!(extrude(&profile(vec![half(), flat()]), 0., 1.).is_ok());
    let with = |curve| Segment { curve, ..half() };
    for (segments, expected) in [
        (vec![], "encloses no surface"),
        (vec![half()], "does not end where the next one starts"),
        (vec![with(Curve::Arc { center: [0., 1.], sweep: PI }), flat()], "does not end on its arc"),
        (vec![with(Curve::Arc { center: [0., 0.], sweep: 0. }), flat()], "is not an arc"),
        (vec![with(Curve::Arc { center: [0., 0.], sweep: 3. * PI }), flat()], "is not an arc"),
        (vec![with(Curve::Arc { center: [0., 0.], sweep: f64::NAN }), flat()], "is not an arc"),
        (vec![with(Curve::Arc { center: [10., 0.], sweep: PI }), flat()], "is not an arc"),
        (vec![with(Curve::Line), flat()], "encloses no surface"),
    ] {
        let error = extrude(&profile(segments), 0., 1.).err().expect(expected);
        assert!(error.0.contains(expected), "{error} instead of {expected}");
    }
}

/// Box with its low corner at `low`.
fn block(low: [f64; 3], size: [f64; 3]) -> OpResult {
    let [x, y, z] = low;
    let corners = [[x, y], [x + size[0], y], [x + size[0], y + size[1]], [x, y + size[1]]];
    let segments = (0..4).map(|i| Segment::line(i.to_string(), corners[i], corners[(i + 1) % 4])).collect();
    extrude(&Profile { frame: Frame::from(Plane::XY), segments, holes: vec![] }, z, z + size[2]).unwrap()
}

/// Cylinder lying along Y from y = -10 to 10, centred at x = 0 and at this height.
fn lying_cylinder(z: f64, radius: f64) -> OpResult {
    extrude(&profile(vec![Segment::arc("rim", [radius, z], [0., z], TAU)]), -10., 10.).unwrap()
}

#[test]
fn contacts_are_told_apart() {
    let base = block([-20., -20., 0.], [40., 40., 10.]).shape;
    for (what, other, contact, volume) in [
        ("overlap", block([0., 0., 5.], [10., 10., 10.]).shape, Contact::Joined, 16_500.),
        ("inside", block([0., 0., 2.], [5., 5., 5.]).shape, Contact::Joined, 16_000.),
        ("face", block([0., 0., 10.], [10., 10., 10.]).shape, Contact::Joined, 17_000.),
        ("edge", block([20., 0., 10.], [10., 10., 10.]).shape, Contact::Edge, 0.),
        ("point", block([20., 20., 10.], [10., 10., 10.]).shape, Contact::Edge, 0.),
        ("apart", block([0., 0., 11.], [10., 10., 10.]).shape, Contact::Apart, 17_000.),
        ("line under a cylinder", lying_cylinder(15., 5.).shape, Contact::Edge, 0.),
        ("cylinder just above", lying_cylinder(15.01, 5.).shape, Contact::Apart, 16_000. + 500. * PI),
    ] {
        for (a, b) in [(&base, &other), (&other, &base)] {
            let (found, op) = a.fuse(b).unwrap();
            assert_eq!(found, contact, "{what}");
            if contact != Contact::Edge {
                close(op.shape.volume().unwrap(), volume);
                assert!(!op.history.contains(&FaceOrigin::Unknown), "{what}");
                assert!(op.shape.tessellate(0.05, 0.2).unwrap().is_watertight(), "{what}");
            }
        }
    }
}

#[test]
fn cut_and_common_number_the_second_shape_after_the_first() {
    let (a, b) = (block([0., 0., 0.], [10., 10., 10.]), block([5., 0., 0.], [10., 10., 10.]));
    let left = a.shape.cut(&b.shape).unwrap();
    close(left.shape.volume().unwrap(), 500.);
    // The new wall comes from the face x = 5 of the second box, which is its segment 3.
    face(&left, FaceOrigin::Kept(6 + face(&b, FaceOrigin::Segment(3))));
    close(a.shape.common(&b.shape).unwrap().shape.volume().unwrap(), 500.);
    let far = block([50., 0., 0.], [1., 1., 1.]);
    assert!(a.shape.common(&far.shape).is_err());
    assert!(a.shape.cut(&a.shape).is_err());
    let both = a.shape.group(&far.shape).unwrap();
    assert_eq!((both.solids().unwrap(), both.edges().unwrap().len()), (2, 24));
    // Two halves left hanging by an edge.
    let corner = block([10., 10., 0.], [10., 10., 10.]);
    let square = block([0., 0., 0.], [20., 20., 10.]);
    let rest = square.shape.cut(&a.shape).unwrap();
    assert!(rest.shape.cut(&corner.shape).is_err());
}

#[test]
fn revolution_volumes_and_history() {
    // XZ rectangle, x from 10 to 20, z from 0 to 5: a flat ring around Z.
    let corners = [[10., 0.], [20., 0.], [20., 5.], [10., 5.]];
    let ring = |turn: f64| {
        let mut points = corners.map(|[x, z]| [x * turn, z]);
        if turn < 0. {
            points.reverse();
        }
        profile((0..4).map(|i| Segment::line(i.to_string(), points[i], points[(i + 1) % 4])).collect())
    };
    let full = PI * (400. - 100.) * 5.;
    for (side, axis) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
        for part in [1., 0.25, 0.75] {
            let op = revolve(&ring(side), [0., 0.], [0., axis], TAU * part).unwrap();
            close(op.shape.volume().unwrap(), full * part);
            assert_eq!(op.history.len(), if part == 1. { 4 } else { 6 });
            assert!(!op.history.contains(&FaceOrigin::Unknown), "{side} {axis} {part}: {:?}", op.history);
            let mesh = op.shape.tessellate(0.05, 0.2).unwrap();
            assert!(mesh.is_watertight());
            assert!((mesh.volume() / (full * part) - 1.).abs() < 0.01, "{}", mesh.volume());
        }
    }
    // A quarter around +Z goes from +X to +Y, and starts on the sketch plane.
    let quarter = revolve(&ring(1.), [0., 0.], [0., 1.], TAU / 4.).unwrap();
    let [low, high] = quarter.shape.bounds().unwrap();
    assert!(low[0] > -1e-6 && low[1] > -1e-6 && high[1] > 19.99, "{low:?} {high:?}");
    let mesh = quarter.shape.tessellate(0.05, 0.2).unwrap();
    let start = face(&quarter, FaceOrigin::Start) as u32;
    let t = mesh.triangle_faces.iter().position(|f| *f == start).unwrap();
    assert!(mesh.triangles[t].iter().all(|p| mesh.positions[*p as usize][1].abs() < 1e-6));

    // Torus, and a sphere from a half disc whose flat side is on the axis.
    let torus = profile(vec![Segment::arc("rim", [25., 0.], [20., 0.], TAU)]);
    let op = revolve(&torus, [0., 0.], [0., 1.], TAU).unwrap();
    close(op.shape.volume().unwrap(), 2. * PI * PI * 20. * 25.);
    assert!(op.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
    let half_disc =
        profile(vec![Segment::arc("round", [0., -10.], [0., 0.], PI), Segment::line("axis", [0., 10.], [0., -10.])]);
    let op = revolve(&half_disc, [0., 0.], [0., 1.], TAU).unwrap();
    close(op.shape.volume().unwrap(), 4000. / 3. * PI);
    assert_eq!(op.history, [FaceOrigin::Segment(0)]);
    assert!(op.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
}

#[test]
fn impossible_revolutions_are_refused() {
    let disc = |x: f64| profile(vec![Segment::arc("rim", [x, 5.], [x, 0.], TAU)]);
    assert!(revolve(&disc(5.1), [0., 0.], [0., 1.], TAU).is_ok());
    // Only the furthest point of the circle is on the other side.
    let error = revolve(&disc(4.9), [0., 0.], [0., 1.], TAU).err().unwrap();
    assert!(error.0.contains("crosses the axis"), "{error}");
    for angle in [0., -1., 7., f64::NAN] {
        assert!(revolve(&disc(20.), [0., 0.], [0., 1.], angle).is_err());
    }
}

#[test]
fn first_wall_of_a_box_with_a_gap() {
    let walls = block([0., 0., 0.], [2., 10., 10.]).shape.group(&block([8., 0., 0.], [2., 10., 10.]).shape).unwrap();
    let tool = block([-5., 4., 4.], [50., 2., 2.]).shape;
    let [enter, exit] = walls.first_wall(&tool, [-5., 0., 0.], [1., 0., 0.]).unwrap().unwrap();
    assert!((enter - 5.).abs() < 1e-5 && (exit - 7.).abs() < 1e-5, "{enter} {exit}");
    let beside = block([-5., 40., 4.], [50., 2., 2.]).shape;
    assert_eq!(walls.first_wall(&beside, [-5., 0., 0.], [1., 0., 0.]).unwrap(), None);
}

#[test]
fn planes_look_outwards() {
    // Also after a cut, whose walls come from the reversed faces of the tool.
    let slot = block([10., 0., 40.], [10., 30., 10.]);
    let op = cuboid().shape.cut(&slot.shape).unwrap();
    let mut planes: Vec<_> = (0..op.history.len()).map(|f| op.shape.plane(f).unwrap().unwrap()).collect();
    planes.sort_by(|a, b| a[1].partial_cmp(&b[1]).unwrap());
    // Outward walls and slot walls along X: matter is between 0 and 10, then between 20 and 40.
    let along_x: Vec<_> = planes.iter().filter(|p| p[1][0].abs() > 0.5).map(|p| (p[0][0], p[1][0])).collect();
    for expected in [(0., -1.), (10., 1.), (20., -1.), (40., 1.)] {
        assert!(along_x.contains(&expected), "{expected:?} in {along_x:?}");
    }
    let round = lying_cylinder(0., 5.);
    assert_eq!(round.shape.plane(face(&round, FaceOrigin::Segment(0))).unwrap(), None);
    assert!(round.shape.plane(99).is_err());
}

#[test]
fn shell_leaves_even_walls_and_names_both_sides() {
    let op = cuboid();
    let end = face(&op, FaceOrigin::End);
    let cup = op.shape.shell(&[end], 2.).unwrap();
    close(cup.shape.volume().unwrap(), 60_000. - 36. * 26. * 48.);
    assert!(cup.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
    assert_eq!(cup.history.len(), 11, "{:?}", cup.history);
    for source in 0..6 {
        let [outside, outward] = cup.shape.plane(face(&cup, FaceOrigin::Kept(source))).unwrap().unwrap();
        assert_eq!(outward, op.shape.plane(source).unwrap().unwrap()[1]);
        if source != end {
            let [inside, inward] = cup.shape.plane(face(&cup, FaceOrigin::Face(source))).unwrap().unwrap();
            let gap: f64 = (0..3).map(|i| (outside[i] - inside[i]) * outward[i]).sum();
            assert!((gap - 2.).abs() < 1e-6 && (0..3).all(|i| (inward[i] + outward[i]).abs() < 1e-9));
        }
    }
    // Open at both ends: a tube.
    let tube = op.shape.shell(&[end, face(&op, FaceOrigin::Start)], 2.).unwrap();
    close(tube.shape.volume().unwrap(), 60_000. - 36. * 26. * 50.);
    // 30 mm wide: walls of 16 mm cross each other.
    for thickness in [15., 16., 24., 49., 200.] {
        assert!(op.shape.shell(&[end], thickness).is_err(), "{thickness}");
    }
}

#[test]
fn shell_of_a_rounded_box_and_of_an_l() {
    let quarter = PI / 2.;
    // 84 x 54 with corners of 4, as the enclosure of the study.
    let rounded = profile(vec![
        Segment::line("bottom", [-38., -27.], [38., -27.]),
        Segment::arc("c1", [38., -27.], [38., -23.], quarter),
        Segment::line("right", [42., -23.], [42., 23.]),
        Segment::arc("c2", [42., 23.], [38., 23.], quarter),
        Segment::line("top", [38., 27.], [-38., 27.]),
        Segment::arc("c3", [-38., 27.], [-38., 23.], quarter),
        Segment::line("left", [-42., 23.], [-42., -23.]),
        Segment::arc("c4", [-42., -23.], [-38., -23.], quarter),
    ]);
    let op = extrude(&rounded, 0., 32.).unwrap();
    let cup = op.shape.shell(&[face(&op, FaceOrigin::End)], 2.).unwrap();
    let area = |l: f64, w: f64, r: f64| l * w - (4. - PI) * r * r;
    close(cup.shape.volume().unwrap(), area(84., 54., 4.) * 32. - area(80., 50., 2.) * 30.);
    assert!(!cup.history.contains(&FaceOrigin::Unknown), "{:?}", cup.history);

    // An inside corner: walls stay 2 mm thick and meet at a sharp edge.
    let points = [[0., 0.], [40., 0.], [40., 15.], [15., 15.], [15., 40.], [0., 40.]];
    let l = profile((0..6).map(|i| Segment::line(i.to_string(), points[i], points[(i + 1) % 6])).collect());
    let op = extrude(&l, 0., 20.).unwrap();
    let cup = op.shape.shell(&[face(&op, FaceOrigin::End)], 2.).unwrap();
    close(cup.shape.volume().unwrap(), 975. * 20. - (36. * 11. + 11. * 25.) * 18.);
    assert!(!cup.history.contains(&FaceOrigin::Unknown), "{:?}", cup.history);
}

#[test]
fn a_merge_does_not_split_faces() {
    // The post starts in the plane of the bottom, and stands flush with one side.
    let base = block([0., 0., 0.], [40., 30., 10.]);
    let post = block([0., 10., 0.], [10., 10., 25.]);
    let (contact, op) = base.shape.fuse(&post.shape).unwrap();
    assert_eq!(contact, Contact::Joined);
    close(op.shape.volume().unwrap(), 12_000. + 1_500.);
    // The bottom stays whole; the flush side keeps two names, so two faces.
    let start = FaceOrigin::Kept(face(&base, FaceOrigin::Start));
    assert_eq!(op.history.iter().filter(|o| **o == start).count(), 1, "{:?}", op.history);
    let flush = FaceOrigin::Kept(6 + face(&post, FaceOrigin::Segment(3)));
    assert_eq!(op.history.iter().filter(|o| **o == flush).count(), 1, "{:?}", op.history);
    assert_eq!(op.history.len(), 6 + 5);
    assert!(!op.history.contains(&FaceOrigin::Unknown));
    assert!(op.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
}

#[test]
fn holes_in_a_profile() {
    let square = |low: f64, high: f64, turn: bool| {
        let mut points = [[low, low], [high, low], [high, high], [low, high]];
        if turn {
            points.reverse();
        }
        (0..4).map(|i| Segment::line(format!("{low}.{i}"), points[i], points[(i + 1) % 4])).collect::<Vec<_>>()
    };
    let round = |x: f64, sweep: f64| vec![Segment::arc("round", [x + 2., 40.], [x, 40.], sweep)];
    let with = |outer: Vec<Segment>, holes: Vec<Vec<Segment>>| Profile { holes, ..profile(outer) };
    // Contours may turn either way.
    for turn in [false, true] {
        for sweep in [TAU, -TAU] {
            let plate = with(square(10., 50., turn), vec![square(20., 30., !turn), round(40., sweep)]);
            let area = 1600. - 100. - 4. * PI;
            let op = extrude(&plate, -1., 4.).unwrap();
            close(op.shape.volume().unwrap(), area * 5.);
            assert_eq!(op.history.len(), 4 + 4 + 1 + 2);
            for i in 0..9 {
                face(&op, FaceOrigin::Segment(i));
            }
            assert!(op.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
            // Pappus, around the Z axis: the middle of the surface is not at 30.
            let moment = 1600. * 30. - 100. * 25. - 4. * PI * 40.;
            let op = revolve(&plate, [0., 0.], [0., 1.], TAU).unwrap();
            close(op.shape.volume().unwrap(), TAU * moment);
            assert!(!op.history.contains(&FaceOrigin::Unknown), "{:?}", op.history);
            assert!(op.shape.tessellate(0.05, 0.2).unwrap().is_watertight());
        }
    }
    assert!(extrude(&with(square(10., 50., false), vec![square(60., 70., false)]), 0., 1.).is_err());
    assert!(extrude(&with(square(10., 50., false), vec![square(40., 70., false)]), 0., 1.).is_err());
    assert!(extrude(&with(square(10., 50., false), vec![vec![]]), 0., 1.).is_err());
}
