use rikka_model_core::{Error, Export, ImportOptions, Limit, Limits, Model, Requirement, Warning};

use crate::support::{data, read, read_with, registry};

const HEADER: &str = "HIERARCHY\nROOT Hips\n{\n\tOFFSET 0 0 0\n\tCHANNELS 3 Zrotation Xrotation Yrotation\n}\nMOTION\n";

#[test]
fn keyframes_beyond_the_limit_are_refused() {
    let limits = Limits {
        max_keyframes: 5,
        ..Limits::default()
    };
    match read_with(data("walk.bvh"), ImportOptions::new().limits(limits)) {
        Err(Error::LimitsExceeded {
            limit: Limit::Keyframes,
            ..
        }) => {}
        other => panic!("expected a keyframe limit, got {other:?}"),
    }
}

#[test]
fn deep_nesting_is_charged_before_it_is_held() {
    let depth = 200_000;
    let mut text = String::from("HIERARCHY\nROOT Root\n{\n");
    for level in 0..depth {
        text.push_str(&format!("JOINT J{level}\n{{\nOFFSET 0 1 0\n"));
    }
    for _ in 0..=depth {
        text.push_str("}\n");
    }
    let limits = Limits {
        max_total_bytes: 64 * 1024,
        ..Limits::default()
    };
    match read_with(text.into_bytes(), ImportOptions::new().limits(limits)) {
        Err(Error::LimitsExceeded {
            limit: Limit::TotalBytes,
            ..
        }) => {}
        other => panic!("expected a size limit, got {other:?}"),
    }
}

#[test]
fn declared_frames_are_not_trusted() {
    let text = format!("{HEADER}Frames: 18446744073709551615\nFrame Time: 0.1\n0 0 0\n10 0 0\n");
    let model = read(text.into_bytes()).expect("the frames present are read");
    assert_eq!(model.animations[0].channels[0].track.len(), 2);
    assert!(
        model.warnings.iter().any(
            |warning| matches!(warning, Warning::Repaired(text) if text.contains("ends after 2"))
        ),
        "{:?}",
        model.warnings
    );
}

#[test]
fn malformed_files_are_damaged() {
    let cases = [
        (
            "unknown channel",
            "HIERARCHY\nROOT Hips\n{\n\tCHANNELS 1 Wrotation\n}\n".to_owned(),
        ),
        (
            "unclosed joint",
            "HIERARCHY\nROOT Hips\n{\n\tOFFSET 0 0 0\n".to_owned(),
        ),
        (
            "no root",
            "HIERARCHY\nMOTION\nFrames: 0\nFrame Time: 0.1\n".to_owned(),
        ),
        (
            "short offset",
            "HIERARCHY\nROOT Hips\n{\n\tOFFSET 0 0\n}\n".to_owned(),
        ),
        (
            "value",
            format!("{HEADER}Frames: 1\nFrame Time: 0.1\n0 nan 0\n"),
        ),
        (
            "frame time",
            format!("{HEADER}Frames: 2\nFrame Time: -1\n0 0 0\n0 0 0\n"),
        ),
    ];
    for (what, text) in cases {
        match read(text.into_bytes()) {
            Err(Error::Damaged(_)) => {}
            other => panic!("{what}: expected a damaged file, got {other:?}"),
        }
    }
}

#[test]
fn writing_without_nodes_is_refused() {
    match Export::new(&Model::default(), registry()).to_bytes("empty.bvh") {
        Err(Error::Unmet {
            requirement: Requirement::Skeleton,
            ..
        }) => {}
        other => panic!("expected an unmet skeleton, got {other:?}"),
    }
}
