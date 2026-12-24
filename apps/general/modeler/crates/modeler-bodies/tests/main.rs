use modeler_bodies::Body;
use modeler_check::{Asked, Level, check};
use modeler_figure::{Bones, worn};
use rikka_model::Bounds;

#[test]
fn both_bodies_are_whole_and_look_forwards() {
    for (name, body) in [("female", Body::Female), ("male", Body::Male)] {
        let document = body.figure("Someone").unwrap();
        let findings = check(&document, &Asked::default());
        let errors: Vec<String> = findings
            .iter()
            .filter(|finding| finding.level() == Level::Error)
            .map(ToString::to_string)
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:#?}");
        let bones = Bones::of(&document);
        let head = |bone: &str| {
            let bone = bones.named(bone, None).expect(bone);
            bones.get(&bone).unwrap().head()
        };
        assert!(head("leftToes").z > head("leftFoot").z + 0.05);
        assert!(head("leftHand").x > 0.3 && head("rightHand").x < -0.3);
        assert_eq!(
            bones.partner(&bones.named("leftHand", None).unwrap()),
            bones.named("rightHand", None).as_ref()
        );
        let surfaces = worn(&document, None).unwrap();
        let points = surfaces
            .iter()
            .flat_map(|surface| surface.positions.iter().copied());
        let bounds = Bounds::from_points(points);
        assert!(
            bounds.min.y.abs() < 0.02 && (1.4..1.9).contains(&bounds.max.y),
            "{name}: {bounds:?}"
        );
        let skin = document.part(&"body/skin".parse().unwrap()).unwrap();
        let parted: usize = skin
            .mesh
            .regions
            .values()
            .map(|region| region.faces.len())
            .sum();
        assert_eq!(parted, skin.mesh.face_count(), "every face has one area");
        for region in ["chest", "hips", "upper-legs", "left-hand", "feet"] {
            assert!(
                skin.mesh.regions[region].faces.len() > 20,
                "{name} {region}"
            );
        }
        assert!(document.poses.len() >= 8 && document.body.expressions.len() >= 14);
    }
}

#[test]
fn every_figure_is_a_model_of_its_own() {
    let one = Body::Female.figure("One").unwrap();
    let other = Body::Female.figure("Other").unwrap();
    assert_ne!(one.info.id, other.info.id);
}
