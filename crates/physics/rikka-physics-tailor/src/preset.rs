use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::asset::PieceKind;
use crate::style::{Curve, Flutter, Inertia, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Preset {
    Skirt,
    Cape,
    Sleeve,
    Ribbon,
    Accessory,
    LongHair,
    ShortHair,
    Bangs,
    Tail,
}

impl Preset {
    pub const ALL: [Preset; 9] = [
        Preset::Skirt,
        Preset::Cape,
        Preset::Sleeve,
        Preset::Ribbon,
        Preset::Accessory,
        Preset::LongHair,
        Preset::ShortHair,
        Preset::Bangs,
        Preset::Tail,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Preset::Skirt => "skirt",
            Preset::Cape => "cape",
            Preset::Sleeve => "sleeve",
            Preset::Ribbon => "ribbon",
            Preset::Accessory => "accessory",
            Preset::LongHair => "long hair",
            Preset::ShortHair => "short hair",
            Preset::Bangs => "bangs",
            Preset::Tail => "tail",
        }
    }

    #[must_use]
    pub fn kind(self) -> PieceKind {
        match self {
            Preset::LongHair | Preset::ShortHair | Preset::Bangs | Preset::Tail => {
                PieceKind::Strands
            }
            Preset::Skirt | Preset::Cape | Preset::Sleeve | Preset::Ribbon | Preset::Accessory => {
                PieceKind::Sheet
            }
        }
    }

    #[must_use]
    pub fn style(self) -> Style {
        let cloth = cloth();
        let hair = hair();
        match self {
            Preset::Skirt => Style {
                gravity: 0.7,
                give: 0.12,
                damping: Curve::linear(0.03, 0.015),
                drag: 1.0,
                lift: 0.2,
                compression: 0.35,
                bend: 0.35,
                restore: Curve::from_points([[0.0, 0.03], [0.3, 0.006], [1.0, 0.001]]),
                pull: Curve::from_points([[0.0, 0.02], [0.3, 0.003], [1.0, 0.0]]),
                max_distance: Curve::linear(0.9, 1.85),
                backstop: Some(0.04),
                inertia: Inertia {
                    carried: 0.0,
                    carried_rise: 0.1,
                    carried_turn: 0.0,
                    depth_carried: 0.1,
                    centrifugal: 0.8,
                    smoothing: 0.0,
                    ..cloth.inertia.clone()
                },
                flutter: Flutter {
                    amplitude: 0.002,
                    frequency: 1.6,
                    wavelength: 0.28,
                },
                ..cloth
            },
            Preset::Cape => Style {
                gravity: 0.7,
                drag: 0.7,
                lift: 0.35,
                compression: 0.25,
                bend: 0.3,
                restore: Curve::from_points([[0.0, 0.02], [0.4, 0.005], [1.0, 0.001]]),
                tether: 1.02,
                flutter: Flutter {
                    amplitude: 0.003,
                    ..cloth.flutter.clone()
                },
                ..cloth
            },
            Preset::Sleeve => Style {
                gravity: 0.4,
                max_distance: Curve::linear(0.4, 1.0),
                backstop: Some(0.01),
                ..cloth
            },
            Preset::Ribbon => Style {
                support: 0.0,
                drag: 0.5,
                lift: 0.1,
                compression: 0.2,
                bend: 0.5,
                restore: Curve::linear(0.02, 0.004),
                pull: Curve::flat(0.0),
                max_distance: Curve::linear(0.5, 1.0),
                backstop: None,
                thickness: 0.003,
                flutter: Flutter {
                    amplitude: 0.003,
                    ..cloth.flutter.clone()
                },
                ..cloth
            },
            Preset::Accessory => Style {
                gravity: 0.6,
                damping: Curve::flat(0.15),
                restore: Curve::linear(0.06, 0.025),
                max_distance: Curve::linear(0.4, 1.0),
                backstop: None,
                self_collision: false,
                ..cloth
            },
            Preset::LongHair => Style {
                support: 0.0,
                restore: Curve::flat(0.0),
                pull: Curve::flat(0.0),
                ..hair
            },
            Preset::ShortHair => Style {
                gravity: 0.4,
                bend: 0.7,
                restore: Curve::linear(0.05, 0.015),
                max_distance: Curve::linear(0.4, 0.8),
                max_speed: 4.0,
                ..hair
            },
            Preset::Bangs => Style {
                gravity: 0.4,
                bend: 0.7,
                restore: Curve::linear(0.06, 0.02),
                max_distance: Curve::linear(0.3, 0.6),
                max_speed: 2.0,
                ..hair
            },
            Preset::Tail => Style {
                gravity: 0.0,
                damping: Curve::flat(0.08),
                bend: 0.7,
                restore: Curve::linear(0.02, 0.004),
                max_speed: 3.2,
                ..hair
            },
        }
    }
}

impl Style {
    #[must_use]
    pub fn loose() -> Style {
        Style {
            gravity: 1.0,
            support: 0.0,
            damping: Curve::flat(0.08),
            drag: 0.6,
            lift: 0.0,
            compression: 0.3,
            bend: 0.3,
            restore: Curve::flat(0.0),
            pull: Curve::flat(0.0),
            max_distance: Curve::flat(f32::INFINITY),
            backstop: None,
            inertia: Inertia {
                carried: 0.0,
                carried_rise: 0.0,
                carried_turn: 0.0,
                depth_carried: 0.0,
                centrifugal: 0.0,
                speed_limit: f32::INFINITY,
                turn_limit: f32::INFINITY,
                smoothing: 0.0,
            },
            max_speed: 6.0,
            friction: 0.6,
            ..cloth()
        }
    }
}

fn cloth() -> Style {
    Style {
        gravity: 0.5,
        support: 1.0,
        give: 0.05,
        damping: Curve::flat(0.05),
        drag: 0.3,
        lift: 0.1,
        stretch: 1.0,
        compression: 0.3,
        bend: 0.4,
        viscosity: 0.5,
        restore: Curve::linear(0.025, 0.005),
        pull: Curve::linear(0.02, 0.0),
        max_distance: Curve::linear(0.6, 1.4),
        backstop: Some(0.02),
        tether: 1.03,
        inertia: Inertia {
            carried: 0.3,
            carried_rise: 0.6,
            carried_turn: 0.3,
            depth_carried: 0.7,
            centrifugal: 0.1,
            speed_limit: 3.0,
            turn_limit: TAU,
            smoothing: 0.4,
        },
        max_speed: 4.0,
        friction: 0.2,
        thickness: 0.004,
        self_collision: true,
        flutter: Flutter {
            amplitude: 0.0,
            frequency: 1.5,
            wavelength: 0.3,
        },
    }
}

fn hair() -> Style {
    Style {
        gravity: 0.5,
        support: 1.0,
        give: 0.05,
        damping: Curve::flat(0.06),
        drag: 0.2,
        lift: 0.0,
        stretch: 1.0,
        compression: 0.7,
        bend: 0.6,
        viscosity: 0.6,
        restore: Curve::linear(0.03, 0.004),
        pull: Curve::linear(0.01, 0.0),
        max_distance: Curve::linear(0.6, 1.2),
        backstop: None,
        tether: 1.02,
        inertia: Inertia {
            carried: 0.3,
            carried_rise: 0.5,
            carried_turn: 0.3,
            depth_carried: 0.0,
            centrifugal: 0.0,
            speed_limit: 3.0,
            turn_limit: TAU,
            smoothing: 0.4,
        },
        max_speed: 3.0,
        friction: 0.2,
        thickness: 0.006,
        self_collision: false,
        flutter: Flutter {
            amplitude: 0.0,
            frequency: 1.5,
            wavelength: 0.3,
        },
    }
}
