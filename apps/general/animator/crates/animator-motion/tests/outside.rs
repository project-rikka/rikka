use animator_motion::{
    CameraFile, CameraMotion, Error, FollowKey, OutsideParent, OutsideParentKey, ParentSubject,
    Take, TakeFile,
};
use animator_prop::Anchor;
use serde_json::json;

fn hand() -> Anchor {
    Anchor {
        figure: "ミク".into(),
        bone: "右手首".into(),
    }
}

fn parented() -> Take {
    Take {
        outside_parents: [
            OutsideParentKey {
                subject: ParentSubject::Root,
                frame: 10,
                parent: OutsideParent::Bone(hand()),
            },
            OutsideParentKey {
                subject: ParentSubject::Root,
                frame: 40,
                parent: OutsideParent::Unset,
            },
            OutsideParentKey {
                subject: ParentSubject::Bone("センター".into()),
                frame: 0,
                parent: OutsideParent::Ground,
            },
        ]
        .into_iter()
        .collect(),
        ..Take::default()
    }
}

#[test]
fn outside_parents_step_from_their_keys() {
    let take = parented();
    let root = ParentSubject::Root;
    assert_eq!(take.outside_parent_at(&root, 9.9), &OutsideParent::Unset);
    assert_eq!(
        take.outside_parent_at(&root, 10.0),
        &OutsideParent::Bone(hand())
    );
    assert_eq!(
        take.outside_parent_at(&root, 39.5),
        &OutsideParent::Bone(hand())
    );
    assert_eq!(take.outside_parent_at(&root, 40.0), &OutsideParent::Unset);
    let active: Vec<_> = take.outside_parents_at(20.0).collect();
    assert_eq!(active.len(), 2);
    assert!(!take.is_still());
    assert_eq!(take.last_frame(), 40);
}

#[test]
fn outside_parents_round_trip_and_refuse_unnamed_bones() {
    let take = parented();
    let json = serde_json::to_value(TakeFile::from_take(&take)).expect("a take serializes");
    let file: TakeFile = serde_json::from_value(json.clone()).expect("parses");
    assert_eq!(file.take().ok(), Some(take));

    let mut unnamed = json;
    unnamed["outside_parents"][0]["parent"] = json!({"kind": "bone", "figure": "", "bone": "頭"});
    let file: TakeFile = serde_json::from_value(unnamed).expect("an unnamed figure parses");
    assert!(matches!(file.take(), Err(Error::Unnamed { .. })));
}

#[test]
fn camera_follows_round_trip_and_hold() {
    let mut motion = CameraMotion::default();
    motion.follows_mut().insert(FollowKey {
        frame: 15,
        anchor: Some(hand()),
    });
    motion.follows_mut().insert(FollowKey {
        frame: 45,
        anchor: None,
    });
    assert!(!motion.is_empty());
    assert_eq!(motion.follow_at(14.0 / 30.0), None);
    assert_eq!(motion.follow_at(15.0 / 30.0), Some(&hand()));
    assert_eq!(motion.follow_at(44.0 / 30.0), Some(&hand()));
    assert_eq!(motion.follow_at(45.0 / 30.0), None);
    assert_eq!(motion.last_frame(), 45);

    let json = serde_json::to_value(CameraFile::from_motion(&motion)).expect("serializes");
    let file: CameraFile = serde_json::from_value(json).expect("parses");
    assert_eq!(file.motion().ok(), Some(motion));
}
