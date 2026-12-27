use std::fmt::Write as _;
use std::io::{self, Seek, Write};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::Mesh;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

impl Mesh {
    /// Writes the mesh as a 3MF file with one object, in millimetres.
    pub fn write_3mf(&self, writer: impl Write + Seek) -> io::Result<()> {
        // 3MF files are ZIP archives.
        let mut zip = ZipWriter::new(writer);
        for (name, contents) in [
            ("[Content_Types].xml", CONTENT_TYPES),
            ("_rels/.rels", RELATIONSHIPS),
            ("3D/3dmodel.model", &self.model_xml()),
        ] {
            zip.start_file(name, SimpleFileOptions::default())?;
            zip.write_all(contents.as_bytes())?;
        }
        zip.finish()?.flush()
    }

    fn model_xml(&self) -> String {
        let mut xml = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
<metadata name="Application">Gridfinity Generator</metadata>
<resources>
<object id="1" type="model">
<mesh>
<vertices>
"#,
        );
        // Writing to a string cannot fail.
        for vertex in &self.vertices {
            let [x, y, z] = vertex.map(rounded);
            let _ = writeln!(xml, r#"<vertex x="{x}" y="{y}" z="{z}"/>"#);
        }
        xml.push_str("</vertices>\n<triangles>\n");
        for [a, b, c] in &self.triangles {
            let _ = writeln!(xml, r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#);
        }

        // Printers only have space where X, Y and Z are positive.
        let [x, y, z] = [0, 1, 2].map(|axis| {
            let lowest = self.vertices.iter().map(|v| v[axis]).reduce(f64::min);
            rounded(-lowest.unwrap_or(0.0))
        });
        let _ = write!(
            xml,
            r#"</triangles>
</mesh>
</object>
</resources>
<build>
<item objectid="1" transform="1 0 0 0 1 0 0 0 1 {x} {y} {z}"/>
</build>
</model>
"#
        );
        xml
    }
}

/// Rounds to a millionth of a millimetre, for shorter numbers.
fn rounded(value: f64) -> f64 {
    // Adding zero turns -0 into 0.
    (value * 1e6).round() / 1e6 + 0.0
}
