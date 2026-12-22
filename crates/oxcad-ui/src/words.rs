//! Everything the screen says about a part, in words. No internal name, reference or error code gets out of here:
//! kernel and engine messages are never shown, only translated from their code.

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
    /// Internal name, then the comment that follows the value, if any.
    params: Vec<(String, Option<String>)>,
}

impl Names {
    pub fn new(text: &str, part: &Part) -> Self {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut features = HashMap::new();
        let mut sides = HashMap::new();
        for feature in &part.features {
            let (fr, en) = kind(&feature.kind);
            let count = counts.entry(en).or_default();
            *count += 1;
            features.insert(feature.name.clone(), (fr, en, *count));
            if let FeatureKind::Extrude(extrude) = &feature.kind
                && let Some(FeatureKind::Sketch(sketch)) =
                    part.features.iter().find(|f| f.name == extrude.profile).map(|f| &f.kind)
            {
                for (i, curve) in sketch.curves.iter().filter(|c| !c.construction).enumerate() {
                    sides.insert((feature.name.clone(), curve.name.clone()), i + 1);
                }
            }
        }
        let root = parse(text).root;
        let params = part.params.iter().map(|p| (p.name.clone(), comment_after(&root, &p.value.span))).collect();
        Self { features, sides, params }
    }

    /// "Congé 1"
    pub fn feature(&self, lang: Lang, name: &str) -> String {
        match self.features.get(name) {
            Some((fr, en, rank)) => format!("{} {rank}", lang.t(fr, en)),
            None => lang.t("une fonction absente", "a missing feature").into(),
        }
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
    let text = comment.text().strip_prefix("//").filter(|_| comment.kind() == SyntaxKind::Comment)?.trim();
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

fn reason(lang: Lang, code: &str) -> &'static str {
    match code {
        "E0103" => lang.t(
            "cette pièce utilise une possibilité qu'Oxcad ne sait pas encore faire.",
            "this part uses something Oxcad cannot do yet.",
        ),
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
        "E0502" => lang.t("un des trous tombe à côté de la matière.", "one of the holes misses the material."),
        "E0503" => lang.t("il n'y a pas encore de volume à cette étape.", "there is no volume yet at this step."),
        "E0504" => lang.t(
            "la forme obtenue n'est pas fermée, elle ne serait pas imprimable.",
            "the resulting shape is not closed, it could not be printed.",
        ),
        "E0505" => {
            lang.t("cette cote est trop grande pour ces arêtes.", "this dimension is too large for these edges.")
        }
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
        let text = "part \"x\" { params {\n a = 2 // wall\n b = 3\n c = (a - 1) * -b / (a - (b - 1)) // out\n } }";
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
