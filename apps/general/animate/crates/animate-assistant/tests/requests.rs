use serde_json::json;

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
