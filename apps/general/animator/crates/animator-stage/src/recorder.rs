use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Instant;

use animator_sound::{Poses, Source};
use rikka_model::glam::Mat4;
use rikka_renderer::{Readback, Renderer};
use rikka_renderer_3d::{Camera, Frame, OffscreenViewport, Three};
use rikka_types::PixelSize;

use super::capture::{SETTLE_LIMIT, WARMUP_RENDERS, still_config};
use super::physics::animate_actors;
use super::render::{Render, Viewpoint};
use super::scene::Scene;
use super::{CaptureView, Replica, StageError};

pub struct Recorder {
    scene: Arc<Scene>,
    render: Render,
    offscreen: OffscreenViewport,
    shots: u64,
    posed_at: Option<f32>,
    renderer: Renderer,
    roused: Receiver<()>,
}

impl Recorder {
    pub fn open(
        replica: Replica,
        mut renderer: Renderer,
        size: PixelSize,
    ) -> Result<Self, StageError> {
        let Replica {
            mut input,
            mut render,
        } = replica;
        for member in &input.scene.members {
            member.wait_for_bake();
        }
        let (rouse, roused) = mpsc::channel();
        render.notify_with(Arc::new(move || {
            let _ = rouse.send(());
        }));
        render.sync(&mut input);
        render.prepare(&input.scene);
        render.upload(&mut renderer, &input.scene);
        render.settle_cloth_assets(&input.scene);
        if let Some(error) = render.errors.pop() {
            return Err(error);
        }
        let offscreen = OffscreenViewport::open(&mut renderer, still_config(size))?;
        Ok(Self {
            scene: input.scene,
            render,
            offscreen,
            shots: 0,
            posed_at: None,
            renderer,
            roused,
        })
    }

    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    pub fn readback(&mut self) -> Readback {
        self.renderer.create_readback()
    }

    pub fn render_frame(
        &mut self,
        time: f32,
        anchors: &[Source],
        into: &mut Readback,
    ) -> Result<Poses, StageError> {
        self.settle(time, |recorder, renders| {
            recorder.render.render_still(
                &mut recorder.renderer,
                &recorder.scene,
                &mut recorder.offscreen,
                time,
                CaptureView::CameraMotion,
                renders,
            )
        })?;
        self.read_into(into)?;
        Ok(self.poses(time, anchors))
    }

    pub fn poses(&mut self, time: f32, anchors: &[Source]) -> Poses {
        let view = self.listener(time, anchors);
        self.hear(anchors, view, time)
    }

    pub fn read_back(&mut self, readback: &mut Readback) -> Result<(), StageError> {
        match self.renderer.wait_for_pixels(readback)? {
            true => Ok(()),
            false => Err(StageError::Readback),
        }
    }

    pub(crate) fn settle(
        &mut self,
        time: f32,
        mut render: impl FnMut(&mut Self, usize) -> Result<f32, StageError>,
    ) -> Result<(), StageError> {
        let mut renders = match self.shots {
            0 => WARMUP_RENDERS,
            _ => 1,
        };
        let deadline = Instant::now() + SETTLE_LIMIT;
        loop {
            let shown = render(self, renders)?;
            self.posed_at = Some(shown);
            if self.render.dressing.is_settled() {
                break;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.roused.recv_timeout(left) {
                Ok(()) => renders = WARMUP_RENDERS,
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    tracing::warn!(time, "export frame rendered before its shaders were ready");
                    break;
                }
            }
        }
        self.shots += 1;
        self.take_error()
    }

    pub(crate) fn pose(&mut self, time: f32) -> f32 {
        let shown = self.render.pose_at(self.renderer.gpu(), &self.scene, time);
        self.render.place_props(&self.scene, time);
        shown
    }

    pub(crate) fn shot_camera(&self, time: f32) -> Camera {
        self.render
            .frame_camera(&self.scene, time, CaptureView::CameraMotion, 1.0)
    }

    pub(crate) fn render_view(
        &mut self,
        viewpoint: Viewpoint,
        time: f32,
        renders: usize,
    ) -> Result<(), StageError> {
        self.render.render_view(
            &mut self.renderer,
            &self.scene,
            &mut self.offscreen,
            viewpoint,
            time,
            renders,
        )
    }

    pub(crate) fn compose(&mut self, viewpoint: Viewpoint, time: f32) -> Frame {
        let size = self.offscreen.size();
        self.render
            .compose_still(&mut self.renderer, &self.scene, viewpoint, time, size)
    }

    pub(crate) fn draw(&mut self, frame: &Frame, into: &mut Readback) -> Result<(), StageError> {
        self.renderer
            .three()
            .render(self.offscreen.viewport_mut(), frame)?;
        self.take_error()?;
        self.read_into(into)
    }

    pub(crate) fn hear(&self, anchors: &[Source], view: Mat4, time: f32) -> Poses {
        self.render.poses(anchors, view, time)
    }

    fn read_into(&mut self, into: &mut Readback) -> Result<(), StageError> {
        let target = self.offscreen.present(&mut self.renderer)?;
        self.renderer.start_readback(target, into)?;
        Ok(())
    }

    fn take_error(&mut self) -> Result<(), StageError> {
        match self.render.errors.pop() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(crate) fn listener(&mut self, time: f32, anchors: &[Source]) -> Mat4 {
        let follow = self.scene.filmed_follow_at(time).is_some();
        let cut = self
            .scene
            .camera
            .as_ref()
            .is_some_and(|camera| camera.cut_at(time).item().is_some());
        if (follow || cut || !anchors.is_empty()) && self.posed_at != Some(time) {
            animate_actors(&mut self.render.actors, time);
            self.render.place_props(&self.scene, time);
            self.posed_at = Some(time);
        }
        self.shot_camera(time).view
    }
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder")
            .field("render", &self.render)
            .field("shots", &self.shots)
            .finish_non_exhaustive()
    }
}
