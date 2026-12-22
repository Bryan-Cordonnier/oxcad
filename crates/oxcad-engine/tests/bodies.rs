//! Several bodies in a part: automatic merge, `body:` and `combine`.

mod common;
use common::*;

const PLATE: [f64; 4] = [0., 0., 40., 30.]; // 40 x 30 x 10 = 12 000

fn plate() -> String {
    block("plate", PLATE, 10., "")
}

#[test]
fn an_extrusion_merges_with_what_it_touches() {
    // Overlap: 10 x 10 x 20 with 10 of its height inside the plate.
    let b = built(&(plate() + &block("post", [5., 5., 15., 15.], 20., "")));
    close(b.report.volume, 13_000.);
    assert_eq!((b.report.bodies.clone(), b.report.pieces), (vec!["plate".to_string()], 1));
    assert_middle(&b, "post.end", [10., 10., 20.]);
    assert_middle(&b, "plate.side(right)", [40., 15., 5.]);
    // Shared face only: beside the plate.
    let b = built(&(plate() + &block("ear", [40., 0., 50., 10.], 10., "")));
    close(b.report.volume, 13_000.);
    assert_eq!(b.report.pieces, 1);
    // Bridge between two bodies apart: everything becomes the first one.
    let far = block("far", [60., 0., 70., 30.], 10., "");
    let apart = built(&(plate() + &far));
    assert_eq!((apart.report.bodies.len(), apart.report.pieces), (2, 2));
    assert!(apart.report.to_string().contains("warning: not a single piece yet: 2 bodies (plate, far)"));
    let b = built(&(plate() + &far + &block("bridge", [30., 10., 65., 20.], 5., "")));
    close(b.report.volume, 12_000. + 3_000. + 20. * 10. * 5.);
    assert_eq!((b.report.bodies.clone(), b.report.pieces), (vec!["plate".to_string()], 1));
    assert_middle(&b, "far.side(right)", [70., 15., 5.]);
}

#[test]
fn bodies_apart_are_meshed_named_and_picked_together() {
    let b = built(&(plate() + &block("far", [60., 0., 70., 30.], 10., "")));
    close(b.mesh.volume(), 15_000.);
    let total: usize = b.bodies.iter().map(|x| x.triangles.len()).sum();
    assert_eq!((b.bodies[1].name.as_str(), total), ("far", b.mesh.triangles.len()));
    assert_middle(&b, "far.side(left)", [60., 15., 5.]);
    assert_eq!((b.edges.len(), b.mesh.edge_lines.len()), (24, 24));
    let edge = b.edges.iter().rposition(|_| true).unwrap();
    assert!(b.edge_query(edge).unwrap().to_string().contains("far."));
    assert!(b.mesh.edge_lines[edge].iter().all(|p| b.mesh.positions[*p as usize][0] >= 60.));
    // A fillet finds the body of each edge.
    let both = "chamfer c { edges: plate.edges(end) + far.edges(end), distance: 1 }\n";
    let b = built(&(plate() + &block("far", [60., 0., 70., 30.], 10., "") + both));
    let ring = |l: f64, w: f64| (l + w) - 4. / 3.; // 1 mm chamfer around an l x w rectangle
    close(b.report.volume, 15_000. - ring(40., 30.) - ring(10., 30.));
}

#[test]
fn edge_and_point_contacts_are_refused() {
    for sides in [[40., 30., 50., 40.], [40., -10., 50., 0.]] {
        let error = fails(&(plate() + &block("bad", sides, 10., "")), "E0412", "extrude bad");
        assert!(error.contains("`bad` and body `plate` touch only along an edge or at a point"), "{error}");
        assert!(error.contains("hint: move one of them"), "{error}");
        // Kept apart on purpose, then merged.
        let parts = plate() + &block("bad", sides, 10., ", body: new");
        assert_eq!(built(&parts).report.pieces, 2);
        fails(&(parts + "combine c { op: union, target: plate, tools: [bad] }"), "E0412", "bad");
    }
}

#[test]
fn body_field() {
    let post = |body: &str| plate() + &block("post", [5., 5., 15., 15.], 20., &format!(", body: {body}"));
    assert_eq!(built(&post("new")).report.bodies, ["plate", "post"]);
    assert_eq!(built(&post("new \"peg\"")).report.bodies, ["plate", "peg"]);
    assert_eq!(built(&post("auto")).report.bodies, ["plate"]);
    assert_eq!(built(&post("plate")).report.bodies, ["plate"]);
    fails(&post("other"), "E0410", "other");
    fails(&post("new \"plate\""), "E0106", "extrude post");
    let far = plate() + &block("far", [60., 0., 70., 30.], 10., ", body: plate");
    fails(&far, "E0411", "plate");
}

#[test]
fn union_subtract_intersect() {
    let two = plate() + &block("post", [5., 5., 15., 15.], 20., ", body: new");
    for (op, volume, name, at) in [
        ("union", 13_000., "post.end", [10., 10., 20.]),
        ("subtract", 11_000., "post.side(left)", [5., 10., 5.]),
        ("intersect", 1_000., "post.side(left)", [5., 10., 5.]),
    ] {
        let b = built(&(two.clone() + &format!("combine c {{ op: {op}, target: plate, tools: [post] }}")));
        close(b.report.volume, volume);
        assert_eq!(b.report.bodies, ["plate"]);
        assert_middle(&b, name, at);
    }
    let combine = |op: &str, target: &str, tool: &str| {
        two.clone()
            + &block("far", [60., 0., 70., 30.], 10., "")
            + &format!("combine c {{ op: {op}, target: {target}, tools: [{tool}] }}")
    };
    fails(&combine("union", "plate", "far"), "E0411", "plate");
    fails(&combine("subtract", "plate", "far"), "E0502", "far");
    fails(&combine("intersect", "plate", "far"), "E0411", "far");
    fails(&combine("union", "plate", "nope"), "E0410", "nope");
    fails(&combine("union", "nope", "far"), "E0410", "nope");
    fails(&combine("union", "far", "far"), "E0410", "far");
    fails("combine c { op: union, target: a, tools: [b] }", "E0503", "combine c");
}

#[test]
fn edges_where_bodies_meet() {
    let post = plate() + &block("post", [5., 5., 15., 15.], 20., "");
    let chamfer = "chamfer foot { edges: intersection_edges(post), distance: 2 }\n";
    let b = built(&(post.clone() + chamfer));
    // A 2 mm chamfer added around the foot of a 10 x 10 post.
    close(b.report.volume, 13_000. + 40. * 2. + 4. / 3. * 8.);
    // Same edges when the merge is a `combine` with two tools.
    let two = plate()
        + &block("p1", [5., 5., 15., 15.], 20., ", body: new")
        + &block("p2", [25., 5., 35., 15.], 20., ", body: new")
        + "combine all { op: union, target: plate, tools: [p1, p2] }\n"
        + "chamfer foot { edges: intersection_edges(all), distance: 2 }\n";
    close(built(&two).report.volume, 14_000. + 2. * (80. + 32. / 3.));
    fails(
        &(plate() + "chamfer c { edges: intersection_edges(plate), distance: 1 }"),
        "E0403",
        "intersection_edges(plate)",
    );
}
