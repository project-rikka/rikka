use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use modeler_edit::{Step, Supplies, apply};
use modeler_figure::Bones;
use rikka_image::{Filter, Png};
use rikka_model::ModelFile;
use rikka_model::rk3d::FromFile;
use rikka_rk3d::{
    Document, ElementNames, ElementRef, Hasher, ImageFormat, Key, License, Lineage, ModelId,
    Overwrite, Owner, PartRef, Region, Scope, TextureSlot,
};
use serde_json::{Value, json};

const TEXELS: u32 = 1024;
const MATERIALS: [(&str, &str); 10] = [
    ("mouth", "mouth"),
    ("eye-white", "eye-white"),
    ("eyeline", "eyeline"),
    ("eyelash", "eyelash"),
    ("brow", "brow"),
    ("iris", "iris"),
    ("highlight", "eye-highlight"),
    ("eye-extra", "eye-extra"),
    ("body", "skin"),
    ("face-00-skin", "face"),
];

fn changed(document: &Document, steps: Value) -> Result<Document> {
    let Value::Array(steps) = steps else {
        bail!("steps are a list");
    };
    let steps = steps
        .into_iter()
        .map(|step| {
            let Value::Object(mut fields) = step else {
                return Err("a step is an object".to_owned());
            };
            let op = fields.remove("op").unwrap_or_default();
            Step::read(op.as_str().unwrap_or_default(), fields)
        })
        .collect::<Result<Vec<Step>, String>>()
        .map_err(anyhow::Error::msg)?;
    apply(document, &steps, &Supplies::default())
        .map(|applied| applied.document)
        .map_err(|refusal| anyhow::anyhow!("step {:?}: {}", refusal.step, refusal.reason))
}

fn short(name: &str) -> Option<&'static str> {
    MATERIALS
        .iter()
        .find(|(part, _)| name.contains(part))
        .map(|(_, short)| *short)
}

fn plain(document: &mut Document) -> Result<()> {
    let shown: Vec<Key> = document
        .parts()
        .flat_map(|(_, part)| &part.definition.materials)
        .map(|slot| slot.material.key.clone())
        .collect();
    document
        .body
        .materials
        .materials
        .retain(|key, _| shown.contains(key));
    let materials = &mut document.body.materials;
    for material in materials.materials.values_mut() {
        material
            .textures
            .retain(|slot, _| matches!(slot, TextureSlot::BaseColor | TextureSlot::Shade));
        material.targets = Default::default();
        material.emissive = Default::default();
    }
    let used: Vec<ElementRef> = materials
        .materials
        .values()
        .flat_map(|material| material.images())
        .cloned()
        .collect();
    materials
        .images
        .retain(|key, _| used.iter().any(|image| image.key == *key));
    for image in materials.images.values_mut() {
        let decoded = rikka_image::Image::from_bytes(&image.bytes)?;
        let (width, height) = decoded.dimensions();
        if width.max(height) > TEXELS {
            let smaller = decoded.resize_to_fit(TEXELS, TEXELS, Filter::Lanczos3)?;
            image.bytes = smaller.encode(Png)?.into();
            image.format = ImageFormat::Png;
        }
    }
    let keys = |names: Vec<&Key>| -> Vec<Key> { names.into_iter().cloned().collect() };
    let images = keys(document.body.materials.images.keys().collect());
    let materials = keys(document.body.materials.materials.keys().collect());
    for (names, keys) in [
        (ElementNames::Image, images),
        (ElementNames::Material, materials),
    ] {
        for key in keys {
            let short = short(key.as_str()).unwrap_or("face");
            document.rename_element(names, &ElementRef::body(key), Key::new(short)?)?;
        }
    }
    for (key, material) in &mut document.body.materials.materials {
        material.name = key.to_string();
        material.names.clear();
    }
    for (key, image) in &mut document.body.materials.images {
        image.name = key.to_string();
    }
    Ok(())
}

fn both(bone: &str) -> [String; 2] {
    ["left", "right"].map(|side| format!("{side}{bone}"))
}

fn areas() -> Vec<(&'static str, Vec<String>)> {
    let fingers = |side: &str| -> Vec<String> {
        ["Index", "Middle", "Ring", "Little"]
            .iter()
            .flat_map(|finger| {
                ["Proximal", "Intermediate", "Distal"].map(|joint| format!("{side}{finger}{joint}"))
            })
            .chain(["Metacarpal", "Proximal", "Distal"].map(|joint| format!("{side}Thumb{joint}")))
            .chain([format!("{side}Hand")])
            .collect()
    };
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    vec![
        ("chest", owned(&["chest", "upperChest"])),
        ("waist", owned(&["spine"])),
        ("hips", owned(&["hips"])),
        ("neck", owned(&["neck"])),
        ("shoulders", both("Shoulder").to_vec()),
        ("upper-arms", both("UpperArm").to_vec()),
        ("lower-arms", both("LowerArm").to_vec()),
        ("left-hand", fingers("left")),
        ("right-hand", fingers("right")),
        ("upper-legs", both("UpperLeg").to_vec()),
        ("lower-legs", both("LowerLeg").to_vec()),
        ("feet", [both("Foot"), both("Toes")].concat()),
    ]
}

/// Parts the skin into areas without gaps: a face belongs to the area whose bones hold it most.
fn parted(document: &mut Document) -> Result<()> {
    let bones = Bones::of(document);
    let place = PartRef::new(Owner::Body, Key::new("skin")?);
    let home = Scope::Part(place.clone());
    let areas = areas();
    let mut owners: BTreeMap<ElementRef, usize> = BTreeMap::new();
    for (area, (_, names)) in areas.iter().enumerate() {
        let held = names.iter().filter_map(|name| bones.named(name, None));
        owners.extend(held.map(|bone| (bone, area)));
    }
    let above = |bone: &ElementRef| {
        let mut at = Some(bone.clone());
        while let Some(bone) = at {
            if let Some(area) = owners.get(&bone) {
                return Some(*area);
            }
            at = bones.get(&bone).and_then(|spot| spot.parent.clone());
        }
        None
    };
    let mesh = &mut document
        .part_mut(&place)
        .context("the body has no skin")?
        .mesh;
    let weights = mesh.weights.as_ref().context("the skin has no weights")?;
    let joints: Vec<Option<usize>> = weights
        .joints
        .iter()
        .map(|joint| above(&joint.resolved(&home)))
        .collect();
    let mut faces: Vec<Vec<u32>> = vec![Vec::new(); areas.len()];
    for face in 0..mesh.face_count() {
        let mut shares = vec![0.0f32; areas.len()];
        for corner in mesh.face_corners(face) {
            for (joint, weight) in weights.row(mesh.corners[corner] as usize) {
                if let Some(area) = joints[usize::from(joint)] {
                    shares[area] += weight;
                }
            }
        }
        let most = (0..shares.len()).max_by(|&a, &b| shares[a].total_cmp(&shares[b]));
        faces[most.unwrap_or(0)].push(mesh.faces[face]);
    }
    for ((name, _), faces) in areas.iter().zip(faces) {
        let region = Region {
            name: (*name).to_owned(),
            faces: faces.into(),
        };
        mesh.regions.insert(Key::new(name)?, region);
    }
    Ok(())
}

fn pressed(from: &Path, name: &str) -> Result<Document> {
    let file = ModelFile::new(from);
    let mut document = FromFile::new(&file, rikka_model::registry())
        .convert()?
        .document;
    document.outfits.clear();
    document.info.default_outfit = None;
    document
        .body
        .parts
        .retain(|key, _| !key.as_str().starts_with("hair"));
    document.targets = Default::default();
    document.approvals.clear();
    document.drop_broken_references();
    plain(&mut document)?;
    let ends = tails(&mut document);
    document = changed(&document, ends)?;
    grounded(&mut document);
    let steps = json!([
        { "op": "part.rename", "part": "body/body", "to": "skin" },
        { "op": "part.set", "part": "body/skin", "name": "Body" },
        { "op": "mesh.merge", "part": "body/skin", "distance": 0.0001 },
        { "op": "mesh.quads", "part": "body/skin" },
        { "op": "mesh.quads", "part": "body/face" },
    ]);
    document = changed(&document, steps)?;
    parted(&mut document)?;
    let hands = json!([{
        "op": "part.set", "part": "body/skin",
        "crossings": [["left-hand", "left-hand"], ["right-hand", "right-hand"]],
    }]);
    document = changed(&document, hands)?;
    document = changed(&document, json!([{ "op": "pose.standard" }]))?;
    let places: Vec<PartRef> = document.parts().map(|(place, _)| place).collect();
    for place in places {
        let source = Hasher::new()
            .field(name.as_bytes())
            .field(place.to_string().as_bytes());
        if let Some(part) = document.part_mut(&place) {
            part.mesh.lineage = Lineage::derived(source);
            part.mesh.derived_from = None;
        }
    }
    document.info.id = ModelId::derived(Hasher::new().field(name.as_bytes()));
    document.info.name = name.to_owned();
    document.info.authors = vec!["VRoid Project, pixiv Inc.".to_owned()];
    document.info.license = Some(License {
        name: "CC0 1.0".to_owned(),
        url: Some("https://creativecommons.org/publicdomain/zero/1.0/".to_owned()),
        terms: None,
    });
    Ok(document)
}

/// Lets the bare feet stand on the floor. Shoes lift the figure again.
fn grounded(document: &mut Document) {
    let floor = document
        .parts()
        .flat_map(|(_, part)| part.mesh.positions.iter())
        .map(|position| position.y)
        .fold(f32::INFINITY, f32::min);
    let places: Vec<PartRef> = document.parts().map(|(place, _)| place).collect();
    for place in places {
        if let Some(part) = document.part_mut(&place) {
            for position in part.mesh.positions.edit().iter_mut() {
                position.y -= floor;
            }
        }
    }
    let bones = &mut document.body.skeleton.bones;
    let roots: Vec<ElementRef> = bones
        .iter()
        .filter(|bone| bone.parent.is_none())
        .map(|bone| ElementRef::body(bone.key.clone()))
        .collect();
    let home = Scope::Owner(Owner::Body);
    for bone in bones {
        let parent = bone.parent.as_ref().map(|parent| parent.resolved(&home));
        if parent.is_some_and(|parent| roots.contains(&parent)) {
            bone.translation.y -= floor;
            let own = ElementRef::body(bone.key.clone());
            for pose in document.poses.values_mut() {
                for (posed, transform) in &mut pose.bones {
                    if posed.resolved(&home) == own {
                        transform.translation.y -= floor;
                    }
                }
            }
        }
    }
}

fn tails(document: &mut Document) -> Value {
    let bones = &mut document.body.skeleton.bones;
    let ends: Vec<_> = bones
        .iter()
        .filter(|bone| bone.key.as_str().ends_with("-end"))
        .cloned()
        .collect();
    ends.iter()
        .map(|end| {
            let parent = end.parent.as_ref().map(|parent| &parent.key);
            if let Some(bone) = bones.iter_mut().find(|bone| Some(&bone.key) == parent) {
                bone.tail = Some(end.translation);
            }
            json!({ "op": "rig.remove", "bone": end.key.to_string() })
        })
        .collect()
}

fn main() -> Result<()> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [female, male, folder] = &paths[..] else {
        bail!("usage: modeler-bodies <female.vrm> <male.vrm> <folder>");
    };
    for (from, key, name) in [
        (female, "female", "Female body"),
        (male, "male", "Male body"),
    ] {
        let document =
            pressed(Path::new(from), name).with_context(|| format!("pressing {from}"))?;
        let path = Path::new(folder).join(format!("{key}.rk3d"));
        document.save(&path, Overwrite::Anything)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
