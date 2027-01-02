use rikka_types::{OutputScale, PixelSize};
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use rikka_wayland_client::wp_fractional_scale_v1::{self, WpFractionalScaleV1};
use rikka_wayland_client::wp_viewporter::WpViewporter;
use rikka_wayland_client::{Key, Proxy as _, Route};

use crate::display::Display;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Integer(u32),
    Fractional(OutputScale),
}

impl Default for Scale {
    fn default() -> Scale {
        Scale::Integer(1)
    }
}

impl Scale {
    #[must_use]
    pub fn factor(self) -> f64 {
        match self {
            Scale::Integer(factor) => f64::from(factor),
            Scale::Fractional(scale) => scale.factor(),
        }
    }

    #[must_use]
    pub fn physical(self, logical: PixelSize) -> PixelSize {
        let scaled = |length: u32| match self {
            Scale::Integer(factor) => length.saturating_mul(factor),
            Scale::Fractional(scale) => scale.pixels(length),
        };
        PixelSize::new(scaled(logical.width).max(1), scaled(logical.height).max(1))
    }

    #[must_use]
    pub fn cursor_scale(self) -> u32 {
        self.factor().ceil().max(1.0) as u32
    }
}

#[derive(Clone, Debug)]
pub struct FractionalScaleManager {
    manager: WpFractionalScaleManagerV1,
}

impl FractionalScaleManager {
    #[must_use]
    pub fn bind(display: &Display, route: &Route) -> Option<FractionalScaleManager> {
        if !display.offers(WpViewporter::INTERFACE.name) {
            tracing::debug!("no wp_viewporter, using integer scaling");
            return None;
        }
        display
            .bind_optional_on(route, 1..=1)
            .map(|manager| FractionalScaleManager { manager })
    }
}

#[derive(Debug, Default)]
pub struct Scaling {
    fractional: Option<WpFractionalScaleV1>,
    preferred_fractional: Option<OutputScale>,
    preferred_integer: Option<u32>,
}

impl Scaling {
    pub fn new<K: Key>(
        manager: Option<&FractionalScaleManager>,
        surface: &WlSurface,
        key: K,
    ) -> Scaling {
        Scaling {
            fractional: manager
                .map(|manager| manager.manager.get_fractional_scale(surface).with_key(key)),
            preferred_fractional: None,
            preferred_integer: None,
        }
    }

    pub fn set_initial(&mut self, scale: OutputScale) {
        self.preferred_fractional.get_or_insert(scale);
    }

    pub fn handle_event(&mut self, event: wp_fractional_scale_v1::Event) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            self.preferred_fractional = OutputScale::from_numerator(scale);
        }
    }

    pub fn set_preferred_buffer_scale(&mut self, factor: i32) {
        self.preferred_integer = u32::try_from(factor).ok().filter(|factor| *factor > 0);
    }

    #[must_use]
    pub fn scale(&self, output_scale: impl FnOnce() -> u32) -> Scale {
        match self
            .preferred_fractional
            .filter(|_| self.fractional.is_some())
        {
            Some(scale) => Scale::Fractional(scale),
            None => Scale::Integer(self.preferred_integer.unwrap_or_else(output_scale).max(1)),
        }
    }
}

impl Drop for Scaling {
    fn drop(&mut self) {
        if let Some(fractional) = self.fractional.take() {
            fractional.destroy();
        }
    }
}
