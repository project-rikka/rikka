use std::time::{Duration, Instant};

use animator_cast::{CameraView, Shot, time_of};
use rikka_renderer::Renderer;
use rikka_renderer_3d::{Camera, OffscreenViewport, Three, ViewportConfig};
use rikka_types::PixelSize;
use tokio::sync::oneshot;

use crate::StageError;
use crate::render::{Framing, Render, Viewpoint};
use crate::scene::Scene;

pub(super) const WARMUP_RENDERS: usize = 4;
pub(super) const SETTLE_LIMIT: Duration = Duration::from_secs(60);
const LIQUID_LIMIT: Duration = Duration::from_secs(240);

pub(super) fn still_config(size: PixelSize) -> ViewportConfig {
    ViewportConfig::new(size.width, size.height).identity(false)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CaptureView {
    CameraMotion,
    Free,
    Shot(Shot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub frame: u32,
    pub rgba: Vec<u8>,
    pub liquid_pending: bool,
}

pub type CaptureResult = Result<Vec<Picture>, StageError>;

#[derive(Debug)]
pub struct Capture {
    pub frames: Vec<u32>,
    pub view: CaptureView,
    pub size: PixelSize,
    pub done: oneshot::Sender<CaptureResult>,
}

#[derive(Debug)]
pub(super) struct PendingCapture {
    capture: Capture,
    offscreen: Option<OffscreenViewport>,
    pictures: Vec<Picture>,
    started: Instant,
    pouring: bool,
}

impl PendingCapture {
    pub(super) fn new(capture: Capture) -> Self {
        Self {
            capture,
            offscreen: None,
            pictures: Vec::new(),
            started: Instant::now(),
            pouring: false,
        }
    }
}

impl Render {
    pub(super) fn render_captures(&mut self, renderer: &mut Renderer, scene: &Scene) {
        self.captures
            .retain(|pending| !pending.capture.done.is_closed());
        let Some(mut pending) = self.captures.pop_front() else {
            return;
        };
        self.posed_at = None;
        self.dirty = true;
        match self.render_next_frame(renderer, scene, &mut pending) {
            Ok(false) => self.captures.push_front(pending),
            Ok(true) => {
                let _ = pending.capture.done.send(Ok(pending.pictures));
            }
            Err(error) => {
                let _ = pending.capture.done.send(Err(error));
            }
        }
    }

    fn render_next_frame(
        &mut self,
        renderer: &mut Renderer,
        scene: &Scene,
        pending: &mut PendingCapture,
    ) -> Result<bool, StageError> {
        let capture = &pending.capture;
        let Some(frame) = capture.frames.get(pending.pictures.len()).copied() else {
            return Ok(true);
        };
        let time = time_of(frame);
        let pours = pending.started.elapsed() < LIQUID_LIMIT;
        if pending.pouring && pours && self.awaits_liquid(time) {
            return Ok(false);
        }
        let offscreen = match &mut pending.offscreen {
            Some(offscreen) => offscreen,
            offscreen @ None => offscreen.insert(OffscreenViewport::open(
                renderer,
                still_config(capture.size),
            )?),
        };
        self.aim_liquid(time);
        self.render_still(
            renderer,
            scene,
            offscreen,
            time,
            capture.view,
            WARMUP_RENDERS,
        )?;
        pending.pouring = pours && self.awaits_liquid(time);
        let unsettled = !self.dressing.is_settled() && pending.started.elapsed() < SETTLE_LIMIT;
        if unsettled || pending.pouring {
            return Ok(false);
        }
        let rgba = offscreen.read_pixels(renderer)?;
        pending.pictures.push(Picture {
            frame,
            rgba,
            liquid_pending: self.awaits_liquid(time),
        });
        Ok(pending.pictures.len() == capture.frames.len())
    }

    pub(super) fn render_still(
        &mut self,
        renderer: &mut Renderer,
        scene: &Scene,
        offscreen: &mut OffscreenViewport,
        time: f32,
        view: CaptureView,
        renders: usize,
    ) -> Result<f32, StageError> {
        let shown = self.pose_at(renderer.gpu(), scene, time);
        self.place_props(scene, time);
        let viewpoint = Viewpoint {
            camera: self.frame_camera(scene, time, view, offscreen.aspect()),
            framing: Framing::Picture,
        };
        self.render_view(renderer, scene, offscreen, viewpoint, time, renders)?;
        Ok(shown)
    }

    pub(super) fn render_view(
        &mut self,
        renderer: &mut Renderer,
        scene: &Scene,
        offscreen: &mut OffscreenViewport,
        viewpoint: Viewpoint,
        time: f32,
        renders: usize,
    ) -> Result<(), StageError> {
        let size = offscreen.size();
        for _ in 0..renders {
            let composed = self.compose_still(renderer, scene, viewpoint, time, size);
            renderer
                .three()
                .render(offscreen.viewport_mut(), &composed)?;
        }
        Ok(())
    }

    pub(super) fn frame_camera(
        &self,
        scene: &Scene,
        time: f32,
        view: CaptureView,
        aspect: f32,
    ) -> Camera {
        match self.still_camera(scene, time, view) {
            Some(camera) => camera.camera(aspect),
            None => self.shot_camera(scene, time, view, aspect),
        }
    }

    pub(super) fn still_camera(
        &self,
        scene: &Scene,
        time: f32,
        view: CaptureView,
    ) -> Option<CameraView> {
        match view {
            CaptureView::CameraMotion => self.cut_camera(scene, time),
            CaptureView::Free => self.through_camera(scene, time),
            CaptureView::Shot(_) => None,
        }
        .map(|(_, view)| view)
    }

    fn shot_camera(&self, scene: &Scene, time: f32, view: CaptureView, aspect: f32) -> Camera {
        let (shot, follow) = match view {
            CaptureView::CameraMotion => (
                scene
                    .camera
                    .as_ref()
                    .and_then(|camera| camera.pose_at(time))
                    .map_or(scene.free, Shot::from),
                scene.filmed_follow_at(time),
            ),
            CaptureView::Free => (scene.free, scene.follow_at(time, false)),
            CaptureView::Shot(shot) => (shot, None),
        };
        shot.camera(aspect, self.mount(follow))
    }
}
