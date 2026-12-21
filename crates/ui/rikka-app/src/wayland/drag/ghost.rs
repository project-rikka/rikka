use rikka_present::Presenter;
use std::time::Duration;

use rikka_renderer::{
    Acquired, FrameStart, Present as _, Recorded, Renderer, Scene, SurfaceConfig,
};
use rikka_ui::DragIcon;
use rikka_wayland::Host;
use rikka_wayland_client::wl_surface::WlSurface;

use crate::carried::{self, Carried};
use crate::error::Result;
use crate::wayland::drag::pixels;

pub(crate) struct Ghost {
    carried: Carried,
    presenter: Presenter,
}

impl Ghost {
    pub(crate) fn new(
        renderer: &mut Renderer,
        host: &Host,
        surface: &WlSurface,
        icon: DragIcon,
        scale: f32,
    ) -> Result<Self> {
        let size = icon.size;
        let config = SurfaceConfig {
            transparent: true,
            ..SurfaceConfig::default()
        };
        let mut presenter =
            Presenter::new(host, surface, renderer, config).map_err(rikka_renderer::Error::from)?;
        presenter.resize(
            (pixels(size.width, scale), pixels(size.height, scale)),
            f64::from(scale),
            false,
        );
        Ok(Self {
            carried: Carried::new(renderer, icon, scale),
            presenter,
        })
    }

    pub(crate) fn hide(&mut self) {
        if self.carried.is_shown() {
            self.carried.hide();
        }
    }
}

impl carried::Ghost for Ghost {
    fn carried(&mut self) -> &mut Carried {
        &mut self.carried
    }

    fn wants_draw(&self) -> bool {
        self.carried.wants_draw()
    }

    fn draw(&mut self, renderer: &mut Renderer) {
        let recorded = match record(renderer, self.carried.render(), &mut self.presenter) {
            Ok(recorded) => recorded,
            Err(error) => {
                tracing::warn!("failed to paint drag icon: {error}");
                return;
            }
        };
        if let Err(error) = self.presenter.present(recorded) {
            tracing::warn!("failed to present drag icon: {error}");
        }
    }
}

fn record(
    renderer: &mut Renderer,
    scene: &mut Scene,
    presenter: &mut Presenter,
) -> rikka_renderer::Result<Recorded> {
    match presenter.start(renderer, scene)? {
        FrameStart::Idle => return Ok(Recorded::default()),
        FrameStart::Draw => {}
    }
    match presenter.acquire_image(Duration::ZERO)? {
        Acquired::Image(image) => presenter.record_image(renderer, scene, image),
        Acquired::Stale | Acquired::NotReady => Ok(Recorded::default()),
    }
}
