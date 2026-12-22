//! Stable names: carried from one operation to the next by the kernel history, and looked up by the queries of the
//! text. A query that finds nothing or hesitates is an error, never a guess.

use oxcad_model::{Diagnostic, EdgeQuery, EdgeQueryKind, FaceName, FaceOrigin, FaceQuery, FaceRole, Profile, Span};
use std::collections::HashMap;

/// For each feature that joined matter, the names on both sides of each merge: what was there, what came.
pub(crate) type Merges = HashMap<String, Vec<[Vec<FaceName>; 2]>>;

/// Names of the faces of an operation's result. `before` and `edges` describe its input.
pub(crate) fn after(
    history: &[FaceOrigin],
    feature: &str,
    before: &[FaceName],
    edges: &[[usize; 2]],
    profile: Option<&Profile>,
) -> Vec<FaceName> {
    let role = |origin: &FaceOrigin| match *origin {
        FaceOrigin::Start => FaceRole::Start,
        FaceOrigin::End => FaceRole::End,
        FaceOrigin::Segment(i) => {
            let segment = profile.and_then(|p| p.contours().flatten().nth(i));
            segment.map_or(FaceRole::Unnamed, |s| FaceRole::Side(s.name.clone()))
        }
        FaceOrigin::Tool(i) => FaceRole::Bore(i),
        FaceOrigin::Face(i) => FaceRole::Inside(Box::new(before[i].clone())),
        FaceOrigin::Edge(i) => {
            let (a, b) = pair(before, edges[i]);
            FaceRole::Blend(Box::new(a), Box::new(b))
        }
        FaceOrigin::Kept(_) | FaceOrigin::Unknown => FaceRole::Unnamed,
    };
    history
        .iter()
        .map(|origin| match origin {
            FaceOrigin::Kept(i) => before[*i].clone(),
            _ => FaceName { feature: feature.to_string(), role: role(origin) },
        })
        .collect()
}

/// Names of the faces on both sides of an edge, always in the same order: the kernel may swap them from one rebuild to
/// the next.
fn pair(names: &[FaceName], edge: [usize; 2]) -> (FaceName, FaceName) {
    let [a, b] = edge.map(|f| names[f].clone());
    if a.to_string() <= b.to_string() { (a, b) } else { (b, a) }
}

/// The query that finds this edge and no other, if there is one.
pub(crate) fn edge_query(names: &[FaceName], edges: &[[usize; 2]], edge: usize) -> Option<EdgeQueryKind> {
    let (a, b) = pair(names, edges[edge]);
    let query = EdgeQuery { kind: EdgeQueryKind::Between(a, b), span: 0..0 };
    let found = find_edges(names, edges, std::slice::from_ref(&query), &Merges::new());
    (found == Ok(vec![edge])).then_some(query.kind)
}

pub(crate) fn find_face(names: &[FaceName], query: &FaceQuery) -> Result<usize, Diagnostic> {
    find(names, &query.name, &query.span)
}

fn find(names: &[FaceName], name: &FaceName, span: &Span) -> Result<usize, Diagnostic> {
    let mut found = names.iter().enumerate().filter(|(_, n)| *n == name && n.role != FaceRole::Unnamed).map(|(i, _)| i);
    match (found.next(), found.count()) {
        (Some(face), 0) => Ok(face),
        (Some(_), others) => Err(Diagnostic::new(
            "E0402",
            format!("`{name}` was split into {} faces: which one is meant is ambiguous", others + 1),
            span.clone(),
        )),
        (None, _) => {
            let mut known: Vec<_> = names.iter().filter(|n| n.feature == name.feature).map(|n| n.to_string()).collect();
            known.sort();
            known.dedup();
            let hint = if known.is_empty() {
                format!("no face comes from `{}` at this point of the part", name.feature)
            } else {
                format!("faces of `{}`: {}", name.feature, known.join(", "))
            };
            Err(Diagnostic::new("E0401", format!("there is no face `{name}`"), span.clone()).with_hint(hint))
        }
    }
}

/// Edges selected by all the queries together, without duplicates.
pub(crate) fn find_edges(
    names: &[FaceName],
    edges: &[[usize; 2]],
    queries: &[EdgeQuery],
    merges: &Merges,
) -> Result<Vec<usize>, Diagnostic> {
    // The seam of a cylinder has the same face on both sides: it is not an edge of the part.
    let real_edges = || (0..edges.len()).filter(|e| edges[*e][0] != edges[*e][1]);
    let mut found = Vec::new();
    for query in queries {
        let matching: Vec<usize> = match &query.kind {
            EdgeQueryKind::AllOf(name) => {
                let face = find(names, name, &query.span)?;
                real_edges().filter(|e| edges[*e].contains(&face)).collect()
            }
            EdgeQueryKind::Intersection(feature) => {
                let meet = |a: usize, b: usize| {
                    let mut merges = merges.get(feature).into_iter().flatten();
                    merges.any(|[old, new]| old.contains(&names[a]) && new.contains(&names[b]))
                };
                let shared: Vec<_> = real_edges()
                    .filter(|e| {
                        let [a, b] = edges[*e];
                        meet(a, b) || meet(b, a)
                    })
                    .collect();
                if shared.is_empty() {
                    let message = format!("`{feature}` has no edge where it meets the rest of the part");
                    return Err(Diagnostic::new("E0403", message, query.span.clone()));
                }
                shared
            }
            EdgeQueryKind::Between(a, b) => {
                let (fa, fb) = (find(names, a, &query.span)?, find(names, b, &query.span)?);
                let shared: Vec<_> = real_edges().filter(|e| edges[*e] == [fa, fb] || edges[*e] == [fb, fa]).collect();
                match shared.len() {
                    1 => shared,
                    0 => {
                        let message = format!("`{a}` and `{b}` do not touch along an edge");
                        return Err(Diagnostic::new("E0403", message, query.span.clone()));
                    }
                    n => {
                        let message = format!("`{a}` and `{b}` share {n} edges: which one is meant is ambiguous");
                        return Err(Diagnostic::new("E0404", message, query.span.clone()));
                    }
                }
            }
        };
        for edge in matching {
            if !found.contains(&edge) {
                found.push(edge);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxcad_model::{Cylinder, Frame, Plane, Segment};
    use oxcad_occt::{Shape, extrude};
    use std::f64::consts::{PI, TAU};

    fn side(segment: &str) -> FaceName {
        FaceName { feature: "base".into(), role: FaceRole::Side(segment.into()) }
    }

    fn between(a: &str, b: &str) -> [EdgeQuery; 1] {
        [EdgeQuery { kind: EdgeQueryKind::Between(side(a), side(b)), span: 0..0 }]
    }

    #[test]
    fn never_guesses() {
        let names = [side("a"), side("b"), side("c"), side("c"), side("d")];
        let edges = [[0, 1], [1, 2], [1, 3], [4, 0], [0, 4]];
        assert_eq!(find_edges(&names, &edges, &between("b", "a"), &Merges::new()), Ok(vec![0]));
        let code = |a, b| find_edges(&names, &edges, &between(a, b), &Merges::new()).unwrap_err().code;
        assert_eq!(code("a", "zzz"), "E0401");
        assert_eq!(code("b", "c"), "E0402");
        assert_eq!(code("b", "d"), "E0403");
        assert_eq!(code("a", "d"), "E0404");
    }

    #[test]
    fn ambiguous_edges_have_no_query() {
        let names = [side("b"), side("a"), side("c"), side("c")];
        let edges = [[0, 1], [0, 2], [1, 3], [1, 1]];
        assert_eq!(edge_query(&names, &edges, 0).unwrap().to_string(), "edge_between(base.side(a), base.side(b))");
        for edge in 1..4 {
            assert_eq!(edge_query(&names, &edges, edge), None);
        }
    }

    /// Curved faces keep their name through the operations that trim them.
    #[test]
    fn curved_faces_keep_their_name() {
        let disc = vec![Segment::arc("rim", [10., 0.], [0., 0.], TAU)];
        let slot = vec![
            Segment::line("bottom", [0., -10.], [40., -10.]),
            Segment::arc("rim", [40., -10.], [40., 0.], PI),
            Segment::line("top", [40., 10.], [0., 10.]),
            Segment::arc("tail", [0., 10.], [0., 0.], PI),
        ];
        // Distance of every point of the face to the axis of the round end.
        let on_cylinder = |shape: &Shape, names: &[FaceName], name: &str, x: f32, radius: f32| {
            let mesh = shape.tessellate(0.05, 0.2).unwrap();
            assert!(mesh.is_watertight());
            let found: Vec<_> = (0..names.len()).filter(|i| names[*i].to_string() == name).collect();
            let [face] = found[..] else { panic!("{name} found {} times", found.len()) };
            let points = (0..mesh.triangles.len())
                .filter(|t| mesh.triangle_faces[*t] as usize == face)
                .flat_map(|t| mesh.triangles[t].map(|p| mesh.positions[p as usize]));
            for p in points {
                assert!(((p[0] - x).hypot(p[1]) - radius).abs() < 1e-3, "{name}: {p:?}");
            }
        };
        for (segments, x) in [(disc, 0.), (slot, 40.)] {
            let profile = Profile { frame: Frame::from(Plane::XY), segments, holes: vec![] };
            let op = extrude(&profile, 0., 20.).unwrap();
            let names = after(&op.history, "base", &[], &[], Some(&profile));
            on_cylinder(&op.shape, &names, "base.side(rim)", x, 10.);

            let hole = Cylinder { base: [x.into(), 0., 20.], direction: [0., 0., -1.], radius: 3., height: 50. };
            let op = op.shape.drill(&[hole]).unwrap();
            let names = after(&op.history, "hole1", &names, &[], None);
            on_cylinder(&op.shape, &names, "base.side(rim)", x, 10.);
            on_cylinder(&op.shape, &names, "hole1.bore[0]", x, 3.);

            let rim = FaceName { feature: "base".into(), role: FaceRole::Side("rim".into()) };
            let end = FaceName { feature: "base".into(), role: FaceRole::End };
            let query = EdgeQuery { kind: EdgeQueryKind::Between(rim, end), span: 0..0 };
            let edges = op.shape.edges().unwrap();
            let selected = find_edges(&names, &edges, &[query], &Merges::new()).unwrap();
            let op = op.shape.fillet(&selected, 1.).unwrap();
            let names = after(&op.history, "round", &names, &edges, None);
            on_cylinder(&op.shape, &names, "base.side(rim)", x, 10.);
            on_cylinder(&op.shape, &names, "hole1.bore[0]", x, 3.);
            let blend = "round.face(edge_between(base.end, base.side(rim)))";
            assert_eq!(names.iter().filter(|n| n.to_string() == blend).count(), 1);
        }
    }
}
