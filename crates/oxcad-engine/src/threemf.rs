use crate::Build;
use std::fmt::Write as _;
use std::io::{self, Seek, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;
const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="model" Target="/3D/3dmodel.model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

/// 3MF, in mm: one object per body, with its name.
pub fn write_3mf(build: &Build, out: impl Write + Seek) -> io::Result<()> {
    let mut zip = ZipWriter::new(out);
    for (name, text) in
        [("[Content_Types].xml", CONTENT_TYPES), ("_rels/.rels", RELATIONSHIPS), ("3D/3dmodel.model", &model(build))]
    {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    zip.finish()?.flush()
}

fn model(build: &Build) -> String {
    let mut xml =
        String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" ");
    xml += "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n";
    // Writing to a String never fails.
    let _ = write!(xml, "<metadata name=\"Title\">{}</metadata>\n<resources>\n", escaped(&build.report.part));
    for (id, body) in build.bodies.iter().enumerate() {
        let triangles = &build.mesh.triangles[body.triangles.clone()];
        // The vertices of a body follow each other, see `finish` in rebuild.rs.
        let first = triangles.iter().flatten().min().copied().unwrap_or(0);
        let end = triangles.iter().flatten().max().map_or(0, |last| last + 1);
        let _ =
            writeln!(xml, "<object id=\"{}\" type=\"model\" name=\"{}\"><mesh><vertices>", id + 1, escaped(&body.name));
        for [x, y, z] in &build.mesh.positions[first as usize..end as usize] {
            let _ = writeln!(xml, "<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>");
        }
        xml += "</vertices><triangles>\n";
        for [a, b, c] in triangles.iter().map(|t| t.map(|p| p - first)) {
            let _ = writeln!(xml, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
        }
        xml += "</triangles></mesh></object>\n";
    }
    xml += "</resources>\n<build>\n";
    for id in 1..=build.bodies.len() {
        let _ = writeln!(xml, "<item objectid=\"{id}\"/>");
    }
    xml + "</build>\n</model>\n"
}

/// XML refuses control characters, even escaped.
fn escaped(text: &str) -> String {
    text.replace(|c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'), " ")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
