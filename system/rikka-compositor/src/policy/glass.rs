use rikka_theme::Translucency;
use rikka_types::{Frost, Lens};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Glass {
    radius: f32,
    lens: Option<Lens>,
    frost: Option<Frost>,
}

impl Glass {
    pub(crate) fn worn(translucency: Translucency) -> Glass {
        match translucency.backdrop_radius() {
            Some(radius) => Glass {
                radius,
                lens: translucency.pane_lens(),
                frost: translucency.frost(),
            },
            None => Glass::none(),
        }
    }

    pub(crate) fn none() -> Glass {
        Glass::default()
    }

    pub(crate) fn scrim() -> Glass {
        Glass {
            radius: Translucency::SCRIM_BLUR,
            lens: None,
            frost: None,
        }
    }

    pub(crate) fn draws(&self) -> bool {
        self.radius > 0.0 || self.lens.is_some()
    }

    pub(crate) fn radius(&self) -> f32 {
        self.radius * self.lens.map_or(1.0, Lens::frost)
    }

    pub(crate) fn lens(&self, scale: f32) -> Option<Lens> {
        Some(self.lens?.scaled(scale))
    }

    pub(crate) fn frost(&self) -> Option<Frost> {
        self.frost
    }
}
