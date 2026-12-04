use glam::Vec3;

const BEHIND: f32 = 180.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Direction {
    pub azimuth: f32,
    pub elevation: f32,
}

impl Direction {
    #[must_use]
    pub fn of(position: Vec3) -> Direction {
        let Some(source) = position.try_normalize() else {
            return Direction::default();
        };
        let azimuth = match source.x.atan2(-source.z).to_degrees() {
            _ if source.x == 0.0 && source.z == 0.0 => 0.0,
            azimuth if azimuth >= BEHIND => azimuth - 2.0 * BEHIND,
            azimuth => azimuth,
        };
        let elevation = source.y.clamp(-1.0, 1.0).asin().to_degrees();
        Direction { azimuth, elevation }
    }
}
