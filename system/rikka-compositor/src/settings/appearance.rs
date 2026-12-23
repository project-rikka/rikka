use rikka_appearance::Appearance;
use rikka_settings::seam::Settings;
use rikka_settings::session::appearance;
use rikka_theme::{Palette, Shadows, Theme};

use crate::policy::{CaptionLook, Glass};

pub(crate) use appearance::DOMAIN;

pub(crate) fn schema() -> rikka_settings::Schema {
    appearance::schema()
}

#[derive(Debug, Default)]
pub(crate) struct GlassStyle {
    fitted: Option<Appearance>,
    glass: Glass,
    palette: Option<Palette>,
    caption: Option<CaptionLook>,
    shadows: Option<Shadows>,
}

impl GlassStyle {
    pub(crate) fn glass(&mut self, settings: &Settings) -> Glass {
        self.fit(settings);
        self.glass
    }

    pub(crate) fn palette(&mut self, settings: &Settings) -> Palette {
        self.fit(settings);
        self.palette.unwrap_or_else(|| Theme::default().palette())
    }

    pub(crate) fn caption(&mut self, settings: &Settings) -> CaptionLook {
        self.fit(settings);
        self.caption
            .unwrap_or_else(|| CaptionLook::of(&Theme::default()))
    }

    pub(crate) fn shadows(&mut self, settings: &Settings) -> Option<Shadows> {
        self.fit(settings);
        self.shadows
    }

    fn fit(&mut self, settings: &Settings) {
        let appearance = Appearance::read(settings.store());
        if self.fitted.as_ref() == Some(&appearance) {
            return;
        }
        let theme = appearance.theme();
        self.glass = Glass::worn(theme.translucency());
        self.palette = Some(theme.palette());
        self.caption = Some(CaptionLook::of(&theme));
        self.shadows = theme.shadows();
        self.fitted = Some(appearance);
    }
}
