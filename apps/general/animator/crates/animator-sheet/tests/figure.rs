use animator_body::{Faces, Panel};
use animator_motion::{HumanMotion, MorphKey, Morphs, Take};
use animator_sheet::{BoneDisplay, GroupKind, Listing, Sheet};
use animator_wardrobe::ShownKey;
use rikka_mmd::{
    Pmx, PmxBone, PmxDisplayFrame, PmxDisplayTarget, PmxMorph, PmxOffsets, PmxPanel, VmdBoneFrame,
    VmdCurve, VmdInterpolation, VmdPropertyFrame,
};
use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{ModelBuilder, Node};

fn bone(name: &str) -> PmxBone {
    PmxBone {
        name: name.into(),
        ..PmxBone::default()
    }
}

fn morph(name: &str, panel: PmxPanel) -> PmxMorph {
    PmxMorph {
        name: name.into(),
        english_name: String::new(),
        panel,
        offsets: PmxOffsets::Group(Vec::new()),
    }
}

fn keyed(bone: &str, frame: u32) -> VmdBoneFrame {
    VmdBoneFrame {
        bone: bone.into(),
        frame,
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        interpolation: VmdInterpolation::default(),
        physics_off: false,
    }
}

fn pmx() -> Pmx {
    Pmx {
        bones: vec![bone("センター"), bone("首"), bone("操作中心")],
        morphs: vec![
            morph("あ", PmxPanel::Mouth),
            morph("まばたき", PmxPanel::Eye),
            morph("隠し", PmxPanel::Hidden),
            morph("内部", PmxPanel::Hidden),
        ],
        display_frames: vec![
            PmxDisplayFrame {
                name: "センター".into(),
                targets: vec![PmxDisplayTarget::Bone(0)],
                ..PmxDisplayFrame::default()
            },
            PmxDisplayFrame {
                name: "表情".into(),
                special: true,
                targets: vec![PmxDisplayTarget::Morph(0), PmxDisplayTarget::Morph(1)],
                ..PmxDisplayFrame::default()
            },
            PmxDisplayFrame {
                name: "空".into(),
                ..PmxDisplayFrame::default()
            },
        ],
        ..Pmx::default()
    }
}

fn faces() -> Faces {
    let mut builder = ModelBuilder::new();
    builder.add_node(Node::new("root"));
    let mut model = builder.finish().expect("one node is a model");
    model.extensions.insert(pmx());
    Faces::from_model(&model)
}

fn motion() -> Take {
    Take {
        bones: [
            keyed("センター", 30),
            keyed("センター", 0),
            keyed("首", 15),
            keyed("しっぽ", 5),
        ]
        .into_iter()
        .collect(),
        switches: [VmdPropertyFrame {
            frame: 0,
            visible: true,
            ik: Vec::new(),
        }]
        .into_iter()
        .collect(),
        ..Take::default()
    }
}

fn take() -> Take {
    Take {
        morphs: morphs(),
        human: Some(HumanMotion::default()),
        ..motion()
    }
}

fn everything(_: &str) -> bool {
    true
}

fn morphs() -> Morphs {
    [("あ", 12), ("隠し", 3), ("ないもの", 40)]
        .into_iter()
        .map(|(morph, frame)| MorphKey {
            morph: morph.into(),
            frame,
            weight: 1.0,
            curve: VmdCurve::LINEAR,
        })
        .collect()
}

fn kinds(sheet: &Sheet) -> Vec<GroupKind> {
    sheet
        .groups()
        .iter()
        .map(|group| group.kind.clone())
        .collect()
}

fn names(sheet: &Sheet, at: usize) -> Vec<String> {
    sheet.groups()[at]
        .tracks
        .iter()
        .map(|track| track.name().to_owned())
        .collect()
}

#[test]
fn sheet_groups_by_display_frame_and_panel() {
    let display = BoneDisplay::from_pmx(&pmx());
    let listing = Listing::Bones {
        display: &display,
        shown: &everything,
    };
    let sheet = Sheet::of_take(listing, &faces(), &take());
    assert_eq!(
        kinds(&sheet),
        [
            GroupKind::Switches,
            GroupKind::Listed("センター".into()),
            GroupKind::Unlisted,
            GroupKind::Morphs(Panel::Eye),
            GroupKind::Morphs(Panel::Mouth),
            GroupKind::Morphs(Panel::Other),
            GroupKind::Unmatched,
        ]
    );
    assert_eq!(sheet.groups()[0].keys, [0]);
    assert_eq!(sheet.groups()[1].tracks[0].keys, [0, 30]);
    assert_eq!(names(&sheet, 2), ["首"], "keyed but on no display frame");
    assert_eq!(names(&sheet, 3), ["まばたき"], "listed though never keyed");
    assert_eq!(sheet.groups()[4].tracks[0].keys, [12]);
    assert_eq!(
        names(&sheet, 5),
        ["隠し"],
        "a hidden morph shows once keyed"
    );
    assert_eq!(
        names(&sheet, 6),
        ["しっぽ", "ないもの"],
        "keyed for a bone or morph the model lacks"
    );
    assert_eq!(sheet.groups()[6].keys, [5, 40]);
    assert_eq!(sheet.keys(), [0, 3, 5, 12, 15, 30, 40]);
    assert_eq!(sheet.next_key(12), Some(15));
    assert_eq!(sheet.next_key(13), Some(15));
    assert_eq!(sheet.next_key(40), None);
    assert_eq!(sheet.previous_key(15), Some(12));
    assert_eq!(sheet.previous_key(0), None);
    assert_eq!(sheet.last_key(), Some(40));
}

#[test]
fn keyed_materials_list_under_the_outfit() {
    let mut dressed = take();
    dressed.outfit.rest("靴", false);
    let undressed = Sheet::of_take(Listing::Parts, &faces(), &dressed);
    assert!(!kinds(&undressed).contains(&GroupKind::Outfit));
    dressed.outfit.keys.insert(ShownKey {
        material: "上着".into(),
        frame: 20,
        shown: false,
    });
    let sheet = undressed.retaken(Listing::Parts, &faces(), &take(), &dressed);
    assert_eq!(kinds(&sheet)[..2], [GroupKind::Parts, GroupKind::Outfit]);
    assert_eq!(names(&sheet, 1), ["上着"]);
    assert_eq!(sheet.groups()[1].keys, [20]);
}
