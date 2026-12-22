//! Everything the screen says about a part, in words. No internal name, reference or error code gets out of here:
//! kernel and engine messages are never shown, only translated from their code.

use oxcad_engine::SketchReport;
use oxcad_lang::{SyntaxKind, SyntaxNode, parse};
use oxcad_model::*;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    pub fn t(self, fr: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Fr => fr,
            Lang::En => en,
        }
    }

    pub fn number(self, value: f64) -> String {
        self.rounded(value, 1e4)
    }

    /// Two decimals, for volumes and masses.
    pub fn short_number(self, value: f64) -> String {
        self.rounded(value, 1e2)
    }

    fn rounded(self, value: f64, steps: f64) -> String {
        // Adding 0 turns -0 into 0.
        let text = format!("{}", (value * steps).round() / steps + 0.);
        if self == Lang::Fr { text.replace('.', ",") } else { text }
    }
}

/// Reads what the user typed, with a comma or a point.
pub fn typed_number(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches("mm").trim_end_matches('°').trim_end().replace(',', ".");
    text.parse().ok().filter(|v: &f64| v.is_finite())
}

/// What each internal name of one text is called on the screen.
pub struct Names {
    features: HashMap<String, (&'static str, &'static str, usize)>,
    /// (extrusion, curve) to the rank of the side.
    sides: HashMap<(String, String), usize>,
    /// Name given to a body, to the feature that creates it.
    bodies: HashMap<String, String>,
    /// Internal name, then the comment that follows the value, if any.
    params: Vec<(String, Option<String>)>,
}

impl Names {
    pub fn new(text: &str, part: &Part) -> Self {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut features = HashMap::new();
        let mut sides = HashMap::new();
        let mut bodies = HashMap::new();
        for feature in &part.features {
            let (fr, en) = kind(&feature.kind);
            let count = counts.entry(en).or_default();
            *count += 1;
            features.insert(feature.name.clone(), (fr, en, *count));
            let (profile, body) = match &feature.kind {
                FeatureKind::Extrude(e) => (Some(&e.profile), Some(&e.body)),
                FeatureKind::Revolve(r) => (Some(&r.profile.name), Some(&r.body)),
                FeatureKind::Cut(c) => (Some(&c.profile.name), None),
                _ => (None, None),
            };
            if let Some(BodyChoice::New(Some(body))) = body {
                bodies.insert(body.clone(), feature.name.clone());
            }
            if let Some(FeatureKind::Sketch(sketch)) =
                profile.and_then(|p| part.features.iter().find(|f| f.name == *p)).map(|f| &f.kind)
            {
                let curves = sketch.curves.iter().filter(|c| !c.construction).map(|c| c.name.clone());
                let around = ["bottom", "right", "top", "left", "corner1", "corner2", "corner3", "corner4"];
                let rects = sketch.rects.iter().flat_map(|r| around.map(|side| format!("{}.{side}", r.name)));
                for (i, curve) in curves.chain(rects).enumerate() {
                    sides.insert((feature.name.clone(), curve), i + 1);
                }
            }
        }
        let root = parse(text).root;
        // A parameter of another part is not written here: no comment to read.
        let comment = |p: &Param| comment_after(&root, &p.value.span).filter(|_| !is_from_elsewhere(&p.name));
        let params = part.params.iter().map(|p| (p.name.clone(), comment(p))).collect();
        Self { features, sides, bodies, params }
    }

    /// "Congé 1"
    pub fn feature(&self, lang: Lang, name: &str) -> String {
        match self.features.get(name) {
            Some((fr, en, rank)) => format!("{} {rank}", lang.t(fr, en)),
            None => lang.t("une fonction absente", "a missing feature").into(),
        }
    }

    /// "Morceau de Extrusion 1"
    pub fn body(&self, lang: Lang, name: &str) -> String {
        let feature = self.bodies.get(name).map_or(name, String::as_str);
        format!("{} {}", lang.t("Morceau de", "Body of"), self.feature(lang, feature))
    }

    // shortcut: the comment is the only human name a parameter has, use a real one when the language gets it.
    pub fn param(&self, lang: Lang, name: &str) -> String {
        match self.params.iter().position(|p| p.0 == name) {
            Some(i) => {
                self.params[i].1.clone().unwrap_or_else(|| format!("{} {}", lang.t("Paramètre", "Parameter"), i + 1))
            }
            None => lang.t("un paramètre absent", "a missing parameter").into(),
        }
    }

    pub fn face(&self, lang: Lang, face: &FaceName) -> String {
        let of = self.feature(lang, &face.feature);
        let rank = |curve: &String| self.sides.get(&(face.feature.clone(), curve.clone()));
        match (&face.role, lang) {
            (FaceRole::Start, Lang::Fr) => format!("Face de début de {of}"),
            (FaceRole::Start, Lang::En) => format!("Start face of {of}"),
            (FaceRole::End, Lang::Fr) => format!("Face de fin de {of}"),
            (FaceRole::End, Lang::En) => format!("End face of {of}"),
            (FaceRole::Side(curve), _) => match (rank(curve), lang) {
                (Some(n), Lang::Fr) => format!("Face latérale {n} de {of}"),
                (Some(n), Lang::En) => format!("Side face {n} of {of}"),
                (None, Lang::Fr) => format!("Face latérale de {of}"),
                (None, Lang::En) => format!("Side face of {of}"),
            },
            (FaceRole::Bore(i), Lang::Fr) => format!("Perçage {} de {of}", i + 1),
            (FaceRole::Bore(i), Lang::En) => format!("Bore {} of {of}", i + 1),
            (FaceRole::Floor(i), Lang::Fr) => format!("Fond du trou {} de {of}", i + 1),
            (FaceRole::Floor(i), Lang::En) => format!("Bottom of hole {} of {of}", i + 1),
            (FaceRole::Inside(face), Lang::Fr) => format!("{of}, derrière {}", self.face(lang, face)),
            (FaceRole::Inside(face), Lang::En) => format!("{of}, behind {}", self.face(lang, face)),
            (FaceRole::Blend(a, b), Lang::Fr) => {
                format!("{of}, entre {} et {}", self.face(lang, a), self.face(lang, b))
            }
            (FaceRole::Blend(a, b), Lang::En) => {
                format!("{of}, between {} and {}", self.face(lang, a), self.face(lang, b))
            }
            (FaceRole::Unnamed, _) => lang.t("Face sans nom", "Face without a name").into(),
        }
    }

    pub fn edge(&self, lang: Lang, edge: &EdgeQueryKind) -> String {
        match (edge, lang) {
            (EdgeQueryKind::Between(a, b), Lang::Fr) => {
                format!("Arête entre {} et {}", self.face(lang, a), self.face(lang, b))
            }
            (EdgeQueryKind::Between(a, b), Lang::En) => {
                format!("Edge between {} and {}", self.face(lang, a), self.face(lang, b))
            }
            (EdgeQueryKind::Intersection(name), Lang::Fr) => {
                format!("Contour du contact de {}", self.feature(lang, name))
            }
            (EdgeQueryKind::Intersection(name), Lang::En) => {
                format!("Around the contact of {}", self.feature(lang, name))
            }
            (EdgeQueryKind::AllOf(face), Lang::Fr) => format!("Tour de {}", self.face(lang, face)),
            (EdgeQueryKind::AllOf(face), Lang::En) => format!("All around {}", self.face(lang, face)),
        }
    }

    /// "Rayon intérieur + Épaisseur"
    pub fn calculation(&self, lang: Lang, expr: &Expr) -> String {
        self.operand(lang, expr, 0)
    }

    /// `above` is the strength of the operator around: a weaker one inside needs parentheses.
    fn operand(&self, lang: Lang, expr: &Expr, above: u8) -> String {
        let (text, strength) = match &expr.kind {
            ExprKind::Number(value) => (lang.number(*value), 9),
            ExprKind::Param(name) => (self.param(lang, name), 9),
            ExprKind::Neg(value) => (format!("-{}", self.operand(lang, value, 4)), 3),
            ExprKind::Binary(op, left, right) => {
                let (sign, strength) = match op {
                    BinaryOp::Add => ("+", 1),
                    BinaryOp::Sub => ("-", 1),
                    BinaryOp::Mul => ("×", 2),
                    BinaryOp::Div => ("÷", 2),
                };
                let (left, right) = (self.operand(lang, left, strength), self.operand(lang, right, strength + 1));
                (format!("{left} {sign} {right}"), strength)
            }
        };
        if strength < above { format!("({text})") } else { text }
    }
}

/// `box.wall`: comes from another part, never changed from here.
pub fn is_from_elsewhere(param: &str) -> bool {
    param.contains('.')
}

/// What a sketch still needs, or has too much of.
pub fn sketch_state(lang: Lang, sketch: &SketchReport) -> String {
    let missing = match (sketch.freedom, lang) {
        (0, _) => lang.t("Il ne manque aucune cote.", "No dimension is missing.").to_string(),
        (1, Lang::Fr) => "Il manque 1 cote.".into(),
        (n, Lang::Fr) => format!("Il manque {n} cotes."),
        (1, Lang::En) => "1 dimension is missing.".into(),
        (n, Lang::En) => format!("{n} dimensions are missing."),
    };
    let extra = match (sketch.redundant.len(), lang) {
        (0, _) => String::new(),
        (1, Lang::Fr) => " 1 indication est en trop, sans gravité.".into(),
        (n, Lang::Fr) => format!(" {n} indications sont en trop, sans gravité."),
        (1, Lang::En) => " 1 indication is not needed, which is harmless.".into(),
        (n, Lang::En) => format!(" {n} indications are not needed, which is harmless."),
    };
    missing + &extra
}

/// The value of a constraint that has one, and what it measures. Lengths are in mm, the angle in degrees.
pub fn dimension(constraint: &ConstraintKind) -> Option<(&Expr, &'static str, &'static str)> {
    match constraint {
        ConstraintKind::Distance { value, .. } | ConstraintKind::LineDistance { value, .. } => {
            Some((value, "Distance", "Distance"))
        }
        ConstraintKind::Length { value, .. } => Some((value, "Longueur", "Length")),
        ConstraintKind::Radius { value, .. } => Some((value, "Rayon", "Radius")),
        ConstraintKind::Diameter { value, .. } => Some((value, "Diamètre", "Diameter")),
        ConstraintKind::Angle { value, .. } => Some((value, "Angle", "Angle")),
        _ => None,
    }
}

fn kind(kind: &FeatureKind) -> (&'static str, &'static str) {
    match kind {
        FeatureKind::Sketch(_) => ("Esquisse", "Sketch"),
        FeatureKind::Extrude(_) => ("Extrusion", "Extrusion"),
        FeatureKind::Fillet { .. } => ("Congé", "Fillet"),
        FeatureKind::Chamfer { .. } => ("Chanfrein", "Chamfer"),
        FeatureKind::Hole(_) => ("Trous", "Holes"),
        FeatureKind::Cut(_) => ("Enlèvement", "Cut"),
        FeatureKind::Revolve(_) => ("Révolution", "Revolution"),
        FeatureKind::Shell(_) => ("Coque", "Shell"),
        FeatureKind::Combine(c) => match c.op {
            CombineOp::Union => ("Fusionner", "Merge"),
            CombineOp::Subtract => ("Creuser", "Hollow out"),
            CombineOp::Intersect => ("Garder le commun", "Keep the common part"),
        },
    }
}

/// The comment at the end of the line of a value, with a capital.
fn comment_after(root: &SyntaxNode, value: &Span) -> Option<String> {
    let mut after = root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .skip_while(|t| usize::from(t.text_range().start()) < value.end);
    let comment = match after.next()? {
        t if t.kind() == SyntaxKind::Whitespace && !t.text().contains('\n') => after.next()?,
        t => t,
    };
    let text = comment.text().strip_prefix("//").filter(|_| comment.kind() == SyntaxKind::Comment)?;
    // The explanation after a colon is too long for a label. A comment with a calculation in it is no name.
    let text = text.split(':').next()?.trim();
    if text.contains(['_', '+', '*', '=', '`']) {
        return None;
    }
    let first = text.chars().next()?;
    Some(first.to_uppercase().chain(text.chars().skip(1)).collect())
}

/// Name of the block (`params` for the parameters) where the text is wrong.
pub fn block_at(text: &str, at: usize) -> Option<String> {
    let block = parse(text).root.first_child()?.children().find(|b| {
        let range = b.text_range();
        b.kind() == SyntaxKind::Block && (usize::from(range.start())..usize::from(range.end())).contains(&at)
    })?;
    let mut words =
        block.children_with_tokens().filter_map(|e| e.into_token()).filter(|t| t.kind() == SyntaxKind::Ident);
    let first = words.next()?.text().to_string();
    if first == "params" { Some(first) } else { Some(words.next()?.text().to_string()) }
}

/// Why a text could not be read or rebuilt. `part` is what this text means, when it could be read.
pub fn error(lang: Lang, text: &str, part: Option<&Part>, error: &Diagnostic) -> String {
    let what = dimension_error(lang, text, part, error).unwrap_or_else(|| match (error.code, error.limit) {
        ("E0203", Some(limit)) => too_far(lang, text, part, limit),
        _ => reason(lang, error.code).to_string(),
    });
    let colon = lang.t(" : ", ": ");
    let block = block_at(text, error.span.start);
    match (part, block.as_deref()) {
        (Some(_), Some("params")) => format!("{}{colon}{what}", lang.t("Paramètres", "Parameters")),
        (Some(part), Some(name)) => format!("{}{colon}{what}", Names::new(text, part).feature(lang, name)),
        _ => what,
    }
}

/// Something is out of reach, with the parameter that puts it there when one is too large by itself.
fn too_far(lang: Lang, text: &str, part: Option<&Part>, limit: f64) -> String {
    let most = lang.number(limit);
    let rule = match lang {
        Lang::Fr => format!("tout doit rester à moins de {most} mm de l'origine."),
        Lang::En => format!("everything must stay within {most} mm of the origin."),
    };
    let large = part.and_then(|part| {
        let values = Values::new(&part.params).ok()?;
        let value = |p: &Param| values.eval(&p.value).ok().filter(|v| v.abs() > limit);
        let (param, value) = part.params.iter().find_map(|p| Some((p, value(p)?)))?;
        Some((Names::new(text, part).param(lang, &param.name), lang.number(value)))
    });
    match (large, lang) {
        (Some((name, value)), Lang::Fr) => format!("« {name} » vaut {value} mm, c'est trop : {rule}"),
        (Some((name, value)), Lang::En) => format!("“{name}” is {value} mm, too much: {rule}"),
        (None, _) => rule,
    }
}

/// What was typed in a field that wants a number.
pub fn not_a_number(lang: Lang, typed: &str) -> String {
    match (typed.trim(), lang) {
        ("", Lang::Fr) => "Il faut un nombre.".into(),
        ("", Lang::En) => "A number is needed.".into(),
        (typed, Lang::Fr) => format!("« {typed} » n'est pas un nombre."),
        (typed, Lang::En) => format!("“{typed}” is not a number."),
    }
}

/// What a value of the part measures.
enum Measure {
    Length,
    Angle,
    /// Corner radius of a rectangle: at most half of its smaller side.
    Corner(f64),
}

/// The wrong dimension, its value and what is accepted.
fn dimension_error(lang: Lang, text: &str, part: Option<&Part>, error: &Diagnostic) -> Option<String> {
    if !["E0203", "E0505", "E0506"].contains(&error.code) {
        return None;
    }
    let part = part?;
    let values = Values::new(&part.params).ok()?;
    let (expr, measure) = written_at(part, &values, &error.span)?;
    let value = values.eval(expr).ok()?;
    let unit = if matches!(measure, Measure::Angle) { "°" } else { " mm" };
    let shown = |v: f64| format!("{}{unit}", lang.number(v));
    let given = shown(value);
    let given = match &expr.kind {
        ExprKind::Param(name) => {
            let name = Names::new(text, part).param(lang, name);
            format!("{given} (« {name} »)")
        }
        _ => given,
    };
    let limit = error.limit;
    // Within the limit, this value is not what is wrong: the place of the drawing is.
    if error.code == "E0203" && value > 0. && limit.is_some_and(|l| value < l) {
        return None;
    }
    Some(match (error.code, measure) {
        ("E0505", _) => {
            let largest = shown(limit?);
            match lang {
                Lang::Fr => format!("{given}, c'est trop grand pour ces arêtes : au plus {largest}."),
                Lang::En => format!("{given} is too large for these edges: at most {largest}."),
            }
        }
        ("E0506", _) => {
            let largest = shown(limit?);
            match lang {
                Lang::Fr => format!("{given} d'épaisseur, c'est trop : au plus {largest}."),
                Lang::En => format!("a thickness of {given} is too much: at most {largest}."),
            }
        }
        (_, Measure::Corner(most)) => {
            let most = shown(most);
            match lang {
                Lang::Fr => format!("{given} : le rayon des coins va de 0 à {most}, la moitié du petit côté."),
                Lang::En => format!("{given}: the corner radius goes from 0 to {most}, half of the smaller side."),
            }
        }
        (_, measure) => match limit.filter(|l| value.abs() >= *l) {
            // An angle of a sketch stops before the half turn, a revolution may make the full one.
            Some(limit) if matches!(measure, Measure::Angle) && limit < 360. => match lang {
                Lang::Fr => format!("{given} : l'angle doit rester plus petit que {}.", shown(limit)),
                Lang::En => format!("{given}: the angle must stay smaller than {}.", shown(limit)),
            },
            Some(limit) => match lang {
                Lang::Fr => format!("{given} : c'est au plus {}.", shown(limit)),
                Lang::En => format!("{given}: it is at most {}.", shown(limit)),
            },
            None => match lang {
                Lang::Fr => format!("{given} : la cote doit être plus grande que 0."),
                Lang::En => format!("{given}: the dimension must be greater than 0."),
            },
        },
    })
}

/// The value written where the error is.
fn written_at<'a>(part: &'a Part, values: &Values, span: &Span) -> Option<(&'a Expr, Measure)> {
    let mut all: Vec<(&Expr, Measure)> = Vec::new();
    for feature in &part.features {
        match &feature.kind {
            FeatureKind::Sketch(sketch) => {
                let mut plane = &sketch.plane;
                while let SketchPlane::Offset(from, distance) = plane {
                    all.push((distance, Measure::Length));
                    plane = from;
                }
                all.extend(sketch.points.iter().flat_map(|p| &p.at).map(|v| (v, Measure::Length)));
                for curve in &sketch.curves {
                    if let SketchCurveKind::Circle { radius, fixed, .. } = &curve.kind {
                        // The language reads `diameter: d` as the radius `d / 2`: the number written is the diameter.
                        let radius = match &radius.kind {
                            ExprKind::Binary(_, diameter, _) if *fixed => &**diameter,
                            _ => radius,
                        };
                        // A circle without size is reported on its whole statement.
                        if curve.span == *span {
                            return Some((radius, Measure::Length));
                        }
                        all.push((radius, Measure::Length));
                    }
                }
                for rect in &sketch.rects {
                    all.extend(rect.center.iter().chain(&rect.size).map(|v| (v, Measure::Length)));
                    if let Some(radius) = &rect.corner_radius {
                        let [w, h] = rect.size.each_ref().map(|v| values.eval(v).unwrap_or(0.));
                        all.push((radius, Measure::Corner(w.min(h) / 2.)));
                    }
                }
                for constraint in &sketch.constraints {
                    if let Some((value, ..)) = dimension(&constraint.kind) {
                        let angle = matches!(constraint.kind, ConstraintKind::Angle { .. });
                        all.push((value, if angle { Measure::Angle } else { Measure::Length }));
                    }
                }
            }
            FeatureKind::Extrude(Extrude { extent: Extent::Distance(v), .. })
            | FeatureKind::Cut(Cut { depth: CutDepth::Distance(v), .. })
            | FeatureKind::Fillet { radius: v, .. }
            | FeatureKind::Chamfer { distance: v, .. } => all.push((v, Measure::Length)),
            FeatureKind::Revolve(r) => all.extend(r.angle.as_ref().map(|v| (v, Measure::Angle))),
            FeatureKind::Shell(shell) => all.push((&shell.thickness, Measure::Length)),
            FeatureKind::Hole(hole) => {
                all.extend(hole.depth.as_ref().map(|v| (v, Measure::Length)));
                if let HolePositions::Points(at) = &hole.at {
                    all.extend(at.iter().flatten().map(|v| (v, Measure::Length)));
                }
            }
            _ => {}
        }
    }
    all.into_iter().find(|(e, _)| e.span == *span)
}

pub(crate) fn reason(lang: Lang, code: &str) -> &'static str {
    match code {
        "E0103" => lang.t(
            "cette pièce utilise une possibilité qu'Oxcad ne sait pas encore faire.",
            "this part uses something Oxcad cannot do yet.",
        ),
        "E0107" => lang.t(
            "la pièce dont celle-ci reprend des cotes est introuvable ou abîmée.",
            "the part whose dimensions are used here is missing or damaged.",
        ),
        "E0108" => lang.t("des pièces se servent l'une de l'autre en rond.", "parts use each other in a circle."),
        code if code.starts_with("E01") => lang.t(
            "le fichier de la pièce est abîmé, Oxcad n'arrive pas à le lire.",
            "the file of the part is damaged, Oxcad cannot read it.",
        ),
        "E0201" => lang.t(
            "il manque une valeur ou une esquisse dont cette étape a besoin.",
            "a value or a sketch that this step needs is missing.",
        ),
        "E0202" => lang.t("ce calcul n'a pas de résultat.", "this calculation has no result."),
        "E0203" => lang.t("la cote doit être plus grande que 0.", "the dimension must be greater than 0."),
        "E0301" => lang.t("le contour n'est pas fermé.", "the outline is not closed."),
        "E0302" => lang.t("un trait a une longueur nulle.", "a line has no length."),
        "E0303" => lang.t("le contour n'entoure aucune surface.", "the outline encloses no surface."),
        "E0304" | "E0305" => lang.t(
            "les traits de l'esquisse ne forment pas un contour simple.",
            "the lines of the sketch do not form a simple outline.",
        ),
        "E0307" => {
            lang.t("des cotes de l'esquisse se contredisent.", "dimensions of the sketch contradict each other.")
        }
        code if code.starts_with("E03") => {
            lang.t("le dessin de l'esquisse ne tient pas.", "the drawing of the sketch does not hold.")
        }
        "E0401" => lang.t("la face choisie n'existe plus.", "the chosen face no longer exists."),
        "E0402" => lang.t(
            "la face choisie a été coupée en plusieurs, Oxcad ne sait pas laquelle prendre.",
            "the chosen face was split, Oxcad cannot tell which piece to take.",
        ),
        "E0403" => lang.t("les deux faces choisies ne se touchent plus.", "the two chosen faces no longer touch."),
        "E0404" => lang.t(
            "les deux faces choisies ont plusieurs arêtes en commun, Oxcad ne sait pas laquelle prendre.",
            "the two chosen faces share several edges, Oxcad cannot tell which one to take.",
        ),
        "E0405" => lang.t("la face choisie n'est pas plate.", "the chosen face is not flat."),
        "E0406" => lang
            .t("la face choisie ne peut pas arrêter cette extrusion.", "the chosen face cannot stop this extrusion."),
        "E0410" => lang.t("le morceau choisi n'existe plus.", "the chosen body no longer exists."),
        "E0411" => lang.t("les morceaux ne se touchent pas.", "the bodies do not touch."),
        "E0412" => lang.t(
            "les morceaux ne se touchent que par une arête ou un point, ça ne tiendrait pas.",
            "the bodies only touch along an edge or at a point, it would not hold.",
        ),
        "E0502" => lang.t("ça tombe à côté de la matière.", "this misses the material."),
        "E0503" => lang.t("il n'y a pas encore de volume à cette étape.", "there is no volume yet at this step."),
        "E0504" => lang.t(
            "la forme obtenue n'est pas fermée, elle ne serait pas imprimable.",
            "the resulting shape is not closed, it could not be printed.",
        ),
        "E0505" => {
            lang.t("cette cote est trop grande pour ces arêtes.", "this dimension is too large for these edges.")
        }
        "E0506" => lang.t("cette épaisseur est trop grande.", "this thickness is too large."),
        "E0507" => lang.t("des formes de l'esquisse se touchent.", "shapes of the sketch touch each other."),
        "E0508" => lang.t("l'axe n'est pas dans le plan de l'esquisse.", "the axis is not in the plane of the sketch."),
        _ => lang.t("cette forme ne peut pas être calculée.", "this shape cannot be computed."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRACKET: &str = include_str!("../../../examples/equerre.part");

    #[test]
    fn numbers_both_ways() {
        assert_eq!(Lang::Fr.number(0.6), "0,6");
        assert_eq!(Lang::En.number(-0.00001), "0");
        assert_eq!(typed_number(" 12,5 mm"), Some(12.5));
        for bad in ["", "abc", "inf", "nan", "1 2", "3 }"] {
            assert_eq!(typed_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn calculations_and_missing_comments() {
        let text = "part \"x\" { params {\n a = 2 // wall: 2 or more\n b = 3 // to a + root_r\n c = (a - 1) * -b / (a - (b - 1)) // out\n } }";
        let part = oxcad_lang::load(text).unwrap();
        let names = Names::new(text, &part);
        assert_eq!(
            names.calculation(Lang::Fr, &part.params[2].value),
            "(Wall - 1) × -Paramètre 2 ÷ (Wall - (Paramètre 2 - 1))"
        );
    }

    #[test]
    fn errors_name_the_feature_and_nothing_internal() {
        let text = BRACKET.replace("radius: inner_r + t", "radius: 60");
        let part = oxcad_lang::load(&text).unwrap();
        let wrong = oxcad_engine::build(&part).err().unwrap();
        let said = error(Lang::Fr, &text, Some(&part), &wrong);
        assert!(said.starts_with("Congé 2 : 60 mm, c'est trop grand pour ces arêtes : au plus "), "{said}");
    }

    /// What is said of a part that does not rebuild.
    fn said(lang: Lang, text: &str) -> String {
        let part = oxcad_lang::load(text).unwrap();
        let wrong = oxcad_engine::build(&part).err().unwrap();
        error(lang, text, Some(&part), &wrong)
    }

    #[test]
    fn a_wrong_dimension_says_why_and_what_is_accepted() {
        let block = |size: &str, radius: &str, distance: &str| {
            format!(
                "part \"P\" {{\n params {{ t = {distance} // Épaisseur\n }}\n sketch s {{ plane: XY\n \
                 rect r {{ center: (0, 0), size: {size}, corner_radius: {radius} }} }}\n \
                 extrude e {{ profile: s, distance: t }}\n}}\n"
            )
        };
        let length = |value: &str| block("(20, 10)", "0", "5").replace("distance: t", &format!("distance: {value}"));
        assert_eq!(said(Lang::Fr, &length("0")), "Extrusion 1 : 0 mm : la cote doit être plus grande que 0.");
        assert_eq!(said(Lang::En, &length("-3")), "Extrusion 1: -3 mm: the dimension must be greater than 0.");
        assert_eq!(said(Lang::Fr, &length("200000")), "Extrusion 1 : 200000 mm : c'est au plus 100000 mm.");
        assert_eq!(
            said(Lang::Fr, &block("(20, 10)", "0", "-2")),
            "Extrusion 1 : -2 mm (« Épaisseur ») : la cote doit être plus grande que 0."
        );
        for radius in ["8", "-1"] {
            let wrong = said(Lang::Fr, &block("(20, 10)", radius, "5"));
            let end = format!("{radius} mm : le rayon des coins va de 0 à 5 mm, la moitié du petit côté.");
            assert!(wrong.ends_with(&end), "{wrong}");
        }
        // One parameter for several dimensions: the first one that cannot have it is named.
        let several = block("(20, t)", "0", "-4");
        assert!(said(Lang::En, &several).contains("-4 mm (« Épaisseur »)"), "{}", said(Lang::En, &several));

        let corner = |angle: &str| {
            format!(
                "part \"P\" {{\n sketch s {{ plane: XY\n point a at (0, 0)\n point b near (10, 0)\n \
                 point c near (10, 10)\n line x from a to b\n line y from b to c\n line z from c to a\n \
                 constrain {{ k: angle(x, y, {angle}) }} }}\n extrude e {{ profile: s, distance: 2 }}\n}}\n"
            )
        };
        assert_eq!(said(Lang::Fr, &corner("200")), "Esquisse 1 : 200° : l'angle doit rester plus petit que 180°.");
        assert_eq!(said(Lang::En, &corner("0")), "Sketch 1: 0°: the dimension must be greater than 0.");

        let fillet = BRACKET.replace("radius: inner_r + t", "radius: -2");
        assert_eq!(said(Lang::En, &fillet), "Fillet 2: -2 mm: the dimension must be greater than 0.");
        assert_eq!(not_a_number(Lang::Fr, "12 13"), "« 12 13 » n'est pas un nombre.");
        assert_eq!(not_a_number(Lang::En, " "), "A number is needed.");
    }
}
