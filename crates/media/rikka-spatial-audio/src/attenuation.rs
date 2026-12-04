use crate::error::Error;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DistanceModel {
    Linear,
    #[default]
    Inverse,
    Exponential,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attenuation {
    model: DistanceModel,
    reference_distance: f32,
    maximum_distance: f32,
    rolloff: f32,
}

impl Attenuation {
    pub const DEFAULT: Attenuation = Attenuation {
        model: DistanceModel::Inverse,
        reference_distance: 1.0,
        maximum_distance: 10_000.0,
        rolloff: 1.0,
    };

    pub fn new(
        model: DistanceModel,
        reference_distance: f32,
        maximum_distance: f32,
        rolloff: f32,
    ) -> Result<Attenuation, Error> {
        if !(reference_distance.is_finite() && reference_distance >= 0.0) {
            return Err(Error::Attenuation(
                "the reference distance must be finite and not negative",
            ));
        }
        if !(maximum_distance > 0.0 && maximum_distance >= reference_distance) {
            return Err(Error::Attenuation(
                "the maximum distance must be positive and at least the reference distance",
            ));
        }
        if !(rolloff.is_finite() && rolloff >= 0.0) {
            return Err(Error::Attenuation(
                "the rolloff must be finite and not negative",
            ));
        }
        Ok(Attenuation {
            model,
            reference_distance,
            maximum_distance,
            rolloff,
        })
    }

    #[must_use]
    pub fn model(&self) -> DistanceModel {
        self.model
    }

    #[must_use]
    pub fn reference_distance(&self) -> f32 {
        self.reference_distance
    }

    #[must_use]
    pub fn maximum_distance(&self) -> f32 {
        self.maximum_distance
    }

    #[must_use]
    pub fn rolloff(&self) -> f32 {
        self.rolloff
    }

    #[must_use]
    pub fn gain(&self, distance: f32) -> f32 {
        let reference = self.reference_distance;
        let maximum = self.maximum_distance;
        let distance = distance.max(reference).min(maximum);
        match self.model {
            DistanceModel::Linear => {
                let rolloff = self.rolloff.min(1.0);
                if maximum == reference {
                    1.0 - rolloff
                } else if maximum.is_infinite() {
                    1.0
                } else {
                    1.0 - rolloff * (distance - reference) / (maximum - reference)
                }
            }
            DistanceModel::Inverse if reference == 0.0 => 0.0,
            DistanceModel::Inverse => {
                reference / (reference + self.rolloff * (distance - reference))
            }
            DistanceModel::Exponential if reference == 0.0 => 0.0,
            DistanceModel::Exponential => (distance / reference).powf(-self.rolloff),
        }
    }
}

impl Default for Attenuation {
    fn default() -> Attenuation {
        Attenuation::DEFAULT
    }
}
