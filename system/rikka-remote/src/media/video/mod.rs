mod cursor;
mod gpu;
mod pipeline;
mod sizing;

use std::sync::Arc;
use std::time::Duration;

use remote_quality::{Detail, Rates};
use rikka_capture::Screen;
use rikka_gpu::VideoFormat;
use rikka_vulkan_video::Codec;
use rikka_worker::{CommandSender, Worker, command_channel};

use crate::media::{Backlog, MediaError, MediaSink, Viewport, priority};

use gpu::Gpu;
use pipeline::Pipeline;

pub(crate) use gpu::{Encodable, encodable, reserve_priority};
pub(crate) use sizing::Size;

const THREAD: &str = "rikka-remote-video";

pub(crate) type VideoControl = Arc<CommandSender<VideoCommand>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recover {
    Intra,
    From(u32),
}

pub(crate) enum VideoCommand {
    Rates(Rates),
    Recover(Recover),
    Keyframe,
    Viewport(Viewport),
    Decoding(Duration),
    PointerLock(bool),
    Display(Option<String>),
    Drained,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Formats {
    pub(crate) full: VideoFormat,
    pub(crate) reduced: VideoFormat,
}

impl Formats {
    fn of(self, detail: Detail) -> VideoFormat {
        match detail {
            Detail::Full => self.full,
            Detail::Reduced => self.reduced,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct VideoSetup {
    pub(crate) codec: Codec,
    pub(crate) formats: Formats,
    pub(crate) viewport: Viewport,
    pub(crate) largest: Size,
    pub(crate) display: Option<String>,
    pub(crate) rates: Rates,
}

pub(crate) struct VideoWorker {
    worker: Worker<VideoControl>,
}

impl VideoWorker {
    pub(crate) fn start(
        setup: VideoSetup,
        sink: MediaSink,
        backlog: Arc<Backlog>,
    ) -> Result<VideoWorker, MediaError> {
        let (commands, receiver) =
            command_channel(|| VideoCommand::Stop).map_err(|error| MediaError::Thread {
                thread: THREAD,
                error,
            })?;
        let worker = Worker::spawn(THREAD, Arc::new(commands), move || {
            priority::raise(THREAD);
            let screen = Screen::connect().map_err(MediaError::Capture)?;
            let gpu = Gpu::lock()?;
            Ok(move || Pipeline::new(screen, gpu, receiver, sink, backlog, setup).run())
        })
        .map_err(|error| MediaError::worker(THREAD, error))?;
        Ok(VideoWorker { worker })
    }

    pub(crate) fn sender(&self) -> VideoControl {
        Arc::clone(self.worker.handle())
    }

    pub(crate) fn send(&self, command: VideoCommand) {
        if let Err(error) = self.worker.handle().send(command) {
            tracing::debug!("the picture thread is gone: {error}");
        }
    }
}
