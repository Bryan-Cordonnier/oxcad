use oxcad_model::{Diagnostic, Point3, density};
use std::fmt;

/// What a rebuild did. `Display` is the text that people and AI read.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub part: String,
    pub material: Option<String>,
    /// Exact volume in mm3, from the kernel and not from the mesh.
    pub volume: f64,
    /// Smallest and largest corner; zeros without a volume.
    pub bounds: [Point3; 2],
    pub features: Vec<FeatureReport>,
    pub bodies: Vec<String>,
    /// Separate solids: more than one is not a finished part yet, even within one body.
    pub pieces: usize,
    pub faces: usize,
    pub triangles: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeatureReport {
    pub name: String,
    pub detail: String,
    /// In mm3.
    pub volume_change: f64,
    /// For a sketch only.
    pub sketch: Option<SketchReport>,
}

/// How well the constraints of a sketch place it.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchReport {
    /// Degrees of freedom left; 0 is fully defined, and means nothing when there is a `conflict`.
    pub freedom: usize,
    /// Names of the constraints that repeat what others say: harmless, but in excess.
    pub redundant: Vec<String>,
    /// Names of the constraints that cannot hold together: without any one of them, the others can.
    pub conflict: Vec<String>,
    /// Why no feature can use it yet: contour still open, nothing drawn...
    pub unfinished: Option<Diagnostic>,
}

impl fmt::Display for SketchReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.freedom {
            _ if !self.conflict.is_empty() => write!(f, "in conflict: {}", self.conflict.join(", "))?,
            0 => write!(f, "fully defined")?,
            n => write!(f, "{n} degree(s) of freedom left")?,
        }
        if !self.redundant.is_empty() {
            write!(f, ", {} constraint(s) in excess: {}", self.redundant.len(), self.redundant.join(", "))?;
        }
        if let Some(why) = &self.unfinished {
            write!(f, ", not usable yet: {}", why.message)?;
        }
        Ok(())
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "build ok: {}", self.part)?;
        write!(f, "volume: {:.2} cm3", self.volume / 1000.)?;
        if let Some(material) = &self.material {
            match density(material) {
                Some(d) => write!(f, ", mass {:.1} g ({material} {d} g/cm3, printed solid)", self.volume / 1000. * d)?,
                None => write!(f, ", mass unknown (no density for {material})")?,
            }
        }
        let [low, high] = self.bounds;
        let size: [f64; 3] = std::array::from_fn(|i| high[i] - low[i]);
        writeln!(f, "\nsize: {:.1} x {:.1} x {:.1} mm (X x Y x Z)", size[0], size[1], size[2])?;
        writeln!(f, "features:")?;
        let width = self.features.iter().map(|x| x.name.chars().count()).max().unwrap_or(0);
        for feature in &self.features {
            write!(f, "  {:width$}  ok  {}", feature.name, feature.detail)?;
            if let Some(sketch) = &feature.sketch {
                write!(f, ", {sketch}")?;
            }
            if feature.volume_change != 0. {
                write!(f, ", {:+.2} cm3", feature.volume_change / 1000.)?;
            }
            writeln!(f)?;
        }
        if self.bodies.is_empty() {
            return write!(f, "warning: no volume yet: an `extrude` makes one");
        }
        if self.bodies.len() > 1 || self.pieces > 1 {
            write!(f, "warning: not a single piece yet: {} bodies ({})", self.bodies.len(), self.bodies.join(", "))?;
            writeln!(f, ", {} separate solids; `combine` merges bodies", self.pieces)?;
        }
        write!(f, "mesh: closed, {} faces, {} triangles", self.faces, self.triangles)
    }
}
