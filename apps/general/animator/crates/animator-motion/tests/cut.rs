use animator_motion::{CameraFile, CameraMotion, Cut, CutKey, Error};

fn cut(frame: u32, item: Option<&str>) -> CutKey {
    CutKey {
        frame,
        cut: item.map_or(Cut::Scene, |name| Cut::Item(name.to_owned())),
    }
}

fn switching() -> CameraMotion {
    let mut motion = CameraMotion::default();
    motion.cuts_mut().insert(cut(30, Some("Close-up")));
    motion.cuts_mut().insert(cut(60, None));
    motion.cuts_mut().insert(cut(90, Some("Phone camera")));
    motion
}

#[test]
fn cuts_hold_from_their_frame_until_the_next() {
    let motion = switching();
    assert_eq!(motion.cut_at(0.0), &Cut::Scene, "before the first cut");
    assert_eq!(motion.cut_at(1.0), &Cut::Item("Close-up".to_owned()));
    assert_eq!(
        motion.cut_at(59.0 / 30.0),
        &Cut::Item("Close-up".to_owned())
    );
    assert_eq!(motion.cut_at(2.0), &Cut::Scene);
    assert_eq!(motion.cut_at(100.0), &Cut::Item("Phone camera".to_owned()));
    assert_eq!(motion.last_frame(), 90);
    assert!(!motion.is_empty());
}

#[test]
fn cuts_round_trip_and_refuse_blank_names() {
    let motion = switching();
    let json = serde_json::to_value(CameraFile::from_motion(&motion)).expect("writes");
    assert_eq!(json["cuts"][1], serde_json::json!({ "frame": 60 }));
    let file: CameraFile = serde_json::from_value(json.clone()).expect("parses");
    assert_eq!(file.motion().expect("loads"), motion);
    let mut blank = json;
    blank["cuts"][0]["item"] = " ".into();
    let file: CameraFile = serde_json::from_value(blank).expect("parses");
    assert!(matches!(
        file.motion(),
        Err(Error::Unnamed { frame: 30, .. })
    ));
}

#[test]
fn renaming_item_rewrites_cuts() {
    let mut motion = switching();
    assert!(motion.rename_item("Close-up", "Wide"));
    assert_eq!(motion.cut_at(1.0), &Cut::Item("Wide".to_owned()));
    assert_eq!(motion.cut_at(100.0), &Cut::Item("Phone camera".to_owned()));
    assert_eq!(motion.cuts().keys(&()).len(), 3);
    assert!(!motion.rename_item("Close-up", "Wide"));
}
