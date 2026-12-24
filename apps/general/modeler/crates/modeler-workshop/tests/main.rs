use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use modeler_assistant::order;
use modeler_project::Author;
use modeler_view::Studio;
use modeler_workshop::{Base, Line, Made, Shown, Standing, Workshop};
use rikka_rk3d::Document;
use rikka_tool::Reply;
use serde_json::{Value, json};

struct Bench {
    workshop: Workshop,
    shown: Receiver<Shown>,
    folder: tempfile::TempDir,
}

impl Bench {
    fn new() -> Bench {
        let folder = tempfile::tempdir().unwrap();
        let (told, shown) = channel();
        let workshop = Workshop::with_studio(
            folder.path().join("history"),
            move |shown| told.send(shown).unwrap(),
            || {
                let renderer = rikka_test_renderer::fluid_renderer("modeler-workshop")
                    .map_err(|error| error.to_string())?;
                let (lock, renderer) = renderer.split();
                std::mem::forget(lock);
                Studio::with_renderer(renderer)
            },
        );
        Bench {
            workshop: workshop.unwrap(),
            shown,
            folder,
        }
    }

    fn path(&self, name: &str) -> String {
        self.folder.path().join(name).to_string_lossy().into_owned()
    }

    fn call(&self, tool: &str, input: Value) -> Result<Reply, String> {
        let (answer, answered) = channel();
        let order = order(tool, input)?;
        self.workshop.order(Author::Agent, order, move |reply| {
            answer.send(reply).unwrap()
        });
        answered.recv().unwrap()
    }

    fn told(&self, tool: &str, input: Value) -> String {
        let reply = self
            .call(tool, input)
            .unwrap_or_else(|error| panic!("{tool}: {error}"));
        reply.text().to_owned()
    }
}

type Told<T> = Result<T, String>;

impl Bench {
    fn change(
        &self,
        name: &str,
        base: Base,
        make: impl FnOnce(&Document) -> Told<Document> + Send + 'static,
    ) -> Told<Made> {
        let (answer, answered) = channel();
        let answer = move |made| answer.send(made).unwrap();
        self.workshop.change(name, base, None, make, answer);
        answered.recv().unwrap()
    }

    fn latest(&self, name: &str) -> Arc<Document> {
        let mut shown = self.shown.iter();
        shown.find(|shown| shown.change() == name).unwrap().document
    }
}

#[test]
fn a_figure_is_dressed_painted_checked_saved_and_exported() {
    let bench = Bench::new();
    let path = bench.path("figure.rk3d");
    let made = bench.told(
        "new",
        json!({ "path": path, "name": "Rin", "body": "female" }),
    );
    assert!(
        made.contains("body/skin") && made.contains("saved"),
        "{made}"
    );
    let shown = bench.shown.recv().unwrap();
    assert_eq!(shown.document.info.name, "Rin");

    let measured = bench.told(
        "measure",
        json!({ "part": "body/skin", "where": ["chest", "waist"], "sections": { "axis": "y", "at": [1.13] } }),
    );
    assert_eq!(measured.matches("around]").count(), 1, "{measured}");

    let edited = bench
        .call(
            "edit",
            json!({
                "name": "Shirt",
                "steps": [
                    { "op": "shape.cover", "part": "casual/shirt", "from": "body/skin", "slot": "top",
                      "where": ["chest", "waist", "shoulders", "upper-arms"], "gap": 0.006, "even": 3,
                      "material": "shirt" },
                    { "op": "fit.clear", "part": "casual/shirt" },
                    { "op": "fit.hide", "part": "casual/shirt" },
                    { "op": "uv.unwrap", "part": "casual/shirt" },
                    { "op": "paint.layer", "material": "casual#shirt", "layer": "ground",
                      "content": { "kind": "color", "color": "#3366cc" } },
                    { "op": "outfit.set", "outfit": "casual", "default": true },
                ],
                "view": { "width": 512 },
            }),
        )
        .unwrap();
    assert_eq!(edited.images().len(), 1);
    assert!(
        edited.text().contains("+ casual/shirt"),
        "{}",
        edited.text()
    );
    assert!(!edited.text().contains("New problems"), "{}", edited.text());

    let shown = bench.shown.recv().unwrap();
    assert!(shown.is_modified && shown.change() == "Shirt");
    let sunk = bench.told(
        "edit",
        json!({ "name": "Shrink", "steps": [
            { "op": "mesh.move", "part": "casual/shirt", "raise": -0.02 },
        ] }),
    );
    assert!(
        sunk.contains("New problems") && sunk.contains("sinks in"),
        "{sunk}"
    );
    assert!(
        bench
            .told("history", json!({ "action": "undo" }))
            .contains("Shirt")
    );
    let list = bench.told("history", json!({ "action": "list" }));
    assert!(list.contains("← here") && list.contains("Shrink"), "{list}");
    bench.told("history", json!({ "action": "redo" }));
    let kept = bench.told(
        "history",
        json!({ "action": "restore", "index": 1, "part": "casual/shirt" }),
    );
    assert!(kept.contains("points moved up to 20.0 mm"), "{kept}");

    let copied = bench.told(
        "edit",
        json!({ "name": "Spare", "steps": [
            { "op": "part.copy", "part": "casual/shirt", "to": "spare/shirt" },
            { "op": "part.set", "part": "casual/shirt", "name": "Shirt" },
        ] }),
    );
    assert!(
        copied.contains("+ spare/shirt") && copied.contains("casual/parts/shirt"),
        "{copied}"
    );
    let pose = shown.document.poses.keys().next_back().unwrap();
    let place = |pose: Option<&str>| {
        bench.told(
            "measure",
            json!({ "part": "spare/shirt", "to": "body/skin", "pose": pose }),
        )
    };
    assert_ne!(place(None), place(Some(pose.as_str())));
    let refused = bench.call(
        "measure",
        json!({ "part": "spare/shirt", "to": "casual/shirt", "pose": pose.as_str() }),
    );
    assert!(refused.unwrap_err().contains("does not wear"));

    bench.told("save", json!({}));
    for name in [
        "figure.vrm",
        "figure.pmx",
        "figure.glb",
        "figure.fbx",
        "figure.unitypackage",
    ] {
        let path = bench.path(name);
        let wrote = bench.told("export", json!({ "path": path }));
        assert!(wrote.starts_with("Wrote"), "{wrote}");
        assert!(std::fs::metadata(&path).unwrap().len() > 100_000, "{name}");
    }
    let refused = bench.call("export", json!({ "path": bench.path("figure.xyz") }));
    assert!(refused.unwrap_err().contains("vrm"));
}

#[test]
fn a_picture_is_hung_compared_and_projected() {
    let bench = Bench::new();
    let mut pixels = vec![0u8; 200 * 200 * 4];
    for y in 50..150 {
        for x in 50..150 {
            pixels[(y * 200 + x) * 4..][..4].copy_from_slice(&[200, 40, 40, 255]);
        }
    }
    let image = rikka_image::Image::from_rgba8(200, 200, pixels).unwrap();
    let picture = bench.path("front.png");
    std::fs::write(&picture, image.encode(rikka_image::Png).unwrap()).unwrap();
    bench.told(
        "new",
        json!({ "path": bench.path("box.rk3d"), "name": "Box" }),
    );
    bench.told(
        "edit",
        json!({ "name": "Box", "steps": [
            { "op": "shape.box", "part": "body/box", "at": [0, 0.5, 0], "size": [1, 1, 1] },
            { "op": "uv.unwrap", "part": "body/box" },
        ] }),
    );
    let hung = bench.told(
        "reference",
        json!({ "reference": "front", "path": picture }),
    );
    assert!(hung.contains("2.000 × 2.000 m"), "{hung}");
    let compared = bench
        .call("view", json!({ "reference": "front", "compare": true }))
        .unwrap();
    assert!(
        compared.text().contains("Outlines agree on 9") || compared.text().contains("100 %"),
        "{}",
        compared.text()
    );
    bench.told(
        "edit",
        json!({ "name": "Print", "steps": [
            { "op": "paint.layer", "material": "box", "layer": "print",
              "content": { "kind": "projection", "reference": "front" } },
        ] }),
    );
    let layout = bench.call("view", json!({ "uv": "box" })).unwrap();
    assert_eq!(layout.images().len(), 1);
    let refused = bench
        .call("view", json!({ "reference": "side" }))
        .unwrap_err();
    assert!(refused.contains("front"), "{refused}");
}

#[test]
fn work_after_the_last_save_survives_closing() {
    let bench = Bench::new();
    let path = bench.path("box.rk3d");
    bench.told("new", json!({ "path": path, "name": "Box" }));
    let shape =
        json!({ "op": "shape.box", "part": "body/box", "at": [0, 0, 0], "size": [1, 1, 1] });
    bench.told("edit", json!({ "name": "Box", "steps": [shape] }));
    let refused = bench.call("open", json!({ "path": path })).unwrap_err();
    assert!(refused.contains("unsaved"), "{refused}");

    drop(bench.workshop);
    let (told, _shown) = channel();
    let told = Arc::new(Mutex::new(told));
    let again = Workshop::with_studio(
        bench.folder.path().join("history"),
        move |shown| {
            let _ = told.lock().unwrap().send(shown);
        },
        || Err("no GPU here".to_owned()),
    );
    let bench = Bench {
        workshop: again.unwrap(),
        ..bench
    };
    let opened = bench.told("open", json!({ "path": path }));
    assert!(opened.contains("entry 0 of 1"), "{opened}");
    bench.told("history", json!({ "action": "redo" }));
    assert!(bench.told("model", json!({})).contains("body/box"));
    assert!(
        bench
            .call("view", json!({}))
            .unwrap_err()
            .contains("no GPU here")
    );
}

#[test]
fn the_person_and_the_agent_change_one_model() {
    let bench = Bench::new();
    let path = bench.path("two.rk3d");
    bench.told("new", json!({ "path": path, "name": "Two" }));
    let shape = |part: &str, at: f32| json!({ "op": "shape.box", "part": part, "at": [at, 0, 0], "size": [1, 1, 1] });
    bench.told(
        "edit",
        json!({ "name": "Boxes", "steps": [shape("body/left", 2.0), shape("body/right", -2.0)] }),
    );
    let base = bench.latest("Boxes");
    let lift = |place: &'static str, line: &mut Line| {
        let place: rikka_rk3d::PartRef = place.parse().unwrap();
        let make = move |document: &Document| {
            let mut mesh = document.part(&place).unwrap().edited_mesh().to_polymesh();
            for position in &mut mesh.positions {
                position.y += 1.0;
            }
            modeler_edit::with_mesh(document, &place, mesh)
        };
        let (base, ticket) = line.hand_in();
        let made = bench.change("Lift", base, make);
        (line.settle(&ticket, &made), made)
    };
    bench.told(
        "edit",
        json!({ "name": "Push", "steps": [
            { "op": "mesh.move", "part": "body/right", "by": [0, 0, 3] },
        ] }),
    );
    let mut line = Line::new(Arc::clone(&base));
    let (standing, made) = lift("body/left", &mut line);
    assert!(standing == Standing::Apart && made.unwrap().is_joined);
    let both = bench.latest("Lift");
    let middle = |place: &str| {
        let mesh = &both.part(&place.parse().unwrap()).unwrap().mesh;
        mesh.positions.iter().sum::<glam::Vec3>() / mesh.point_count() as f32
    };
    assert!(middle("body/left").distance(glam::Vec3::new(2.0, 1.0, 0.0)) < 1e-4);
    assert!(middle("body/right").distance(glam::Vec3::new(-2.0, 0.0, 3.0)) < 1e-4);

    lift("body/left", &mut line).1.unwrap();
    let lifted = bench.shown.iter().find(|shown| {
        let left = shown.document.part(&"body/left".parse().unwrap()).unwrap();
        left.mesh.positions.iter().all(|at| at.y > 1.4)
    });
    line.follow(lifted.unwrap().document);
    let (standing, made) = lift("body/right", &mut line);
    assert!(standing == Standing::Level && !made.unwrap().is_joined);

    let mut late = Line::new(base);
    let (standing, refused) = lift("body/right", &mut late);
    let refused = refused.unwrap_err();
    assert_eq!(standing, Standing::Apart);
    assert!(refused.contains("both changed body/right"), "{refused}");
    let chained = lift("body/right", &mut late).1.unwrap_err();
    assert!(chained.contains("was refused"), "{chained}");
    let told = bench.told("history", json!({ "action": "list" }));
    assert!(
        told.contains("the person made") && told.contains("\"Lift\" by the person"),
        "{told}"
    );
    assert!(!bench.told("model", json!({})).contains("the person made"));
}

#[test]
fn a_drawing_stays_on_the_surface_and_beside_what_the_agent_paints() {
    let bench = Bench::new();
    let path = bench.path("drawn.rk3d");
    bench.told("new", json!({ "path": path, "name": "Drawn" }));
    bench.told(
        "edit",
        json!({ "name": "Box", "steps": [
            { "op": "shape.box", "part": "body/box", "at": [0, 0, 0], "size": [1, 1, 1],
              "material": "wood" },
            { "op": "uv.unwrap", "part": "body/box", "angle": 40 },
            { "op": "paint.layer", "material": "wood", "layer": "hand", "name": "Hand",
              "content": { "kind": "drawing" } },
            { "op": "paint.set", "material": "wood", "size": 64 },
        ] }),
    );
    let base = bench.latest("Box");
    let wood = &base.body.materials.materials[&rikka_rk3d::Key::new("wood").unwrap()];
    let paint = wood.paint.as_deref().unwrap();
    let sheet = modeler_edit::layers(paint, rikka_rk3d::TextureSlot::BaseColor)[0]
        .drawing()
        .unwrap()
        .key
        .clone();
    let listed = bench.told("model", json!({ "list": "materials" }));
    assert!(
        listed.contains("hand \"Hand\"") && listed.contains("drawn by hand"),
        "{listed}"
    );

    bench.told(
        "edit",
        json!({ "name": "Red", "steps": [
            { "op": "paint.layer", "material": "wood", "layer": "red", "below": "hand",
              "content": { "kind": "color", "color": "#ff0000" } },
        ] }),
    );
    let half: Vec<u8> = (0..64 * 64)
        .flat_map(|place| {
            if place % 64 < 32 {
                [0, 0, 255, 255]
            } else {
                [0; 4]
            }
        })
        .collect();
    let drawn = rikka_image::Image::from_rgba8(64, 64, half).unwrap();
    let drawn: Vec<u8> = drawn.encode(rikka_image::Png).unwrap();
    let draw = || {
        let (key, drawn) = (sheet.clone(), drawn.clone());
        move |document: &Document| {
            let mut document = document.clone();
            let images = &mut document.body.materials.images;
            images.get_mut(&key).unwrap().bytes = drawn.into();
            Ok(document)
        }
    };
    let made = bench.change("Drew", Arc::clone(&base).into(), draw());
    assert!(made.unwrap().is_joined);
    let both = bench.latest("Drew");
    let shown = |document: &Document| {
        let materials = &document.body.materials;
        let wood = &materials.materials[&rikka_rk3d::Key::new("wood").unwrap()];
        let image = &wood.textures[&rikka_rk3d::TextureSlot::BaseColor].image;
        let pixels = rikka_image::Image::from_bytes(&materials.images[&image.key].bytes).unwrap();
        let pixels: Vec<[u8; 4]> = pixels.rgba8().as_chunks::<4>().0.to_vec();
        let count = |color: [u8; 4]| pixels.iter().filter(|pixel| **pixel == color).count();
        (count([0, 0, 255, 255]), count([255, 0, 0, 255]))
    };
    let (blue, red) = shown(&both);
    assert!(blue > 500 && red > 500, "{blue} blue and {red} red");

    let before = both.body.materials.images[&sheet].bytes.clone();
    let lay_out = |name: &str| {
        bench.told(
            "edit",
            json!({ "name": name, "steps": [
                { "op": "uv.unwrap", "part": "body/box", "angle": 40, "margin": 0.08 },
            ] }),
        );
        bench.latest(name)
    };
    let after = lay_out("Laid out");
    assert_ne!(after.body.materials.images[&sheet].bytes, before);
    let (blue, red) = shown(&after);
    assert!(blue > 300 && red > 300, "{blue} blue and {red} red");

    bench.told("history", json!({ "action": "undo", "steps": 2 }));
    let red = bench.latest("Red");
    lay_out("Laid out first");
    let mut line = Line::new(red);
    for _ in 0..2 {
        let (base, ticket) = line.hand_in();
        let made = bench.change("Drew late", base, draw());
        assert_eq!(line.settle(&ticket, &made), Standing::Apart);
        let late = bench.latest("Drew late");
        assert_eq!(late.body.materials, after.body.materials);
        assert_eq!(late.body.parts, after.body.parts);
    }
}
