use oxcad_model::{Cylinder, FaceOrigin, Frame, Plane, Profile, Segment};
use oxcad_occt::{OpResult, extrude};
use std::f64::consts::PI;

/// 40 x 30 x 50 box, faces from the segments: 0 is y=0, 1 is x=40, 2 is y=30, 3 is x=0.
fn cuboid() -> OpResult {
    let corners = [[0., 0.], [40., 0.], [40., 30.], [0., 30.]];
    let segments =
        (0..4).map(|i| Segment { name: i.to_string(), start: corners[i], end: corners[(i + 1) % 4] }).collect();
    extrude(&Profile { frame: Frame::from(Plane::XY), segments }, 0., 50.).unwrap()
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
    let segments =
        (0..4).map(|i| Segment { name: i.to_string(), start: corners[i], end: corners[(i + 1) % 4] }).collect();
    let op = extrude(&Profile { frame: Frame::from(Plane::XY), segments }, 0., 50.).unwrap();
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
