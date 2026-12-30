//! Checks the exported 3MF by reading it back.

use std::collections::HashSet;
use std::io::{Cursor, Read};

use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Edging, Mesh, NamedMesh, baseplate,
    foot, hollow_bin, write_3mf, write_3mf_objects,
};
use roxmltree::{Document, Node};
use zip::ZipArchive;

const NAMESPACE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";

fn bin() -> Mesh {
    hollow_bin(&BinOptions {
        units: BinUnits {
            length: 3,
            width: 2,
            height: 3,
        },
        stacking_lip: true,
        label_tab: None,
        scoop: None,
        magnet: None,
    })
}

fn plate() -> Mesh {
    baseplate(&BaseplateOptions {
        units: BaseplateUnits {
            length: 3,
            width: 2,
        },
        edging: Edging::NONE,
        magnet: None,
        screw: None,
    })
}

fn export(mesh: &Mesh) -> ZipArchive<Cursor<Vec<u8>>> {
    let mut file = Cursor::new(Vec::new());
    mesh.write_3mf(&mut file).unwrap();
    ZipArchive::new(file).unwrap()
}

fn read_part(archive: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> String {
    let mut text = String::new();
    let mut part = archive.by_name(name).unwrap();
    part.read_to_string(&mut text).unwrap();
    text
}

fn all<'a>(document: &'a Document<'_>, name: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    document
        .descendants()
        .filter(move |node| node.has_tag_name((NAMESPACE, name)))
}

fn numbers<T: std::str::FromStr>(node: Node<'_, '_>, names: [&str; 3]) -> [T; 3] {
    names.map(|name| node.attribute(name).unwrap().parse().ok().unwrap())
}

#[test]
fn describes_its_parts() {
    let mut archive = export(&foot());
    let types = read_part(&mut archive, "[Content_Types].xml");
    let types = Document::parse(&types).unwrap();
    for extension in ["rels", "model"] {
        let is_listed = |node: Node<'_, '_>| node.attribute("Extension") == Some(extension);
        assert!(types.descendants().any(is_listed));
    }

    // Readers find the model through this link.
    let links = read_part(&mut archive, "_rels/.rels");
    let links = Document::parse(&links).unwrap();
    let target = links.descendants().find_map(|n| n.attribute("Target"));
    let model = target.unwrap().trim_start_matches('/');
    assert!(archive.by_name(model).is_ok());
}

#[test]
fn has_the_same_mesh_in_millimetres() {
    for mesh in [foot(), bin(), plate()] {
        let xml = read_part(&mut export(&mesh), "3D/3dmodel.model");
        let document = Document::parse(&xml).unwrap();
        assert_eq!(
            document.root_element().attribute("unit"),
            Some("millimeter")
        );

        let vertices: Vec<[f64; 3]> = all(&document, "vertex")
            .map(|node| numbers(node, ["x", "y", "z"]))
            .collect();
        assert_eq!(vertices.len(), mesh.vertices.len());
        for (actual, expected) in vertices.iter().zip(&mesh.vertices) {
            assert!((0..3).all(|i| (actual[i] - expected[i]).abs() < 1e-6));
        }

        let triangles: Vec<[u32; 3]> = all(&document, "triangle")
            .map(|node| numbers(node, ["v1", "v2", "v3"]))
            .collect();
        assert_eq!(triangles, mesh.triangles);
    }
}

/// 3MF joins triangles by vertex number, so unlike in STL, two vertices in the
/// same place would leave a gap.
#[test]
fn is_closed_by_vertex_number() {
    for mesh in [foot(), bin(), plate()] {
        let edges: Vec<_> = mesh
            .triangles
            .iter()
            .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
            .collect();
        let unique: HashSet<_> = edges.iter().copied().collect();
        assert_eq!(unique.len(), edges.len());
        assert!(unique.iter().all(|&(a, b)| unique.contains(&(b, a))));
    }
}

#[test]
fn is_placed_where_a_printer_can_reach() {
    let xml = read_part(&mut export(&bin()), "3D/3dmodel.model");
    let document = Document::parse(&xml).unwrap();
    let items: Vec<_> = all(&document, "item").collect();
    let [item] = items[..] else {
        panic!("expected one item");
    };
    let object = all(&document, "object").next().unwrap();
    assert_eq!(item.attribute("objectid"), object.attribute("id"));
    // A 125.5 x 83.5 mm bin is moved from the middle to the corner.
    assert_eq!(
        item.attribute("transform"),
        Some("1 0 0 0 1 0 0 0 1 62.75 41.75 0")
    );
}

#[test]
fn several_meshes_become_coloured_parts_of_one_object() {
    let (body, text) = (bin(), foot());
    let parts = [
        NamedMesh {
            name: "Bin",
            mesh: &body,
            colour: Some([255, 255, 255]),
        },
        NamedMesh {
            name: "\"<Text> & more\"",
            mesh: &text,
            colour: Some([0, 16, 171]),
        },
    ];
    let mut file = Cursor::new(Vec::new());
    write_3mf(&parts, &mut file).unwrap();
    let xml = read_part(&mut ZipArchive::new(file).unwrap(), "3D/3dmodel.model");
    let document = Document::parse(&xml).unwrap();

    let objects: Vec<_> = all(&document, "object").collect();
    let [first, second, whole] = objects[..] else {
        panic!("expected three objects");
    };
    assert_eq!(second.attribute("name"), Some(parts[1].name));
    let components = all(&document, "component").map(|c| c.attribute("objectid"));
    assert_eq!(
        components.collect::<Vec<_>>(),
        [first.attribute("id"), second.attribute("id")]
    );
    let items: Vec<_> = all(&document, "item").collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].attribute("objectid"), whole.attribute("id"));

    // Each object points at its colour.
    let materials = all(&document, "basematerials").next().unwrap();
    let colours: Vec<_> = all(&document, "base")
        .map(|base| base.attribute("displaycolor").unwrap())
        .collect();
    assert_eq!(colours, ["#FFFFFF", "#0010AB"]);
    for (object, index) in [(first, "0"), (second, "1")] {
        assert_eq!(object.attribute("pid"), materials.attribute("id"));
        assert_eq!(object.attribute("pindex"), Some(index));
    }

    let ids: Vec<_> = objects
        .iter()
        .chain([&materials])
        .map(|n| n.attribute("id"))
        .collect();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 4);
}

#[test]
fn several_objects_are_printed_apart() {
    let mut meshes = [foot(), plate()];
    // Beside each other: 41.5 and 126 mm long, with 10 mm between them.
    for (mesh, x) in meshes.iter_mut().zip([-68.0, 25.75]) {
        mesh.vertices.iter_mut().for_each(|vertex| vertex[0] += x);
    }
    let objects = [("First", &meshes[0]), ("Second", &meshes[1])].map(|(name, mesh)| {
        [NamedMesh {
            name,
            mesh,
            colour: Some([255, 128, 0]),
        }]
    });
    let mut file = Cursor::new(Vec::new());
    write_3mf_objects(&objects, &mut file).unwrap();
    let xml = read_part(&mut ZipArchive::new(file).unwrap(), "3D/3dmodel.model");
    let document = Document::parse(&xml).unwrap();
    assert_eq!(all(&document, "component").count(), 0);
    let objects: Vec<_> = all(&document, "object").collect();
    let names = objects.iter().map(|object| object.attribute("name"));
    assert_eq!(names.collect::<Vec<_>>(), [Some("First"), Some("Second")]);
    let items: Vec<_> = all(&document, "item").collect();
    assert_eq!(items.len(), objects.len());
    for (item, object) in items.iter().zip(&objects) {
        assert_eq!(item.attribute("objectid"), object.attribute("id"));
        // They move together, so that they stay apart.
        assert_eq!(
            item.attribute("transform"),
            Some("1 0 0 0 1 0 0 0 1 88.75 42 0")
        );
    }
}

#[test]
fn each_object_can_have_parts() {
    let meshes = [foot(), plate()];
    let part = |name, mesh| NamedMesh {
        name,
        mesh,
        colour: Some([1, 2, 3]),
    };
    let objects = [
        vec![part("One", &meshes[0])],
        vec![part("Two", &meshes[0]), part("Text", &meshes[1])],
        vec![part("Three", &meshes[1]), part("Text", &meshes[0])],
    ];
    let mut file = Cursor::new(Vec::new());
    write_3mf_objects(&objects, &mut file).unwrap();
    let xml = read_part(&mut ZipArchive::new(file).unwrap(), "3D/3dmodel.model");
    let document = Document::parse(&xml).unwrap();
    let name = |id: Option<&str>| {
        let mut objects = all(&document, "object");
        let object = objects.find(|object| object.attribute("id") == id);
        object.unwrap().attribute("name").unwrap()
    };
    let printed: Vec<_> = all(&document, "item")
        .map(|item| name(item.attribute("objectid")))
        .collect();
    assert_eq!(printed, ["One", "Two", "Three"]);
    let parts: Vec<_> = all(&document, "component")
        .map(|part| name(part.attribute("objectid")))
        .collect();
    assert_eq!(parts, ["Two", "Text", "Three", "Text"]);

    // Nothing shares its number.
    let all_ids = all(&document, "object").chain(all(&document, "basematerials"));
    let ids: Vec<_> = all_ids.map(|node| node.attribute("id")).collect();
    assert_eq!(ids.len(), 5 + 2 + 1);
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}

#[test]
fn a_file_needs_a_part() {
    let without_parts: [&[NamedMesh<'_>]; 1] = [&[]];
    let error = write_3mf_objects(&without_parts, Cursor::new(Vec::new())).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    let error = write_3mf(&[], Cursor::new(Vec::new())).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}
