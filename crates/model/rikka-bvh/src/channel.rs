use rikka_model_core::glam::{Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }

    fn unit(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }

    fn letter(self) -> char {
        match self {
            Self::X => 'X',
            Self::Y => 'Y',
            Self::Z => 'Z',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Channel {
    Position(Axis),
    Rotation(Axis),
}

impl Channel {
    pub(crate) fn parse(word: &[u8]) -> Option<Self> {
        let (axis, rest) = word.split_first()?;
        let axis = match axis.to_ascii_uppercase() {
            b'X' => Axis::X,
            b'Y' => Axis::Y,
            b'Z' => Axis::Z,
            _ => return None,
        };
        if rest.eq_ignore_ascii_case(b"position") {
            Some(Self::Position(axis))
        } else if rest.eq_ignore_ascii_case(b"rotation") {
            Some(Self::Rotation(axis))
        } else {
            None
        }
    }

    pub(crate) fn name(self) -> String {
        match self {
            Self::Position(axis) => format!("{}position", axis.letter()),
            Self::Rotation(axis) => format!("{}rotation", axis.letter()),
        }
    }

    pub(crate) fn is_position(self) -> bool {
        matches!(self, Self::Position(_))
    }

    pub(crate) fn is_rotation(self) -> bool {
        matches!(self, Self::Rotation(_))
    }
}

pub(crate) fn turn(axis: Axis, degrees: f32) -> Quat {
    Quat::from_axis_angle(axis.unit(), degrees.to_radians())
}
