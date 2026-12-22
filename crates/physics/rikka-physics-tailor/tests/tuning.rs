use rikka_physics_tailor::{ClothTuning, Curve, Preset};

const CRITICALLY_DAMPED: f32 = 1.0;

fn sway(sway: f32) -> ClothTuning {
    ClothTuning {
        sway,
        ..ClothTuning::NEUTRAL
    }
}

fn at_most(lower: &Curve, upper: &Curve) -> bool {
    lower
        .points()
        .iter()
        .all(|[depth, value]| *value <= upper.sample(*depth))
}

#[test]
fn neutral_tuning_keeps_every_preset() {
    for preset in Preset::ALL {
        let style = preset.style();
        assert_eq!(ClothTuning::NEUTRAL.apply(&style), style, "{preset:?}");
    }
}

#[test]
fn sway_trades_viscosity_and_shape_keeping_for_freedom() {
    for preset in Preset::ALL {
        let style = preset.style();
        let calm = sway(0.0).apply(&style);
        let lively = sway(1.0).apply(&style);

        assert!(calm.viscosity >= CRITICALLY_DAMPED, "{preset:?}");
        assert!(lively.viscosity < style.viscosity, "{preset:?}");
        assert!(calm.give < style.give, "{preset:?}");
        assert!(lively.give > style.give, "{preset:?}");
        assert!(at_most(&style.restore, &calm.restore), "{preset:?}");
        assert!(at_most(&lively.restore, &style.restore), "{preset:?}");
        assert!(at_most(&lively.damping, &style.damping), "{preset:?}");
        assert_eq!(calm.damping, style.damping, "{preset:?}");
    }
}

#[test]
fn response_scales_how_much_of_the_wearer_motion_is_felt() {
    for preset in Preset::ALL {
        let style = preset.style();
        let respond = |response: f32| {
            ClothTuning {
                response,
                ..ClothTuning::NEUTRAL
            }
            .apply(&style)
            .inertia
        };
        let (gentle, sharp) = (respond(0.0), respond(1.0));

        assert_eq!(gentle.carried, 1.0, "{preset:?}");
        assert_eq!(gentle.carried_rise, 1.0, "{preset:?}");
        assert!(sharp.carried < style.inertia.carried, "{preset:?}");
        assert!(
            sharp.carried_rise < style.inertia.carried_rise,
            "{preset:?}"
        );
    }
}

#[test]
fn weight_scales_gravity_against_air_and_never_stiffens() {
    for preset in Preset::ALL {
        let style = preset.style();
        let heavy = ClothTuning {
            weight: 1.0,
            ..ClothTuning::NEUTRAL
        }
        .apply(&style);

        assert!(heavy.gravity >= style.gravity, "{preset:?}");
        assert!(heavy.drag <= style.drag, "{preset:?}");
        assert!(heavy.lift <= style.lift, "{preset:?}");
        assert_eq!(heavy.viscosity, style.viscosity, "{preset:?}");
        assert!(
            heavy.gravity / heavy.give <= style.gravity / style.give * 1.0001,
            "{preset:?}"
        );
    }
}
