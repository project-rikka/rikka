use rikka_gpu::Gpu;
use rikka_renderer::{Error, Renderer};
use rikka_worker::Ahead;

const STARTING: &str = "rikka-gpu-start";

#[derive(Debug)]
pub(crate) struct RendererStart {
    name: String,
    started: Option<Ahead<Result<Renderer, Error>>>,
}

impl RendererStart {
    pub(crate) fn begin(name: &str) -> RendererStart {
        let named = name.to_owned();
        RendererStart {
            name: name.to_owned(),
            started: Some(Ahead::start(STARTING, move || build(&named))),
        }
    }

    pub(crate) fn take(&mut self) -> Result<Renderer, Error> {
        match self.started.take() {
            Some(started) => started.join(),
            None => build(&self.name),
        }
    }
}

fn build(name: &str) -> Result<Renderer, Error> {
    let builder = Gpu::builder()
        .app_name(name)
        .video_decode()
        .compute_support();
    Renderer::new(&rikka_present::follow_compositor(builder).build()?)
}
