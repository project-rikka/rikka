use glam::Vec3;
use rikka_gpu::{Compute, Gpu};
use rikka_renderer::Renderer;
use rikka_renderer_3d::{Background, OffscreenViewport, Three, ViewportConfig};
use rikka_types::PixelSize;

use crate::shot::Shot;
use crate::stage::Stage;
use crate::staged::Staged;
use crate::{Told, words};

const BACKDROP: Vec3 = Vec3::new(0.32, 0.34, 0.37);
const KEPT: usize = 3;

/// Pixels of a view, four bytes each, opaque.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub size: PixelSize,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// A GPU of its own for pictures nobody sees being drawn, and for painting textures.
pub struct Studio {
    renderer: Renderer,
    compute: Compute,
    viewports: Vec<OffscreenViewport>,
}

impl std::fmt::Debug for Studio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Studio").finish_non_exhaustive()
    }
}

impl Studio {
    pub fn open(name: &str) -> Told<Studio> {
        let gpu = Gpu::builder()
            .app_name(name)
            .with_3d()
            .compute_support()
            .build()
            .map_err(words)?;
        Studio::with_renderer(Renderer::new(&gpu).map_err(words)?)
    }

    pub fn with_renderer(renderer: Renderer) -> Told<Studio> {
        let compute = renderer.gpu().compute().map_err(words)?;
        Ok(Studio {
            renderer,
            compute,
            viewports: Vec::new(),
        })
    }

    #[must_use]
    pub fn compute(&self) -> &Compute {
        &self.compute
    }

    fn viewport(&mut self, size: PixelSize) -> Told<&mut OffscreenViewport> {
        match self.viewports.iter().position(|known| known.size() == size) {
            Some(at) => self.viewports[..=at].rotate_right(1),
            None => {
                let config = ViewportConfig::new(size.width, size.height).identity(false);
                let opened = OffscreenViewport::open(&mut self.renderer, config).map_err(words)?;
                self.viewports.insert(0, opened);
                self.viewports.truncate(KEPT);
            }
        }
        Ok(&mut self.viewports[0])
    }

    /// Takes every shot of one subject.
    pub fn shoot(&mut self, staged: Staged, shots: &[Shot]) -> Told<Vec<Picture>> {
        let stage = Stage::upload(&mut self.renderer, staged)?;
        let pictures = shots
            .iter()
            .map(|shot| self.picture(&stage, shot))
            .collect();
        stage.strike(&mut self.renderer);
        pictures
    }

    fn picture(&mut self, stage: &Stage, shot: &Shot) -> Told<Picture> {
        let mut frame = stage.frame(shot.camera());
        frame.background(Background::Color(BACKDROP));
        self.viewport(shot.size)?;
        let viewport = &mut self.viewports[0];
        self.renderer
            .three()
            .render(viewport.viewport_mut(), &frame)
            .map_err(words)?;
        let mut rgba = viewport.read_pixels(&mut self.renderer).map_err(words)?;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Ok(Picture {
            size: shot.size,
            rgba,
        })
    }
}
