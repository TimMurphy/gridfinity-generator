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
        let part = NamedMesh {
            name: "Part",
            mesh: self,
            colour: None,
        };
        write_3mf(&[part], writer)
    }
}

/// A mesh to write to a 3MF file.
#[derive(Debug, Clone, Copy)]
pub struct NamedMesh<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    /// Red, green and blue. Slicers may show it, or use it to pick a filament.
    pub colour: Option<[u8; 3]>,
}

/// Writes meshes with their names as a 3MF file, in millimetres. Several meshes
/// become parts of one object, so that slicers keep them together but can print
/// each in its own colour. There has to be at least one.
pub fn write_3mf(parts: &[NamedMesh<'_>], writer: impl Write + Seek) -> io::Result<()> {
    write_3mf_objects(&[parts], writer)
}

/// Like [`write_3mf`], but with several objects, which slicers can put on different
/// plates. Each has its own parts, and the name of the first one. They keep their places
/// beside each other.
pub fn write_3mf_objects<'a>(
    objects: &[impl AsRef<[NamedMesh<'a>]>],
    writer: impl Write + Seek,
) -> io::Result<()> {
    let objects: Vec<_> = objects.iter().map(AsRef::as_ref).collect();
    if objects.is_empty() || objects.iter().any(|parts| parts.is_empty()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "no parts to write",
        ));
    }
    // 3MF files are ZIP archives.
    let mut zip = ZipWriter::new(writer);
    for (name, contents) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELATIONSHIPS),
        ("3D/3dmodel.model", &model_xml(&objects)),
    ] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(contents.as_bytes())?;
    }
    zip.finish()?.flush()
}

fn model_xml(objects: &[&[NamedMesh<'_>]]) -> String {
    let parts = objects.concat();
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
<metadata name="Application">Gridfinity Generator</metadata>
<resources>
"#,
    );
    // Writing to a string cannot fail.
    // All resources share one series of numbers.
    let colours = parts.len() + objects.len() + 1;
    if parts.iter().any(|part| part.colour.is_some()) {
        let _ = writeln!(xml, r#"<basematerials id="{colours}">"#);
        for part in &parts {
            let name = escaped(part.name);
            let [r, g, b] = part.colour.unwrap_or([255; 3]);
            let _ = writeln!(
                xml,
                r##"<base name="{name}" displaycolor="#{r:02X}{g:02X}{b:02X}"/>"##
            );
        }
        xml.push_str("</basematerials>\n");
    }
    for (i, NamedMesh { name, mesh, colour }) in parts.iter().enumerate() {
        let (id, name) = (i + 1, escaped(name));
        let material = match colour {
            Some(_) => format!(r#" pid="{colours}" pindex="{i}""#),
            None => String::new(),
        };
        let _ = writeln!(
            xml,
            r#"<object id="{id}" name="{name}" type="model"{material}>"#
        );
        xml.push_str("<mesh>\n<vertices>\n");
        for vertex in &mesh.vertices {
            let [x, y, z] = vertex.map(rounded);
            let _ = writeln!(xml, r#"<vertex x="{x}" y="{y}" z="{z}"/>"#);
        }
        xml.push_str("</vertices>\n<triangles>\n");
        for [a, b, c] in &mesh.triangles {
            let _ = writeln!(xml, r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#);
        }
        xml.push_str("</triangles>\n</mesh>\n</object>\n");
    }
    // An object with one part needs nothing else. The others go after all parts.
    let mut printed = Vec::with_capacity(objects.len());
    let mut first = 1;
    for (i, object) in objects.iter().enumerate() {
        let ids = first..first + object.len();
        first = ids.end;
        if object.len() == 1 {
            printed.push(ids.start);
            continue;
        }
        let whole = parts.len() + 1 + i;
        printed.push(whole);
        let name = escaped(object[0].name);
        let _ = writeln!(xml, r#"<object id="{whole}" name="{name}" type="model">"#);
        xml.push_str("<components>\n");
        for id in ids {
            let _ = writeln!(xml, r#"<component objectid="{id}"/>"#);
        }
        xml.push_str("</components>\n</object>\n");
    }

    // Printers only have space where X, Y and Z are positive.
    let [x, y, z] = [0, 1, 2].map(|axis| {
        let vertices = parts.iter().flat_map(|part| &part.mesh.vertices);
        let lowest = vertices.map(|v| v[axis]).reduce(f64::min);
        rounded(-lowest.unwrap_or(0.0))
    });
    xml.push_str("</resources>\n<build>\n");
    for id in printed {
        let _ = writeln!(
            xml,
            r#"<item objectid="{id}" transform="1 0 0 0 1 0 0 0 1 {x} {y} {z}"/>"#
        );
    }
    xml.push_str("</build>\n</model>\n");
    xml
}

/// Text that is safe inside an XML attribute.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// Rounds to a millionth of a millimetre, for shorter numbers.
fn rounded(value: f64) -> f64 {
    // Adding zero turns -0 into 0.
    (value * 1e6).round() / 1e6 + 0.0
}
