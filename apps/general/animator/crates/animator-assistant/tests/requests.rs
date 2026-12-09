use serde_json::json;

use std::path::PathBuf;

use animator_assistant::{ExportRequest, ToolRequest};

use crate::support::ordered;

#[tokio::test]
async fn rejects_invalid_pose_with_choices() {
    let error = ordered(
        "Pose",
        json!({
            "figure": "miku",
            "keys": [{ "frame": 3, "joints": { "leftLowerArm": { "side": 10 } } }]
        }),
    )
    .await
    .expect_err("an elbow does not swing sideways");
    assert!(error.contains("bend, twist"), "{error}");
    let error = ordered(
        "Pose",
        json!({
            "figure": "miku",
            "keys": [{ "frame": 3, "joints": { "leftEye": { "bend": 10 } } }]
        }),
    )
    .await
    .expect_err("eyes follow the gaze");
    assert!(error.contains("frame 3"), "{error}");
    for eyes in [
        json!({ "both": [1.5, 0.0] }),
        json!({ "middle": [0.0, 0.0] }),
    ] {
        assert!(
            ordered(
                "Pose",
                json!({ "figure": "miku", "keys": [{ "frame": 0, "gaze": { "eyes": eyes } }] })
            )
            .await
            .is_err(),
            "{eyes} is refused"
        );
    }
    assert!(
        ordered(
            "Pose",
            json!({ "figure": "miku", "keys": [{ "frame": 0, "wiggle": 1 }] })
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn file_tools_want_absolute_paths_and_known_formats() {
    let exported = ordered(
        "ExportMotion",
        json!({ "subject": "camera", "format": "GLB", "path": "/tmp/lens" }),
    )
    .await
    .expect("an export reads");
    assert_eq!(
        exported,
        ToolRequest::ExportMotion(ExportRequest {
            subject: "camera".into(),
            format: "glb".into(),
            path: PathBuf::from("/tmp/lens"),
            meshes: false,
        })
    );
    let error = ordered(
        "ExportMotion",
        json!({ "subject": "camera", "format": "mp4", "path": "/tmp/lens" }),
    )
    .await
    .expect_err("video is not a motion format");
    assert!(error.contains("vmd"), "{error}");
    assert!(
        ordered("SaveScene", json!({ "path": "relative.ranimate" }))
            .await
            .is_err()
    );
    assert_eq!(
        ordered("OpenScene", json!({ "path": "/scenes/dance.ranimate" }))
            .await
            .expect("an open reads"),
        ToolRequest::OpenScene {
            path: PathBuf::from("/scenes/dance.ranimate"),
            discard: false,
        }
    );
}
