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
    let what = match (error.code, blend_size(part, error)) {
        ("E0505", Some(size)) => match lang {
            Lang::Fr => format!("{} mm, c'est trop grand pour ces arêtes. Essayez plus petit.", lang.number(size)),
            Lang::En => format!("{} mm is too large for these edges. Try a smaller value.", lang.number(size)),
        },
        _ => reason(lang, error.code).to_string(),
    };
    let colon = lang.t(" : ", ": ");
    let block = block_at(text, error.span.start);
    match (part, block.as_deref()) {
        (Some(_), Some("params")) => format!("{}{colon}{what}", lang.t("Paramètres", "Parameters")),
        (Some(part), Some(name)) => format!("{}{colon}{what}", Names::new(text, part).feature(lang, name)),
        _ => what,
    }
}

fn blend_size(part: Option<&Part>, error: &Diagnostic) -> Option<f64> {
    let part = part?;
    let size = part.features.iter().find_map(|f| match &f.kind {
        FeatureKind::Fillet { radius: size, .. } | FeatureKind::Chamfer { distance: size, .. } => {
            (size.span == error.span).then_some(size)
        }
        _ => None,
    })?;
    Values::new(&part.params).ok()?.eval(size).ok()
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
        assert_eq!(
            error(Lang::Fr, &text, Some(&part), &wrong),
            "Congé 2 : 60 mm, c'est trop grand pour ces arêtes. Essayez plus petit."
        );
    }
}
