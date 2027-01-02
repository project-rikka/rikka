use std::time::Duration;

use rikka_renderer::{
    Acquired, Buffering, FrameStart, Present, Recorded, RenderOutput, Renderer, Scene, Sizing,
    SurfaceConfig, Transform,
};
use rikka_types::PixelSize;
use rikka_wayland::{Host, Scale};
use rikka_wayland_client::Connection;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_viewport::WpViewport;
use rikka_wayland_client::wp_viewporter::WpViewporter;

use crate::error::Result;
use crate::pool::{self, Pool};

pub struct Presenter {
    surface: WlSurface,
    connection: Connection,
    viewport: Option<WpViewport>,
    presented: Option<PresentedViewport>,
    logical: PixelSize,
    scale: Scale,
    pool: Box<Pool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PresentedViewport {
    source: Option<(u32, u32)>,
    destination: (i32, i32),
    scale: i32,
}

#[derive(Debug)]
pub struct Image(pool::Acquisition);

impl Presenter {
    pub fn new(
        host: &Host,
        surface: &WlSurface,
        renderer: &mut Renderer,
        config: SurfaceConfig,
    ) -> Result<Presenter> {
        let display = host.display();
        let limit = match config.buffering {
            Buffering::Triple => 3,
            Buffering::Double => 2,
        };
        let pool = Pool::new(display, surface, renderer, limit, config.transparent)?;
        tracing::debug!(
            explicit = pool.is_explicit(),
            "presenting through exported dmabufs"
        );
        let viewport = display
            .bind_optional::<WpViewporter>(1..=1)
            .map(|viewporter| {
                let viewport = viewporter.get_viewport(surface);
                viewporter.destroy();
                viewport
            });
        Ok(Presenter {
            surface: surface.clone(),
            connection: host.connection().clone(),
            viewport,
            presented: None,
            logical: PixelSize::new(1, 1),
            scale: Scale::default(),
            pool: Box::new(pool),
        })
    }

    /// Draws `logical` units of the surface at exactly the pixels `scale` shows them on.
    pub fn resize(&mut self, logical: PixelSize, scale: Scale, interactive: bool) {
        self.logical = PixelSize::new(logical.width.max(1), logical.height.max(1));
        self.scale = scale;
        let PixelSize { width, height } = scale.physical(self.logical);
        self.pool.sizing = Sizing::new((width, height), interactive && self.viewport.is_some());
    }

    pub fn set_transparent(&mut self, transparent: bool) {
        self.pool.set_transparent(transparent);
    }

    pub fn set_transform(&mut self, transform: Transform) {
        self.pool.set_transform(transform);
    }

    fn commit(&mut self, recorded: Recorded) -> rikka_renderer::Result<RenderOutput> {
        let Some(id) = recorded.image() else {
            return Ok(recorded.into_output());
        };
        let output = recorded.into_output();
        if let Err(error) = self.pool.offer(&self.surface, id, &output.damage) {
            self.pool.withdraw(id);
            return Err(error.into());
        }
        self.frame_viewport();
        self.surface.commit();
        if let Err(error) = self.connection.flush() {
            tracing::debug!("failed to flush committed frame: {error}");
        }
        Ok(output)
    }

    fn frame_viewport(&mut self) {
        let target = match self.viewport {
            Some(_) => PresentedViewport {
                source: Some(self.pool.sizing.visible),
                destination: (length(self.logical.width), length(self.logical.height)),
                scale: 1,
            },
            None => PresentedViewport {
                source: None,
                destination: (0, 0),
                scale: self.scale.factor().round().max(1.0) as i32,
            },
        };
        if self.presented == Some(target) {
            return;
        }
        if self
            .presented
            .is_none_or(|presented| presented.scale != target.scale)
            && self.surface.version() >= 3
        {
            self.surface.set_buffer_scale(target.scale);
        }
        if let (Some(viewport), Some((width, height))) = (&self.viewport, target.source) {
            viewport.set_source(0.0, 0.0, f64::from(width), f64::from(height));
            viewport.set_destination(target.destination.0, target.destination.1);
        }
        self.presented = Some(target);
    }
}

fn length(logical: u32) -> i32 {
    i32::try_from(logical).unwrap_or(i32::MAX)
}

impl Present for Presenter {
    type Image = Image;

    fn start(
        &mut self,
        renderer: &mut Renderer,
        scene: &mut Scene,
    ) -> rikka_renderer::Result<FrameStart> {
        Ok(self.pool.start(renderer, scene)?)
    }

    fn acquire_image(&mut self, timeout: Duration) -> rikka_renderer::Result<Acquired<Image>> {
        Ok(match self.pool.acquire(timeout)? {
            Acquired::Image(taken) => Acquired::Image(Image(taken)),
            Acquired::Stale => Acquired::Stale,
            Acquired::NotReady => Acquired::NotReady,
        })
    }

    fn record_image(
        &mut self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        image: Image,
    ) -> rikka_renderer::Result<Recorded> {
        Ok(self.pool.record(renderer, scene, image.0)?)
    }

    fn present(&mut self, recorded: Recorded) -> rikka_renderer::Result<RenderOutput> {
        self.commit(recorded)
    }

    fn trim(&mut self) {
        self.pool.trim();
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        if let Some(viewport) = self.viewport.take() {
            viewport.destroy();
        }
    }
}

impl std::fmt::Debug for Presenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Presenter")
            .field("logical", &self.logical)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}
