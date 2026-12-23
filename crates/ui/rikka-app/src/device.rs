use rikka_gpu::{Gpu, GpuBuilder};
use rikka_renderer::{Error, Renderer};
use rikka_worker::Ahead;

const STARTING: &str = "rikka-gpu-start";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ThreeD {
    #[default]
    Unused,
    Preferred,
    Required,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Device {
    pub(crate) three: ThreeD,
    pub(crate) video: bool,
    pub(crate) compute: bool,
    pub(crate) background: bool,
}

impl Device {
    fn ask(self, builder: GpuBuilder) -> GpuBuilder {
        let builder = match self.video {
            true => builder.video_decode(),
            false => builder,
        };
        let builder = match (self.compute, self.background) {
            (_, true) => builder.background_compute(),
            (true, false) => builder.compute_support(),
            (false, false) => builder,
        };
        match self.three {
            ThreeD::Preferred | ThreeD::Required => builder.with_3d(),
            ThreeD::Unused => builder,
        }
    }

    fn renderer(self, app_name: &str) -> Result<Renderer, Error> {
        match (self.three, self.start(app_name)) {
            (ThreeD::Preferred, Err(Error::Unsupported(reason))) => {
                tracing::warn!("starting without 3D: {reason}");
                let flat = Device {
                    three: ThreeD::Unused,
                    ..self
                };
                flat.start(app_name)
            }
            (_, started) => started,
        }
    }

    fn start(self, app_name: &str) -> Result<Renderer, Error> {
        let builder = self.ask(Gpu::builder().app_name(app_name));
        #[cfg(unix)]
        let builder = rikka_present::follow_compositor(builder);
        Renderer::new(&builder.build()?)
    }
}

#[derive(Debug)]
pub(crate) struct RendererStart {
    device: Device,
    app_name: String,
    started: Option<Ahead<Result<Renderer, Error>>>,
}

impl RendererStart {
    pub(crate) fn begin(device: Device, app_name: &str) -> RendererStart {
        let named = app_name.to_owned();
        RendererStart {
            device,
            app_name: app_name.to_owned(),
            started: Some(Ahead::start(STARTING, move || device.renderer(&named))),
        }
    }

    pub(crate) fn take(&mut self) -> Result<Renderer, Error> {
        match self.started.take() {
            Some(started) => started.join(),
            None => self.device.renderer(&self.app_name),
        }
    }
}
