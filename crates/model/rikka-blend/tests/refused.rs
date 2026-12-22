use std::sync::Arc;

use rikka_blend::BlendImporter;
use rikka_model_core::{Confidence, Import, Importer, Warning};

use crate::support::{asset, registry};

#[test]
fn only_blender_files_are_claimed() {
    let scene = std::fs::read(asset("scene.blend")).expect("the asset exists");
    let old =
        std::fs::read(asset("TorusLightsCams_250_compressed.blend")).expect("the asset exists");
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut packed, b"solid not a blend file").expect("gzip");
    let packed = packed.finish().expect("gzip");
    let cases: [(&[u8], Confidence); 4] = [
        (b"BLENDER-v280RENDH", Confidence::Yes),
        (&scene, Confidence::Yes),
        (&old, Confidence::Yes),
        (&packed, Confidence::No),
    ];
    for (head, expected) in cases {
        assert_eq!(BlendImporter.sniff(&head[..head.len().min(4096)]), expected);
    }
}

fn unpacked_torus() -> Vec<u8> {
    let scene =
        std::fs::read(asset("TorusLightsCams_250_compressed.blend")).expect("the asset exists");
    let mut unpacked = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&scene[..]), &mut unpacked)
        .expect("gzip");
    unpacked
}

#[test]
fn corrupt_files_fail() {
    let unpacked = unpacked_torus();
    let studio = std::fs::read(asset("studio.blend")).expect("the asset exists");
    let cases: [&[u8]; 3] = [
        b"BLENDER-v250REND",
        &unpacked[..unpacked.len() / 2],
        &studio[..studio.len() / 3],
    ];
    for bytes in cases {
        let result =
            Import::named_bytes("damaged.blend", Arc::<[u8]>::from(bytes), registry()).run();
        assert!(result.is_err(), "{} bytes were accepted", bytes.len());
    }
}

const FILE_HEADER: usize = 12;
const BLOCK_HEADER: usize = 24;
const FACE: usize = 20;
const TORUS_FACES: usize = 2304;

fn faces(bytes: &[u8]) -> std::ops::Range<usize> {
    let word =
        |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes")) as usize;
    let mut at = FILE_HEADER;
    loop {
        let (length, count) = (word(at + 4), word(at + 20));
        let start = at + BLOCK_HEADER;
        if &bytes[at..at + 4] == b"DATA" && count == TORUS_FACES && length == count * FACE {
            return start..start + length;
        }
        at = start + length;
    }
}

#[test]
fn faces_naming_missing_vertices_are_dropped() {
    let read = |bytes: Vec<u8>| {
        Import::named_bytes("torus.blend", bytes, registry())
            .run()
            .expect("the torus is read")
    };
    let intact = unpacked_torus();
    let mut damaged = intact.clone();
    let block = faces(&damaged);
    for face in damaged[block].as_chunks_mut::<FACE>().0.iter_mut().take(8) {
        face[..4].copy_from_slice(&0x7FFF_FFFF_u32.to_le_bytes());
    }

    let (intact, damaged) = (read(intact), read(damaged));
    assert!(damaged.triangle_count() < intact.triangle_count());
    assert!(
        damaged
            .warnings
            .iter()
            .any(|warning| matches!(warning, Warning::Repaired(_))),
        "{:?}",
        damaged.warnings
    );
}

struct Written(Vec<u8>);

impl Written {
    fn new() -> Self {
        Self(b"BLENDER-v300".to_vec())
    }

    fn block(&mut self, code: &[u8; 4], address: u64, layout: u32, body: &[u8]) {
        self.0.extend_from_slice(code);
        self.0.extend_from_slice(&(body.len() as u32).to_le_bytes());
        self.0.extend_from_slice(&address.to_le_bytes());
        self.0.extend_from_slice(&layout.to_le_bytes());
        self.0.extend_from_slice(&1_u32.to_le_bytes());
        self.0.extend_from_slice(body);
    }

    fn finish(mut self) -> Vec<u8> {
        let mut dna = b"SDNA".to_vec();
        let mut section = |tag: &[u8; 4], entries: &[&str]| {
            dna.resize(dna.len().next_multiple_of(4), 0);
            dna.extend_from_slice(tag);
            if !entries.is_empty() {
                dna.extend_from_slice(&(entries.len() as u32).to_le_bytes());
            }
            for entry in entries {
                dna.extend_from_slice(entry.as_bytes());
                dna.push(0);
            }
        };
        section(b"NAME", &["*parent", "type", "transflag"]);
        section(b"TYPE", &["int", "Object"]);
        section(b"TLEN", &[]);
        dna.extend([4_u16, 16].iter().flat_map(|size| size.to_le_bytes()));
        dna.extend_from_slice(b"STRC");
        dna.extend_from_slice(&1_u32.to_le_bytes());
        let object = [1_u16, 3, 1, 0, 0, 1, 0, 2];
        dna.extend(object.iter().flat_map(|word| word.to_le_bytes()));
        self.block(b"DNA1", 1, 0, &dna);
        self.block(b"ENDB", 0, 0, &[]);
        self.0
    }
}

#[test]
fn objects_parented_in_a_ring_or_a_long_line_are_placed() {
    const OBJECTS: u64 = 100_000;
    let address = |object: u64| 0x1000 + object * 0x100;
    for ring in [true, false] {
        let mut file = Written::new();
        for object in 0..OBJECTS {
            let parent = match object + 1 < OBJECTS {
                true => address(object + 1),
                false if ring => address(0),
                false => 0,
            };
            let mut body = parent.to_le_bytes().to_vec();
            body.extend_from_slice(&[0; 8]);
            file.block(b"OB\0\0", address(object), 0, &body);
        }
        let model = Import::named_bytes("parents.blend", file.finish(), registry())
            .run()
            .expect("empties are read");
        assert_eq!(model.nodes.len() as u64, OBJECTS, "ring: {ring}");
    }
}
