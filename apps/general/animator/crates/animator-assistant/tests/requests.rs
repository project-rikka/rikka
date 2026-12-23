use std::path::PathBuf;

use animator_assistant::{
    Aspect, Change, ExportRequest, ExportSpan, HolderRef, InspectRequest, ItemStep, KeysAction,
    KeysSubject, LiquidShape, LiquidStep, MotionExport, Resting, ScreenShown, ToolRequest,
};
use animator_cloth::PhysicsMode;
use animator_refine::{Dial, Preset};
use serde_json::{Value, json};

use crate::support::ordered;

async fn changes(steps: Value) -> Result<Vec<Change>, String> {
    match ordered("Edit", json!({ "name": "Try", "steps": steps })).await? {
        ToolRequest::Edit(request) => {
            Ok(request.steps.into_iter().map(|step| step.change).collect())
        }
        other => panic!("an edit, not {other:?}"),
    }
}

async fn refusal(step: Value) -> String {
    changes(json!([step])).await.expect_err("the step is wrong")
}

#[tokio::test]
async fn wrong_poses_are_refused_with_the_choices() {
    let pose = |key: Value| json!({ "op": "figure.pose", "figure": "miku", "keys": [key] });
    let error = refusal(pose(
        json!({ "frame": 3, "joints": { "leftLowerArm": { "side": 10 } } }),
    ))
    .await;
    assert!(error.contains("bend, twist"), "{error}");
    for key in [
        json!({ "frame": 3, "joints": { "leftEye": { "bend": 10 } } }),
        json!({ "frame": 0, "gaze": { "eyes": { "both": [1.5, 0.0] } } }),
        json!({ "frame": 0, "gaze": { "eyes": { "middle": [0.0, 0.0] } } }),
        json!({ "frame": 0, "wiggle": 1 }),
    ] {
        refusal(pose(key)).await;
    }
}

#[tokio::test]
async fn every_wrong_step_is_told_at_once() {
    let error = changes(json!([
        { "op": "item.remove", "item": "lamp" },
        { "op": "item.set", "item": "lamp", "scale": -3 },
        { "op": "item.spin", "item": "lamp" },
    ]))
    .await
    .expect_err("two steps are wrong");
    assert!(error.contains('2') && error.contains('3'), "{error}");
    assert!(
        error.contains("scale") && error.contains("item.spin"),
        "{error}"
    );
}

#[tokio::test]
async fn cloth_switches_the_physics_mode_alone() {
    let cloth =
        |field: &str, value: Value| json!({ "op": "figure.cloth", "figure": "miku", field: value });
    let changes = changes(json!([cloth("physics", json!("bones"))]))
        .await
        .expect("a mode switch reads");
    assert!(
        matches!(
            changes.as_slice(),
            [Change::Cloth { physics: Some(PhysicsMode::Bones), gravity: None, pieces, .. }]
                if pieces.is_empty()
        ),
        "{changes:?}"
    );
    let error = refusal(cloth("physics", json!("rigid"))).await;
    assert!(error.contains("mesh") && error.contains("bones"), "{error}");
    refusal(cloth("gravity", json!(3.0))).await;
}

#[tokio::test]
async fn steps_read_into_changes() {
    let changes = changes(json!([
        { "op": "item.add_board", "name": "Sign", "width": 2 },
        { "op": "item.attach", "item": "Sign", "to": { "figure": "miku", "hand": "left" } },
        { "op": "item.screen", "item": "Sign", "mirror": true },
        { "op": "liquid.add", "name": "Rain", "shape": "shower", "launch": [0, 3, 0] },
        { "op": "figure.take_off", "figure": "miku", "parts": ["top"], "how": "lay" },
        { "op": "keys.shift", "subject": "Sign", "by": 5, "lanes": ["x"], "from": 10 },
    ]))
    .await
    .expect("every step reads");
    assert!(matches!(
        &changes[1],
        Change::Item(ItemStep::Attach { to: HolderRef::Hand { figure, .. }, .. }) if figure == "miku"
    ));
    assert!(matches!(
        &changes[2],
        Change::Item(ItemStep::Screen { change, .. }) if change.shown == Some(ScreenShown::Mirror)
    ));
    assert!(matches!(
        &changes[3],
        Change::Liquid(LiquidStep::Add { change, .. })
            if change.shape == Some(LiquidShape::Shower) && change.launch.at == Some([0.0, 3.0, 0.0])
    ));
    assert!(matches!(
        &changes[4],
        Change::TakeOff(change) if change.how == Resting::Lay { on: None } && !change.copy
    ));
    match &changes[5] {
        Change::Keys(request) => {
            assert_eq!(request.subject, KeysSubject::Named("Sign".into()));
            assert_eq!(request.action, KeysAction::Shift(5));
            assert_eq!((request.span.from, request.span.lanes.len()), (Some(10), 1));
        }
        other => panic!("a shift, not {other:?}"),
    }
    let error = refusal(json!({
        "op": "figure.take_off", "figure": "miku", "parts": ["top"], "how": "hang"
    }))
    .await;
    assert!(error.contains("`on`"), "{error}");
}

#[tokio::test]
async fn reads_and_files_take_their_arguments() {
    assert_eq!(
        ordered(
            "Inspect",
            json!({ "subject": "miku", "aspects": ["pose", "holds"], "frame": 12 })
        )
        .await,
        Ok(ToolRequest::Inspect(InspectRequest {
            subject: "miku".into(),
            aspects: vec![Aspect::Pose, Aspect::Holds],
            frame: Some(12),
        }))
    );
    assert_eq!(
        ordered("Open", json!({ "path": "/scenes/dance.ranimate" })).await,
        Ok(ToolRequest::Open {
            path: PathBuf::from("/scenes/dance.ranimate"),
            discard: false,
        })
    );
    ordered("Save", json!({ "path": "relative.ranimate" }))
        .await
        .expect_err("a path is absolute");
    ordered(
        "Import",
        json!({ "files": [{ "path": "/nowhere/at/all.pmx" }] }),
    )
    .await
    .expect_err("a file exists");
}

#[tokio::test]
async fn refining_adjusts_a_preset_within_each_range() {
    let refine = |more: Value| {
        let mut step = json!({ "op": "motion.refine", "figure": "miku" });
        step.as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        step
    };
    let asked = changes(json!([refine(json!({
        "preset": "lively",
        "strengths": { "size": 1.5, "breath": 0 },
        "fits": false,
    }))]))
    .await
    .expect("the step reads");
    let recipe = Preset::Lively
        .recipe()
        .with(Dial::Size, 1.5)
        .with(Dial::Breath, 0.0)
        .fitting(false);
    match asked.as_slice() {
        [Change::Refine(change)] => {
            assert_eq!((change.recipe, change.figure.as_str()), (recipe, "miku"))
        }
        other => panic!("a refinement, not {other:?}"),
    }
    let error = refusal(refine(json!({ "strengths": { "flow": 1.5 } }))).await;
    assert!(error.contains("0 to 1"), "{error}");
    refusal(refine(json!({ "strengths": { "wobble": 1 } }))).await;
}

#[tokio::test]
async fn exports_name_a_target_and_a_fitting_file() {
    assert_eq!(
        ordered(
            "Export",
            json!({ "target": "motion", "subject": "camera", "format": "glb", "path": "/tmp/lens" })
        )
        .await,
        Ok(ToolRequest::Export(ExportRequest::Motion(MotionExport {
            subject: "camera".into(),
            format: "glb".into(),
            path: PathBuf::from("/tmp/lens"),
            meshes: false,
        })))
    );
    match ordered(
        "Export",
        json!({ "target": "video", "path": "/tmp/dance.mp4", "from": 30, "fps": 59.94 }),
    )
    .await
    {
        Ok(ToolRequest::Export(ExportRequest::Video(video))) => {
            assert_eq!(video.fps.as_deref(), Some("59.94"));
            assert_eq!(
                video.span,
                ExportSpan {
                    from: Some(30),
                    to: None
                }
            );
        }
        other => panic!("a video, not {other:?}"),
    }
    let error = ordered(
        "Export",
        json!({ "target": "video", "path": "/tmp/dance.gif" }),
    )
    .await
    .expect_err("a gif is no video");
    assert!(error.contains(".mp4"), "{error}");
    let error = ordered(
        "Export",
        json!({ "target": "motion", "subject": "camera", "format": "mp4", "path": "/tmp/lens" }),
    )
    .await
    .expect_err("video is no motion format");
    assert!(error.contains("vmd"), "{error}");
}
