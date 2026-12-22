//! Stable names: carried from one operation to the next by the kernel history, and looked up by the queries of the
//! text. A query that finds nothing or hesitates is an error, never a guess.

use oxcad_model::{Diagnostic, EdgeQuery, EdgeQueryKind, FaceName, FaceOrigin, FaceQuery, FaceRole, Profile, Span};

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
        FaceOrigin::Segment(i) => profile.map_or(FaceRole::Unnamed, |p| FaceRole::Side(p.segments[i].name.clone())),
        FaceOrigin::Tool(i) => FaceRole::Bore(i),
        FaceOrigin::Edge(i) => {
            let [a, b] = edges[i].map(|f| Box::new(before[f].clone()));
            FaceRole::Blend(a, b)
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

pub(crate) fn find_face(names: &[FaceName], query: &FaceQuery) -> Result<usize, Diagnostic> {
    find(names, &query.name, &query.span)
}

fn find(names: &[FaceName], name: &FaceName, span: &Span) -> Result<usize, Diagnostic> {
    let mut found = names.iter().enumerate().filter(|(_, n)| *n == name).map(|(i, _)| i);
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
) -> Result<Vec<usize>, Diagnostic> {
    let mut found = Vec::new();
    for query in queries {
        let matching: Vec<usize> = match &query.kind {
            EdgeQueryKind::AllOf(name) => {
                let face = find(names, name, &query.span)?;
                (0..edges.len()).filter(|e| edges[*e].contains(&face)).collect()
            }
            EdgeQueryKind::Between(a, b) => {
                let (fa, fb) = (find(names, a, &query.span)?, find(names, b, &query.span)?);
                let shared: Vec<_> =
                    (0..edges.len()).filter(|e| edges[*e] == [fa, fb] || edges[*e] == [fb, fa]).collect();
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
        assert_eq!(find_edges(&names, &edges, &between("b", "a")), Ok(vec![0]));
        let code = |a, b| find_edges(&names, &edges, &between(a, b)).unwrap_err().code;
        assert_eq!(code("a", "zzz"), "E0401");
        assert_eq!(code("b", "c"), "E0402");
        assert_eq!(code("b", "d"), "E0403");
        assert_eq!(code("a", "d"), "E0404");
    }
}
