use animator_fluid::{Aim, Anchor, EmitterLevels, EmitterState, Shape, Spot};
use rikka_model_core::glam::{Mat4, Vec3};

const EARTH: Vec3 = Vec3::new(0.0, -9.81, 0.0);

fn state(shape: Shape, aim: Aim) -> EmitterState {
    EmitterState {
        on: true,
        shape,
        aim,
        launch: Spot {
            anchor: Anchor::bone("miku", "右手首"),
            offset: Vec3::new(0.0, 0.0, 0.1),
        },
        target: Spot {
            anchor: Anchor::World,
            offset: Vec3::new(1.0, 0.0, 0.0),
        },
        levels: EmitterLevels::default(),
    }
}

fn hand(figure: &str, bone: &str) -> Option<Mat4> {
    (figure == "miku" && bone == "右手首").then(|| Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)))
}

#[test]
fn stream_flies_from_bone_to_target() {
    let flight = state(Shape::Stream, Aim::Ballistic)
        .flight(EARTH, hand)
        .expect("the hand is found");
    assert_eq!(flight.from, Vec3::new(0.0, 1.0, 0.1));
    let path = flight.path(EARTH, 16);
    assert_eq!(path.len(), 16);
    assert!(path[15].distance(Vec3::new(1.0, 0.0, 0.0)) < 1e-4);
    let weightless = state(Shape::Shower, Aim::Ballistic);
    let throw = weightless.throw(Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO);
    assert_eq!(throw.velocity, Vec3::new(weightless.levels.speed, 0.0, 0.0));
}
