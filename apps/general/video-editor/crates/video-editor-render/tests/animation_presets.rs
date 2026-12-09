use crate::support::{Studio, apply, engine, insert, is_near, pixel_at, pixels, request, square};
use rikka_types::Color;
use video_editor_project::{
    AnimationPreset, AnimationPresetKind, AnimationPresets, ClipId, Edit, Project,
};

const RED: [u8; 4] = [255, 0, 0, 255];

fn entering(project: &Project, clip: ClipId, animation_preset: AnimationPreset) -> Project {
    apply(
        project,
        Edit::AnimationPresets {
            clip,
            animation_presets: AnimationPresets {
                in_preset: Some(animation_preset),
                ..AnimationPresets::default()
            },
        },
    )
}

fn red_square(project: &Project, animation_preset: AnimationPreset) -> Project {
    let (project, clip) = insert(project, square(400.0, Color::rgb(1.0, 0.0, 0.0)), 0);
    entering(&project, clip, animation_preset)
}

#[test]
fn fade_in_is_half_opaque_halfway() {
    let engine = engine();
    let mut studio = Studio::new(&engine);
    let project = red_square(
        &Project::new(),
        AnimationPreset {
            length: 10,
            ..AnimationPreset::new_in(AnimationPresetKind::Fade)
        },
    );

    let halfway = pixels(&studio.compose(&request(project.clone(), 5, 0.25)).picture);
    assert!(is_near(
        pixel_at(&halfway, 480, 240, 135),
        [128, 0, 0, 255],
        3
    ));
    let final_pixels = pixels(&studio.compose(&request(project, 10, 0.25)).picture);
    assert!(is_near(pixel_at(&final_pixels, 480, 240, 135), RED, 2));
}
